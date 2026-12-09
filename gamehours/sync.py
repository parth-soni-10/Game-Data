"""GitHub Contents API sync for sessions.json.

* pull on start, push after every finished session;
* a 409/422 means our sha is stale: re-fetch, merge by id (union) and retry;
* any network/API failure leaves the session on disk and keeps retrying every
  minute, so nothing is ever lost because the laptop was offline.
"""

from __future__ import annotations

import base64
import json
import threading
import time
from datetime import datetime
from typing import Callable
from urllib.parse import quote

import requests

from .config import Config
from .library import LibraryStore, normalize_game, normalize_list
from .store import SessionStore, _canonical

USER_AGENT = "GameHours/1.0 (+https://github.com)"


def _canonical_library(payload) -> str | None:
    """Stable text for the shelf, so an unchanged library is not re-committed."""
    try:
        if isinstance(payload, list):
            payload = {"games": payload, "lists": []}
        if not isinstance(payload, dict):
            return None
        games = sorted((normalize_game(game) for game in payload.get("games") or []), key=lambda g: g["id"])
        lists = sorted((normalize_list(item) for item in payload.get("lists") or []), key=lambda item: item["id"])
        return json.dumps({"games": games, "lists": lists}, sort_keys=True, ensure_ascii=False)
    except Exception:
        return None


class GitHubSync:
    def __init__(
        self,
        store: SessionStore,
        config: Config,
        log,
        on_change: Callable[[], None] | None = None,
        on_status: Callable[[], None] | None = None,
        library: LibraryStore | None = None,
    ) -> None:
        self.store = store
        self.library = library
        self.config = config
        self.log = log
        self.on_change = on_change
        self.on_status = on_status

        self._http = requests.Session()
        self._http.headers.update({"User-Agent": USER_AGENT, "Accept": "application/vnd.github+json"})
        self._dirty = threading.Event()  # local changes not yet pushed
        self._library_dirty = threading.Event()
        self._wake = threading.Event()
        self._force = threading.Event()  # "Sync now": pull before push
        self._stop = threading.Event()
        self._thread: threading.Thread | None = None
        self._status_lock = threading.Lock()
        self._status = "Not configured"
        self._warned_unconfigured = False

    # ------------------------------------------------------------------ status
    @property
    def status(self) -> str:
        with self._status_lock:
            return self._status

    def _set_status(self, text: str) -> None:
        with self._status_lock:
            changed = text != self._status
            self._status = text
        if changed and self.on_status:
            try:
                self.on_status()
            except Exception:
                pass

    # ------------------------------------------------------------------ config
    @property
    def _gh(self) -> dict[str, str]:
        return self.config.github

    def configured(self) -> bool:
        gh = self._gh
        configured = bool(gh.get("username") and gh.get("repo") and gh.get("token"))
        if not configured and not self._warned_unconfigured:
            self._warned_unconfigured = True
            self.log.info("GitHub sync not configured (fill username/repo/token in config.json)")
            self._set_status("Sync not configured")
        return configured

    def _api(self, resource: str = "") -> str:
        base = (self._gh.get("api_url") or "https://api.github.com").rstrip("/")
        return f"{base}{resource}"

    def _contents_url(self) -> str:
        gh = self._gh
        path = quote(gh.get("path") or "sessions.json", safe="/")
        return self._api(f"/repos/{gh['username']}/{gh['repo']}/contents/{path}")

    def _library_url(self) -> str:
        gh = self._gh
        path = quote(gh.get("library_path") or "library.json", safe="/")
        return self._api(f"/repos/{gh['username']}/{gh['repo']}/contents/{path}")

    def _headers(self) -> dict[str, str]:
        gh = self._gh
        return {
            "Authorization": f"Bearer {gh.get('token', '')}",
            "X-GitHub-Api-Version": "2022-11-28",
        }

    # -------------------------------------------------------------------- HTTP
    def _fetch(self) -> tuple[list | None, str | None, bool]:
        """Return (remote sessions, sha, ok). A missing file is ok with no sha."""
        params = {}
        branch = self._gh.get("branch")
        if branch:
            params["ref"] = branch
        response = self._http.get(
            self._contents_url(), headers=self._headers(), params=params, timeout=20
        )
        if response.status_code == 404:
            self.log.info("sessions.json not found in the repo yet — will create it on push")
            return [], None, True
        if response.status_code != 200:
            self._log_api_error("pull", response)
            return None, None, False
        payload = response.json()
        try:
            content = base64.b64decode(payload.get("content") or "")
            records = json.loads(content or b"[]")
        except (ValueError, TypeError) as exc:
            self.log.error("remote sessions.json is not valid JSON: %s", exc)
            return None, None, False
        if isinstance(records, dict):
            records = records.get("sessions", [])
        if not isinstance(records, list):
            self.log.error("remote sessions.json is not a list; refusing to merge or overwrite")
            return None, None, False
        return records, payload.get("sha"), True

    def _log_api_error(self, action: str, response: requests.Response) -> None:
        detail = ""
        try:
            detail = (response.json() or {}).get("message", "")
        except ValueError:
            detail = (response.text or "")[:200]
        hint = {
            401: "token is invalid or expired",
            403: "token lacks Contents access, or the API rate limit was hit",
            404: "repo/path not found or the token cannot see it",
        }.get(response.status_code, "unexpected response")
        self.log.error("%s failed: HTTP %s (%s) — %s", action, response.status_code, detail, hint)
        self._set_status(f"Sync failed ({response.status_code})")

    # -------------------------------------------------------------------- sync
    def _pull_sessions(self) -> bool:
        if not self.configured():
            return False
        try:
            records, _sha, ok = self._fetch()
        except requests.RequestException as exc:
            self.log.warning("pull offline: %s", exc)
            self._set_status("Offline — will retry")
            return False
        if not ok or records is None:
            return False
        changed = self.store.merge(records)
        if changed:
            self.log.info("pull merged remote changes into sessions.json")
            if self.on_change:
                self.on_change()
        self._set_status(f"Synced {datetime.now():%H:%M}")
        return True

    def _push_sessions(self) -> bool:
        if not self.configured():
            return False
        # Assume the queue is dirty until a push actually lands, so any failure
        # (offline, 500, auth) is retried by the worker a minute later.
        self._dirty.set()
        for attempt in range(1, 4):
            try:
                records, sha, ok = self._fetch()
            except requests.RequestException as exc:
                self.log.warning("push offline: %s", exc)
                self._set_status("Offline — will retry")
                return False
            if not ok or records is None:
                return False

            merged = self.store.merge(records)
            if merged and self.on_change:
                self.on_change()

            local = self.store.load()
            if _canonical(local) is not None and _canonical(local) == _canonical(records):
                self._dirty.clear()
                self._set_status(f"Synced {datetime.now():%H:%M}")
                return True

            body = {
                "message": f"GameHours: update sessions ({datetime.now():%Y-%m-%d %H:%M})",
                "content": base64.b64encode(
                    (json.dumps(local, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
                ).decode("ascii"),
            }
            if sha:
                body["sha"] = sha
            if self._gh.get("branch"):
                body["branch"] = self._gh["branch"]

            response = self._http.put(
                self._contents_url(), headers=self._headers(), json=body, timeout=25
            )
            if response.status_code in (200, 201):
                self._dirty.clear()
                self._set_status(f"Synced {datetime.now():%H:%M}")
                self.log.info("pushed %s session(s) to %s/%s", len(local), self._gh.get("username"), self._gh.get("repo"))
                return True
            if response.status_code in (409, 422):
                # Our sha is stale: loop re-fetches, merges and tries again.
                self.log.warning("sha conflict on attempt %s — merging and retrying", attempt)
                time.sleep(0.4 * attempt)
                continue
            self._log_api_error("push", response)
            return False
        self.log.error("push gave up after repeated sha conflicts")
        self._set_status("Sync conflict — will retry")
        return False

    # --------------------------------------------------------------- library
    def _fetch_library(self) -> tuple[dict | None, str | None, bool]:
        params = {}
        branch = self._gh.get("branch")
        if branch:
            params["ref"] = branch
        response = self._http.get(self._library_url(), headers=self._headers(), params=params, timeout=20)
        if response.status_code == 404:
            return {"version": 1, "games": [], "lists": []}, None, True
        if response.status_code != 200:
            self._log_api_error("library pull", response)
            return None, None, False
        payload = response.json()
        try:
            content = base64.b64decode(payload.get("content") or "")
            data = json.loads(content or b"{}")
        except (ValueError, TypeError) as exc:
            self.log.error("remote library.json is not valid JSON: %s", exc)
            return None, None, False
        if isinstance(data, list):
            data = {"version": 1, "games": data, "lists": []}
        if not isinstance(data, dict) or not isinstance(data.get("games", []), list):
            self.log.error("remote library.json has an unknown shape; refusing to merge or overwrite")
            return None, None, False
        return data, payload.get("sha"), True

    def _pull_library(self) -> bool:
        if self.library is None or not self.configured():
            return False
        try:
            remote, _sha, ok = self._fetch_library()
        except requests.RequestException as exc:
            self.log.warning("library pull offline: %s", exc)
            return False
        if not ok or remote is None:
            return False
        if self.library.merge(remote):
            self.log.info("pull merged remote changes into library.json")
            if self.on_change:
                self.on_change()
        return True

    def _push_library(self) -> bool:
        if self.library is None or not self.configured():
            return False
        self._library_dirty.set()
        for attempt in range(1, 4):
            try:
                remote, sha, ok = self._fetch_library()
            except requests.RequestException as exc:
                self.log.warning("library push offline: %s", exc)
                return False
            if not ok or remote is None:
                return False
            if self.library.merge(remote) and self.on_change:
                self.on_change()
            local = self.library.payload()
            if _canonical_library(local) is not None and _canonical_library(local) == _canonical_library(remote):
                self._library_dirty.clear()
                return True
            body = {
                "message": f"GameHours: update shelf ({datetime.now():%Y-%m-%d %H:%M})",
                "content": base64.b64encode(
                    (json.dumps(local, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
                ).decode("ascii"),
            }
            if sha:
                body["sha"] = sha
            if self._gh.get("branch"):
                body["branch"] = self._gh["branch"]
            response = self._http.put(
                self._library_url(), headers=self._headers(), json=body, timeout=25
            )
            if response.status_code in (200, 201):
                self._library_dirty.clear()
                self.log.info("pushed shelf to %s/%s", self._gh.get("username"), self._gh.get("repo"))
                return True
            if response.status_code in (409, 422):
                self.log.warning("library sha conflict on attempt %s — merging and retrying", attempt)
                time.sleep(0.4 * attempt)
                continue
            self._log_api_error("library push", response)
            return False
        self.log.error("library push gave up after repeated sha conflicts")
        return False

    def pull(self) -> bool:
        sessions = self._pull_sessions()
        shelf = self._pull_library()
        return sessions or shelf

    def push(self) -> bool:
        sessions = self._push_sessions()
        shelf = self._push_library()
        return sessions or shelf

    def sync_now(self) -> bool:
        """Pull then push; used by the tray's Sync now and the worker's first pass."""
        pulled = self.pull()
        pushed = self.push()
        return pulled or pushed

    # ---------------------------------------------------------------- triggers
    def request_push(self) -> None:
        self._dirty.set()
        self._library_dirty.set()
        self._wake.set()

    def request_sync(self) -> None:
        self._force.set()
        self._wake.set()

    def flush(self, timeout: float = 4.0) -> None:
        """Best-effort push while quitting."""
        if not self.configured() or not (self._dirty.is_set() or self._library_dirty.is_set()):
            return
        self._wake.set()
        if self._thread and self._thread.is_alive():
            self._thread.join(timeout=timeout)

    # ------------------------------------------------------------------ thread
    def start(self) -> None:
        self._thread = threading.Thread(target=self._run, name="sync", daemon=True)
        self._thread.start()

    def stop(self) -> None:
        self._stop.set()
        self._wake.set()
        if self._thread and self._thread.is_alive():
            self._thread.join(timeout=3)

    def _run(self) -> None:
        time.sleep(0.5)  # let the detector recover and the tray appear
        if self.configured():
            try:
                self.pull()
                self.push()  # flush anything saved while offline
            except Exception:
                self.log.exception("initial sync failed")
        while not self._stop.is_set():
            self._wake.wait(timeout=60)
            self._wake.clear()
            if self._stop.is_set():
                break
            if not self.configured():
                continue
            forced = self._force.is_set()
            self._force.clear()
            try:
                if forced:
                    self.pull()
                if forced or self._dirty.is_set() or self._library_dirty.is_set():
                    self.push()
            except Exception:
                self.log.exception("background sync failed")
                self._set_status("Sync error — will retry")
                self._dirty.set()
