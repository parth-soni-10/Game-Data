# Local read-only API

Game Hours can start a small local HTTP server for other tools on the same PC.
It is off by default. It starts only when the app is launched with the explicit
`--local-api` flag. There is no Settings switch for it.

## Start

```text
gamehours-windows-x64.exe --local-api
```

The server listens on `127.0.0.1:47800` only (IPv4 loopback). It does not bind
another interface, so other devices on the network cannot connect. If port
47800 is already in use, the app logs that the local API did not start and
keeps running. The listener stops when the app exits.

## Routes

All routes are read-only. Only `GET` is accepted. Other methods on a known
route return `405 Method Not Allowed`, and unknown paths return `404 Not Found`.
No route writes or changes stored data. Responses use
`Content-Type: application/json; charset=utf-8`, `Cache-Control: no-store` and
`X-Content-Type-Options: nosniff`.

| Route | Data | Shape |
|---|---|---|
| `GET /api/sessions` | Local session ledger (`SessionStore::records()`), including the same fields as Settings → Data → Export JSON. | JSON array of session objects. |
| `GET /api/library` | Library games from the app's existing scan snapshot (`ScanState.results`), the same rows the Library screen shows. | JSON array of scanned game objects. |
| `GET /api/daily` | Play seconds per local day from non-deleted sessions, using the same midnight and pause-segment clipping as the recap. | JSON array of `{ "date": "YYYY-MM-DD", "seconds": N }` entries in date order, the same entry shape as `playDays` in the public profile JSON. Days with no play time are left out. |
| `GET /api/finish-by` | Finish-by plans for queued games (`backlog`, `playing` and `on_hold` rows) from the same `finish_by_plan` calculation as the Plan screen. | JSON array of finish-by plan objects. |

`/api/sessions` returns the session export shape: `id`, `game`, `start`, `end`,
`duration`, optional `deleted`, and the saved extra fields such as `store`,
`rating`, `finished`, `streamed` and `streamClient` at the top level of each
object. `streamed` is `true` only on a cloud-gaming session, and
`streamClient` names the client when known (`geforce-now`, `xbox-cloud-gaming`
or `steam-link`).

`/api/library` returns the `ScannedGame` fields: `name`, `store`, `source`,
`install_dir`, `exe_path`, `appid`, `kind` (`steam`, `store`, `folder`,
`registry` or `running`) and `running`.

`/api/finish-by` returns one object per queued game with `game`, `status`,
`tracked_seconds`, `expected_hours`, `remaining_hours`, `target_date`,
`hours_per_week`, `finish_on`, `required_hours_per_week` and `past_target`.
Dates are `YYYY-MM-DD` strings or `null`. `target_date` is the saved finish-by
date, and `hours_per_week` is the saved weekly target where set. When a date is
set, `required_hours_per_week` shows the weekly hours needed to reach it. When
weekly hours are set, `finish_on` shows the projected date from the remaining
hours. Both stay `null` when the expected length is unknown or the target is
missing. Finished and dropped rows are left out.

## Example responses

These examples are produced by the local API in the test
`localapi::tests::docs_examples_match_real_responses` and checked verbatim
against the real server response.

`GET /api/sessions` with one saved session:

```json
[
  {
    "id": "s1",
    "game": "Hades II",
    "start": "2026-12-27T20:00:00Z",
    "end": "2026-12-27T21:00:00Z",
    "duration": 3600,
    "store": "Steam"
  }
]
```

`GET /api/library` with one scanned Steam game:

```json
[
  {
    "name": "Hades II",
    "store": "Steam",
    "source": "Steam",
    "install_dir": "C:\\Games\\Hades II",
    "exe_path": "C:\\Games\\Hades II\\Hades2.exe",
    "appid": "1145350",
    "kind": "steam",
    "running": false
  }
]
```

`GET /api/finish-by` with one queued game with no finish-by target or expected
length yet:

```json
[
  {
    "game": "unplanned",
    "status": "backlog",
    "tracked_seconds": 0,
    "expected_hours": 8.0,
    "remaining_hours": 8.0,
    "target_date": null,
    "hours_per_week": 0.0,
    "finish_on": null,
    "required_hours_per_week": null,
    "past_target": false
  }
]
```

Target dates, weekly hours, projected dates and unknown lengths are checked in
`localapi::tests::finish_by_endpoint_exposes_targets_and_derived_dates`.

`GET /api/daily` is checked in
`localapi::tests::daily_endpoint_sums_real_local_days_with_midnight_splits`
with a session that crosses local midnight and a second session on the next
day; it returns `{"date":"2026-12-27","seconds":1800}` and
`{"date":"2026-12-28","seconds":5400}`.
