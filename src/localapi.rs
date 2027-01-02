//! Optional local read-only HTTP API for play history.
//!
//! The server starts only when the app is launched with `--local-api` and
//! listens on 127.0.0.1 only. It exposes the data the app already holds: the
//! session ledger in its existing export shape, the Library scan results and
//! the per-day play totals derived with the same clipping rules as the recap.
//! It never writes or changes stored data.

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use chrono::NaiveDate;
use serde::Serialize;

use crate::shared::Shared;
use crate::store::Session;
use crate::timeutil::{local_date, parse_iso};

pub const FLAG: &str = "--local-api";
/// Fixed loopback port used when the app is launched with `--local-api`.
pub const PORT: u16 = 47800;

/// True when the launch arguments contain the explicit local API flag.
pub fn flag_requested(args: &[String]) -> bool {
    args.iter().any(|arg| arg == FLAG)
}

/// Running local API server. Dropping the handle stops the listener thread.
pub struct ServerHandle {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl ServerHandle {
    pub fn address(&self) -> SocketAddr {
        self.address
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Start the server only when the launch arguments include `--local-api`.
pub fn start_from_args(
    args: &[String],
    shared: Arc<Shared>,
    port: u16,
) -> Result<Option<ServerHandle>, String> {
    if !flag_requested(args) {
        return Ok(None);
    }
    start(shared, port).map(Some)
}

/// Bind 127.0.0.1 only and serve read-only GET routes. Port 0 lets the OS pick
/// a free port, which the tests use.
pub fn start(shared: Arc<Shared>, port: u16) -> Result<ServerHandle, String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .map_err(|err| format!("could not bind 127.0.0.1:{port}: {err}"))?;
    let address = listener
        .local_addr()
        .map_err(|err| format!("could not read local API address: {err}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|err| format!("could not set local API listener mode: {err}"))?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let join = thread::Builder::new()
        .name("local-api".into())
        .spawn(move || {
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => handle_connection(stream, shared.as_ref()),
                    Err(err) if err.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(15));
                    }
                    Err(_) => thread::sleep(Duration::from_millis(50)),
                }
            }
        })
        .map_err(|err| format!("could not start local API thread: {err}"))?;
    Ok(ServerHandle {
        address,
        stop,
        join: Some(join),
    })
}

fn handle_connection(mut stream: TcpStream, shared: &Shared) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let Some((method, target)) = read_request(&mut stream) else {
        return;
    };
    let path = target.split('?').next().unwrap_or("");
    let known = matches!(
        path,
        "/api/sessions" | "/api/library" | "/api/daily" | "/api/finish-by"
    );
    let response = match (method.as_str(), path) {
        ("GET", "/api/sessions") => json_response(&shared.sessions.records()),
        ("GET", "/api/library") => {
            let games: Vec<crate::scan::ScannedGame> = shared.scan_snapshot().results;
            json_response(&games)
        }
        ("GET", "/api/daily") => {
            let totals = daily_totals(&shared.sessions.records());
            json_response(&totals)
        }
        ("GET", "/api/finish-by") => {
            let today = local_date(crate::timeutil::utcnow());
            let plans = crate::extras::finish_by_plan(
                &shared.extras_snapshot(),
                &shared.sessions.records(),
                today,
            );
            let rows: Vec<FinishByApiRow> = plans.into_iter().map(FinishByApiRow::from).collect();
            json_response(&rows)
        }
        (_, _) if known => error_response(405, "Method Not Allowed", "method not allowed"),
        _ => error_response(404, "Not Found", "not found"),
    };
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn read_request(stream: &mut TcpStream) -> Option<(String, String)> {
    let mut data = Vec::new();
    let mut buf = [0u8; 1024];
    while data.len() < 16 * 1024 {
        let read = stream.read(&mut buf).ok()?;
        if read == 0 {
            break;
        }
        data.extend_from_slice(&buf[..read]);
        if data.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&data);
    let line = text.lines().next()?.trim_end_matches('\r');
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    Some((method, target))
}

fn json_response<T: Serialize>(value: &T) -> String {
    match serde_json::to_string_pretty(value) {
        Ok(body) => http_response(200, "OK", &body, None),
        Err(_) => error_response(500, "Internal Server Error", "could not serialize data"),
    }
}

fn error_response(status: u16, reason: &str, message: &str) -> String {
    let body = serde_json::to_string_pretty(&serde_json::json!({ "error": message }))
        .unwrap_or_else(|_| "{\"error\":\"error\"}".into());
    let extra = if status == 405 {
        Some("Allow: GET\r\n")
    } else {
        None
    };
    http_response(status, reason, &body, extra)
}

fn http_response(status: u16, reason: &str, body: &str, extra: Option<&str>) -> String {
    format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n{}Connection: close\r\n\r\n{body}",
        body.len(),
        extra.unwrap_or("")
    )
}

/// One queued game's finish-by plan with dates as YYYY-MM-DD strings.
#[derive(Clone, Debug, Serialize)]
struct FinishByApiRow {
    game: String,
    status: String,
    tracked_seconds: i64,
    expected_hours: f64,
    remaining_hours: f64,
    target_date: Option<String>,
    hours_per_week: f64,
    finish_on: Option<String>,
    required_hours_per_week: Option<f64>,
    past_target: bool,
}

impl From<crate::extras::FinishByPlan> for FinishByApiRow {
    fn from(plan: crate::extras::FinishByPlan) -> Self {
        let date_text = |date: chrono::NaiveDate| date.format("%Y-%m-%d").to_string();
        Self {
            game: plan.game,
            status: plan.status,
            tracked_seconds: plan.tracked_seconds,
            expected_hours: plan.expected_hours,
            remaining_hours: plan.remaining_hours,
            target_date: plan.target_date.map(date_text),
            hours_per_week: plan.hours_per_week,
            finish_on: plan.finish_on.map(date_text),
            required_hours_per_week: plan.required_hours_per_week,
            past_target: plan.past_target,
        }
    }
}

/// One local day of play time. Same shape as `playDays` entries in the public
/// profile JSON: `{ "date": "YYYY-MM-DD", "seconds": N }`.
#[derive(Clone, Debug, Serialize)]
struct DailyTotal {
    date: String,
    seconds: i64,
}

/// Per-day totals for every local day with play time, from non-deleted
/// sessions and the same midnight/segment clipping as the recap.
fn daily_totals(records: &[Session]) -> Vec<DailyTotal> {
    let live: Vec<&Session> = records.iter().filter(|record| !record.deleted).collect();
    let mut first: Option<NaiveDate> = None;
    let mut last: Option<NaiveDate> = None;
    let mut include = |day: NaiveDate| {
        first = Some(first.map_or(day, |value| value.min(day)));
        last = Some(last.map_or(day, |value| value.max(day)));
    };
    for record in &live {
        if let Some(spans) = record.segment_spans() {
            for (start, end) in spans {
                include(local_date(start));
                include(local_date(end));
            }
        } else {
            let (Some(start), Some(end)) = (parse_iso(&record.start), parse_iso(&record.end))
            else {
                continue;
            };
            include(local_date(start));
            include(local_date(end));
        }
    }
    let (Some(mut day), Some(end_day)) = (first, last) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut guard = 0;
    while day <= end_day && guard < 20_000 {
        let seconds: i64 = live
            .iter()
            .map(|record| crate::aggregate::clipped_seconds(record, day, day))
            .sum::<i64>()
            .max(0);
        if seconds > 0 {
            out.push(DailyTotal {
                date: day.format("%Y-%m-%d").to_string(),
                seconds,
            });
        }
        day += chrono::Duration::days(1);
        guard += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppPaths, Config, GameList};
    use crate::scan::{ScanKind, ScannedGame};
    use crate::store::SessionStore;
    use crate::timeutil::{format_iso, local_to_utc};
    use chrono::NaiveDate;
    use serde_json::{json, Map, Value};
    use std::fs;
    use std::path::PathBuf;
    use std::time::Duration;

    fn shared_at(root: PathBuf) -> Arc<Shared> {
        fs::create_dir_all(&root).expect("temp root");
        Shared::new(
            AppPaths { root: root.clone() },
            Config::default(),
            GameList::load(root.join("games.json")),
            SessionStore::load(root.join("sessions.json")),
        )
    }

    fn temp_shared() -> (PathBuf, Arc<Shared>) {
        let root = std::env::temp_dir().join(format!("gh-localapi-{}", uuid::Uuid::new_v4()));
        (root.clone(), shared_at(root))
    }

    fn session(id: &str, game: &str, start: &str, end: &str, store: &str) -> Session {
        let mut extra = Map::new();
        extra.insert("store".into(), json!(store));
        Session {
            id: id.into(),
            game: game.into(),
            start: start.into(),
            end: end.into(),
            duration: 0,
            deleted: false,
            extra,
        }
    }

    fn example_game() -> ScannedGame {
        ScannedGame {
            name: "Hades II".into(),
            store: "Steam".into(),
            source: "Steam",
            install_dir: r"C:\Games\Hades II".into(),
            exe_path: r"C:\Games\Hades II\Hades2.exe".into(),
            appid: Some("1145350".into()),
            kind: ScanKind::Steam,
            running: false,
        }
    }

    fn request(port: u16, method: &str, path: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect local API");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("read timeout");
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
        )
        .expect("write request");
        let mut raw = String::new();
        stream.read_to_string(&mut raw).expect("read response");
        let (head, body) = raw.split_once("\r\n\r\n").expect("http response");
        let status = head
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(0);
        (status, body.to_string())
    }

    fn doc_json_examples() -> Vec<String> {
        let docs = include_str!("../docs/local-api.md").replace("\r\n", "\n");
        let mut out = Vec::new();
        let mut rest = docs.as_str();
        while let Some(start) = rest.find("```json\n") {
            let after = &rest[start + "```json\n".len()..];
            let Some(end) = after.find("\n```") else {
                break;
            };
            out.push(after[..end].to_string());
            rest = &after[end + "\n```".len()..];
        }
        out
    }

    #[test]
    fn sessions_endpoint_returns_the_export_json_shape() {
        let (root, shared) = temp_shared();
        shared.sessions.add_session(session(
            "s1",
            "Hades II",
            "2026-12-27T20:00:00Z",
            "2026-12-27T21:00:00Z",
            "Steam",
        ));
        let server = start(shared.clone(), 0).expect("start server");
        assert_eq!(
            server.address().ip(),
            std::net::IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
        let (status, body) = request(server.address().port(), "GET", "/api/sessions");
        assert_eq!(status, 200);
        let live: Value = serde_json::from_str(&body).expect("sessions JSON");
        let export_path = root.join("sessions-export.json");
        shared.sessions.export_json(&export_path).expect("export");
        let exported: Value =
            serde_json::from_str(&fs::read_to_string(&export_path).unwrap()).expect("export JSON");
        assert_eq!(live, exported);
        assert_eq!(live[0]["id"], "s1");
        assert_eq!(live[0]["game"], "Hades II");
        assert_eq!(live[0]["duration"], 3600);
        assert_eq!(live[0]["store"], "Steam");
        drop(server);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn sessions_endpoint_shows_the_streamed_flag_and_client() {
        let (root, shared) = temp_shared();
        let mut record = session(
            "s1",
            "Hades II",
            "2026-12-27T20:00:00Z",
            "2026-12-27T21:00:00Z",
            "Manual",
        );
        record.set_streamed(true, Some(crate::streaming::CloudClient::SteamLink));
        shared.sessions.add_session(record);
        let server = start(shared.clone(), 0).expect("start server");
        let (status, body) = request(server.address().port(), "GET", "/api/sessions");
        assert_eq!(status, 200);
        let live: Value = serde_json::from_str(&body).expect("sessions JSON");
        assert_eq!(live[0]["streamed"], true);
        assert_eq!(live[0]["streamClient"], "steam-link");
        drop(server);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn library_endpoint_returns_the_library_scan_results() {
        let (root, shared) = temp_shared();
        shared.scan.lock().unwrap().results = vec![example_game()];
        let server = start(shared.clone(), 0).expect("start server");
        let (status, body) = request(server.address().port(), "GET", "/api/library");
        assert_eq!(status, 200);
        let live: Value = serde_json::from_str(&body).expect("library JSON");
        assert_eq!(live.as_array().map(Vec::len), Some(1));
        assert_eq!(live[0]["name"], "Hades II");
        assert_eq!(live[0]["store"], "Steam");
        assert_eq!(live[0]["source"], "Steam");
        assert_eq!(live[0]["kind"], "steam");
        assert_eq!(live[0]["appid"], "1145350");
        assert_eq!(live[0]["install_dir"], r"C:\Games\Hades II");
        assert!(!live[0]["running"].as_bool().unwrap_or(true));
        drop(server);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn daily_endpoint_sums_real_local_days_with_midnight_splits() {
        let (root, shared) = temp_shared();
        let day1 = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let day2 = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let start1 = local_to_utc(day1.and_hms_opt(23, 30, 0).unwrap()).unwrap();
        let end1 = local_to_utc(day2.and_hms_opt(0, 30, 0).unwrap()).unwrap();
        shared.sessions.add_session(session(
            "late",
            "Hades II",
            &format_iso(start1),
            &format_iso(end1),
            "Steam",
        ));
        let start2 = local_to_utc(day2.and_hms_opt(12, 0, 0).unwrap()).unwrap();
        let end2 = local_to_utc(day2.and_hms_opt(13, 0, 0).unwrap()).unwrap();
        shared.sessions.add_session(session(
            "noon",
            "Celeste",
            &format_iso(start2),
            &format_iso(end2),
            "Steam",
        ));
        let server = start(shared.clone(), 0).expect("start server");
        let (status, body) = request(server.address().port(), "GET", "/api/daily");
        assert_eq!(status, 200);
        let live: Value = serde_json::from_str(&body).expect("daily JSON");
        assert_eq!(
            live,
            json!([
                { "date": "2026-12-27", "seconds": 1800 },
                { "date": "2026-12-28", "seconds": 5400 }
            ])
        );
        drop(server);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn two_windows_accounts_get_only_their_own_local_api_data() {
        let base = std::env::temp_dir().join(format!("gh-localapi-users-{}", uuid::Uuid::new_v4()));
        let alice_root = crate::user_scope::root_for_identity(&base, r"PC\Alice");
        let bob_root = crate::user_scope::root_for_identity(&base, r"PC\Bob");
        let day = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let start_time = format_iso(local_to_utc(day.and_hms_opt(20, 0, 0).unwrap()).unwrap());
        let alice_end = format_iso(local_to_utc(day.and_hms_opt(21, 0, 0).unwrap()).unwrap());
        let bob_end = format_iso(local_to_utc(day.and_hms_opt(20, 30, 0).unwrap()).unwrap());

        let alice = shared_at(alice_root);
        alice.sessions.add_session(session(
            "alice-1",
            "Hades II",
            &start_time,
            &alice_end,
            "Steam",
        ));
        let bob = shared_at(bob_root);
        bob.sessions.add_session(session(
            "bob-1",
            "Stardew Valley",
            &start_time,
            &bob_end,
            "Steam",
        ));

        let alice_server = start(alice, 0).expect("start alice server");
        let bob_server = start(bob, 0).expect("start bob server");

        let (status, body) = request(alice_server.address().port(), "GET", "/api/sessions");
        assert_eq!(status, 200);
        let rows: Value = serde_json::from_str(&body).expect("alice sessions JSON");
        assert_eq!(rows.as_array().map(Vec::len), Some(1));
        assert_eq!(rows[0]["id"], "alice-1");
        assert_eq!(rows[0]["game"], "Hades II");

        let (status, body) = request(bob_server.address().port(), "GET", "/api/sessions");
        assert_eq!(status, 200);
        let rows: Value = serde_json::from_str(&body).expect("bob sessions JSON");
        assert_eq!(rows.as_array().map(Vec::len), Some(1));
        assert_eq!(rows[0]["id"], "bob-1");
        assert_eq!(rows[0]["game"], "Stardew Valley");

        let (status, body) = request(alice_server.address().port(), "GET", "/api/daily");
        assert_eq!(status, 200);
        assert_eq!(
            serde_json::from_str::<Value>(&body).expect("alice daily JSON"),
            json!([{ "date": "2026-12-27", "seconds": 3600 }])
        );
        let (status, body) = request(bob_server.address().port(), "GET", "/api/daily");
        assert_eq!(status, 200);
        assert_eq!(
            serde_json::from_str::<Value>(&body).expect("bob daily JSON"),
            json!([{ "date": "2026-12-27", "seconds": 1800 }])
        );

        drop(alice_server);
        drop(bob_server);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn endpoints_are_read_only_and_unknown_paths_are_404() {
        let (root, shared) = temp_shared();
        shared.sessions.add_session(session(
            "s1",
            "Hades II",
            "2026-12-27T20:00:00Z",
            "2026-12-27T21:00:00Z",
            "Steam",
        ));
        let server = start(shared.clone(), 0).expect("start server");
        let port = server.address().port();
        let (status, body) = request(port, "POST", "/api/sessions");
        assert_eq!(status, 405);
        let error: Value = serde_json::from_str(&body).expect("error JSON");
        assert_eq!(error["error"], "method not allowed");
        assert_eq!(shared.sessions.records().len(), 1);
        let (status, _) = request(port, "POST", "/api/finish-by");
        assert_eq!(status, 405);
        let (status, _) = request(port, "GET", "/api/does-not-exist");
        assert_eq!(status, 404);
        drop(server);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn no_flag_does_not_start_a_listener() {
        let (root, shared) = temp_shared();
        let args = vec!["gamehours.exe".to_string()];
        assert!(!flag_requested(&args));
        assert!(flag_requested(&["gamehours.exe".into(), FLAG.into()]));
        assert!(!flag_requested(&["--local-api=1".into()]));
        let held = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("hold a port");
        let port = held.local_addr().expect("held address").port();
        let result = start_from_args(&args, shared.clone(), port);
        assert!(result.is_ok(), "no-flag start must not try to bind");
        assert!(
            result.ok().flatten().is_none(),
            "no server handle without the flag"
        );
        assert!(
            start(shared.clone(), port).is_err(),
            "the held port proves the no-flag call did not bind it"
        );
        drop(held);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn finish_by_endpoint_exposes_targets_and_derived_dates() {
        let (root, shared) = temp_shared();
        let today = local_date(crate::timeutil::utcnow());
        let target = today + chrono::Duration::days(28);
        let target_text = target.format("%Y-%m-%d").to_string();
        shared.update_extras(|extras| {
            extras.add_backlog("Skyrim", 20.0, today);
            extras.set_backlog_target_date("Skyrim", &target_text);
            extras.add_backlog("Celeste", 10.0, today);
            extras.set_backlog_hours_per_week("Celeste", 5.0);
            extras.add_backlog("Unknown", 0.0, today);
            extras.set_backlog_hours_per_week("Unknown", 5.0);
            extras.add_backlog("No Target", 8.0, today);
        });
        let server = start(shared.clone(), 0).expect("start server");
        let (status, body) = request(server.address().port(), "GET", "/api/finish-by");
        assert_eq!(status, 200);
        let live: Value = serde_json::from_str(&body).expect("finish-by JSON");
        let rows = live.as_array().expect("finish-by array");
        let row = |game: &str| {
            rows.iter()
                .find(|row| row["game"] == game)
                .unwrap_or_else(|| panic!("missing {game} row"))
        };
        let skyrim = row("skyrim");
        assert_eq!(skyrim["target_date"], target_text);
        assert_eq!(skyrim["finish_on"], target_text);
        assert_eq!(skyrim["hours_per_week"], 0.0);
        let needed = skyrim["required_hours_per_week"].as_f64().unwrap();
        assert!((needed - 5.0).abs() < 1e-9, "{needed}");
        assert_eq!(skyrim["past_target"], false);

        let celeste = row("celeste");
        assert_eq!(celeste["target_date"], Value::Null);
        assert_eq!(celeste["hours_per_week"], 5.0);
        let projected = (today + chrono::Duration::days(14))
            .format("%Y-%m-%d")
            .to_string();
        assert_eq!(celeste["finish_on"], projected);

        let unknown = row("unknown");
        assert_eq!(unknown["target_date"], Value::Null);
        assert_eq!(unknown["hours_per_week"], 5.0);
        assert_eq!(unknown["finish_on"], Value::Null);
        assert_eq!(unknown["required_hours_per_week"], Value::Null);

        let no_target = row("no target");
        assert_eq!(no_target["target_date"], Value::Null);
        assert_eq!(no_target["hours_per_week"], 0.0);
        assert_eq!(no_target["finish_on"], Value::Null);
        assert_eq!(no_target["required_hours_per_week"], Value::Null);
        drop(server);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn docs_examples_match_real_responses() {
        let (root, shared) = temp_shared();
        shared.sessions.add_session(session(
            "s1",
            "Hades II",
            "2026-12-27T20:00:00Z",
            "2026-12-27T21:00:00Z",
            "Steam",
        ));
        shared.scan.lock().unwrap().results = vec![example_game()];
        let today = local_date(crate::timeutil::utcnow());
        shared.update_extras(|extras| {
            extras.add_backlog("Unplanned", 8.0, today);
        });
        let server = start(shared.clone(), 0).expect("start server");
        let port = server.address().port();
        let examples = doc_json_examples();
        assert!(examples.len() >= 3, "docs need three JSON examples");
        let (status, sessions) = request(port, "GET", "/api/sessions");
        assert_eq!(status, 200);
        assert_eq!(sessions.trim_end(), examples[0].trim_end());
        let (status, library) = request(port, "GET", "/api/library");
        assert_eq!(status, 200);
        assert_eq!(library.trim_end(), examples[1].trim_end());
        let (status, finish_by) = request(port, "GET", "/api/finish-by");
        assert_eq!(status, 200);
        assert_eq!(finish_by.trim_end(), examples[2].trim_end());
        drop(server);
        let _ = fs::remove_dir_all(root);
    }
}
