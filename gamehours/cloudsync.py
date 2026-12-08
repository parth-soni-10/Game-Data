"""Cloudflare Pages + D1 sync.

The web dashboard lives on Cloudflare Pages and stores the ledger in D1. This
class is the desktop side of it:

* **pull** on start: ``GET <api>/api/sessions`` and merge into sessions.json;
* **push** after every finished session: ``POST`` the whole (small) ledger, the
  server upserts by id and hands the merged ledger back, which is merged locally;
* a failure leaves the session on disk and marks the queue dirty — the worker
  retries every minute, so being offline never loses playtime.

It mirrors the public interface of :class:`gamehours.sync.GitHubSync`
(``configured``, ``start``, ``stop``, ``request_push``, ``request_sync``,
``flush``, ``sync_now``, ``status``) so ``app.py`` can pick either backend.
"""

from __future__ import annotations

import threading
import time
from datetime import datetime
from typing import Callable

import requests

from .config import Config
from .store import SessionStore

USER_AGENT = "GameHours/1.0 (+cloudflare)"


class CloudSync:
    def __init__(
        self,
        store: SessionStore,
        config: Config,
        log,
        on_change: Callable[[], None] | None = None,
        on_status: Callable[[], None] | None = None,
    ) -> None:
        self.store = store
        self.config = config
        self.log = log
        self.on_change = on_change
        self.on_status = on_status

        self._http = requests.Session()
        self._http.headers.update({"User-Agent": USER_AGENT, "Accept": "application/json"})
        self._dirty = threading.Event()
        self._wake = threading.Event()
        self._force = threading.Event()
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
    def _cloud(self) -> dict:
        return self.config.get("cloud", {}) or {}

    def configured(self) -> bool:
        cloud = self._cloud
        ready = bool(cloud.get("api_url") and cloud.get("token"))
        if not ready and not self._warned_unconfigured:
            self._warned_unconfigured = True
            self.log.info("Cloud sync not configured (fill cloud.api_url and cloud.token in config.json)")
            self._set_status("Sync not configured")
        return ready

    def _endpoint(self) -> str:
        base = str(self._cloud.get("api_url") or "").rstrip("/")
        return f"{base}/api/sessions"

    def _headers(self) -> dict[str, str]:
        return {"Authorization": f"Bearer {self._cloud.get('token', '')}"}

    # -------------------------------------------------------------------- sync
    def pull(self) -> bool:
        if not self.configured():
            return False
        try:
            response = self._http.get(self._endpoint(), timeout=20)
        except requests.RequestException as exc:
            self.log.warning("cloud pull offline: %s", exc)
            self._set_status("Offline — will retry")
            return False
        if response.status_code != 200:
            self._log_api_error("pull", response)
            return False
        try:
            records = (response.json() or {}).get("sessions")
        except ValueError:
            self.log.error("cloud pull returned invalid JSON")
            return False
        if not isinstance(records, list):
            self.log.error("cloud pull did not return a session list")
            return False
        if self.store.merge(records):
            self.log.info("cloud pull merged remote changes into sessions.json")
            if self.on_change:
                self.on_change()
        self._set_status(f"Synced {datetime.now():%H:%M}")
        return True

    def push(self) -> bool:
        if not self.configured():
            return False
        # Dirty until the push lands, so any failure is retried by the worker.
        self._dirty.set()
        local = self.store.load()
        body = {"sessions": local}
        try:
            response = self._http.post(
                self._endpoint(), headers=self._headers(), json=body, timeout=30
            )
        except requests.RequestException as exc:
            self.log.warning("cloud push offline: %s", exc)
            self._set_status("Offline — will retry")
            return False
        if response.status_code != 200:
            self._log_api_error("push", response)
            return False
        try:
            records = (response.json() or {}).get("sessions")
        except ValueError:
            records = None
        if isinstance(records, list) and self.store.merge(records):
            if self.on_change:
                self.on_change()
        self._dirty.clear()
        self._set_status(f"Synced {datetime.now():%H:%M}")
        self.log.info("pushed %s session(s) to %s", len(local), self._cloud.get("api_url"))
        return True

    def _log_api_error(self, action: str, response: requests.Response) -> None:
        detail = ""
        try:
            detail = (response.json() or {}).get("error", "")
        except ValueError:
            detail = (response.text or "")[:200]
        hint = {
            401: "the sync token does not match SYNC_TOKEN on the server",
            404: "the API route is missing (is the site deployed?)",
            500: "the server is missing its D1 binding or secret",
        }.get(response.status_code, "unexpected response")
        self.log.error("%s failed: HTTP %s (%s) — %s", action, response.status_code, detail, hint)
        self._set_status(f"Sync failed ({response.status_code})")

    def sync_now(self) -> bool:
        pulled = self.pull()
        pushed = self.push()
        return pulled or pushed

    # ---------------------------------------------------------------- triggers
    def request_push(self) -> None:
        self._dirty.set()
        self._wake.set()

    def request_sync(self) -> None:
        self._force.set()
        self._wake.set()

    def flush(self, timeout: float = 4.0) -> None:
        if not self.configured() or not self._dirty.is_set():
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
                self.log.exception("initial cloud sync failed")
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
                if forced or self._dirty.is_set():
                    self.push()
            except Exception:
                self.log.exception("background cloud sync failed")
                self._set_status("Sync error — will retry")
                self._dirty.set()
