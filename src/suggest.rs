//! The desktop Suggest dialog sends a note through the same endpoint as the
//! website's Suggest pill: POST /api/suggest with the Google Form field
//! `entry.1932994291`. Only the typed note and short diagnostics go.
//! A 401/403 answer or `formClosed` means the form only takes signed-in
//! people; the app then offers the pre-filled GitHub issue instead.

use std::time::Duration;

use serde_json::Value;

pub const MAX_CHARS: usize = 2000;
pub const ENTRY_ID: &str = "1932994291";
pub const REPO_URL: &str = "https://github.com/parth-soni-10/Game-Data";
pub const SUCCESS: &str = "Thank you. Your note is on its way.";
pub const HELP_FORM: &str =
    "The note also carries the app version and system details. It goes only when you tap Send.";
pub const HELP_FALLBACK: &str = "This app sends the note as a GitHub issue. You need a GitHub account to post it. The note also carries the app version and system details.";
pub const SHORT_NOTE: &str = "A few words, please.";
pub const CLOSED_NOTE: &str =
    "The suggestion box is closed. Tap Open GitHub to send the note instead.";
pub const FAILED_NOTE: &str = "The note did not go through. Check the connection and try again.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuggestOutcome {
    Sent,
    FormClosed,
    Failed,
}

/// The suggest endpoint lives on the same site as the upload endpoint.
pub fn suggest_endpoint_for(upload_endpoint: &str) -> String {
    let trimmed = upload_endpoint.trim().trim_end_matches('/');
    if let Some(base) = trimmed.strip_suffix("/upload") {
        return format!("{base}/suggest");
    }
    if let Some((base, _)) = trimmed.rsplit_once('/') {
        if !base.is_empty() {
            return format!("{base}/suggest");
        }
    }
    "https://gamehours.pages.dev/api/suggest".into()
}

pub fn suggest_endpoint() -> String {
    suggest_endpoint_for(&crate::upload::endpoint())
}

/// Same message the website sends: trimmed note, then diagnostics after a
/// blank line and `---` when diagnostics are present.
pub fn message(text: &str, diagnostics: &str) -> String {
    let note: String = text.trim().chars().take(MAX_CHARS).collect();
    if diagnostics.trim().is_empty() {
        return note;
    }
    format!("{note}\n\n---\n{diagnostics}")
}

/// application/x-www-form-urlencoded, matching the website's URLSearchParams.
fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push_str(&format!("{byte:02X}"));
            }
        }
    }
    out
}

pub fn form_body(entry_id: &str, body: &str) -> String {
    format!("entry.{entry_id}={}", encode_component(body))
}

pub fn issue_title(text: &str) -> String {
    let first_line: String = text
        .trim()
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(60)
        .collect();
    let first_line = first_line.trim();
    if first_line.is_empty() {
        "Suggestion".into()
    } else {
        format!("Suggestion: {first_line}")
    }
}

pub fn issue_url(title: &str, text: &str, diagnostics: &str) -> String {
    format!(
        "{REPO_URL}/issues/new?title={}&body={}",
        encode_component(title),
        encode_component(&message(text, diagnostics))
    )
}

/// Short diagnostics only: page name, app version and system name. No key,
/// username, file paths or session data.
pub fn diagnostics(version: &str) -> String {
    format!(
        "Page app\nSite {version}\nBrowser Game Hours desktop ({})",
        std::env::consts::OS
    )
}

fn classify(status: u16, body: &Value) -> SuggestOutcome {
    let form_closed = body.get("formClosed").and_then(Value::as_bool) == Some(true);
    if status == 401 || status == 403 || form_closed {
        return SuggestOutcome::FormClosed;
    }
    if (200..300).contains(&status) && body.get("ok").and_then(Value::as_bool) == Some(true) {
        SuggestOutcome::Sent
    } else {
        SuggestOutcome::Failed
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .user_agent(concat!(
            "GameHours/",
            env!("CARGO_PKG_VERSION"),
            " (+desktop)"
        ))
        .build()
}

fn send_with(agent: &ureq::Agent, endpoint: &str, note: &str, diagnostics: &str) -> SuggestOutcome {
    let body = form_body(ENTRY_ID, &message(note, diagnostics));
    match agent
        .post(endpoint)
        .set(
            "Content-Type",
            "application/x-www-form-urlencoded; charset=UTF-8",
        )
        .set("Accept", "application/json")
        .send_string(&body)
    {
        Ok(response) => {
            let status = response.status();
            let reply = response.into_json::<Value>().unwrap_or(Value::Null);
            classify(status, &reply)
        }
        Err(ureq::Error::Status(code, response)) => {
            let reply = response.into_json::<Value>().unwrap_or(Value::Null);
            classify(code, &reply)
        }
        Err(err) => {
            log::warn!("suggest request failed: {err}");
            SuggestOutcome::Failed
        }
    }
}

pub fn send_note(note: &str, diagnostics: &str) -> SuggestOutcome {
    send_with(&agent(), &suggest_endpoint(), note, diagnostics)
}

/// Open the pre-filled GitHub issue in the default browser.
pub fn open_issue(title: &str, text: &str, diagnostics: &str) -> Result<(), String> {
    open::that(issue_url(title, text, diagnostics))
        .map_err(|err| format!("Could not open GitHub: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;

    #[derive(Debug)]
    struct Seen {
        method: String,
        path: String,
        content_type: String,
        body: String,
    }

    /// Local server that reads one request per scripted reply and keeps each
    /// request for the test.
    fn scripted(replies: Vec<(u16, Value)>) -> (String, thread::JoinHandle<Vec<Seen>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let addr = listener.local_addr().expect("addr");
        let handle = thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut seen = Vec::new();
            while seen.len() < replies.len() && std::time::Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut data = Vec::new();
                        let mut buf = [0u8; 4096];
                        let mut header_end = None;
                        let mut content_len = 0usize;
                        loop {
                            let read = stream.read(&mut buf).unwrap_or(0);
                            if read == 0 {
                                break;
                            }
                            data.extend_from_slice(&buf[..read]);
                            if header_end.is_none() {
                                if let Some(pos) =
                                    data.windows(4).position(|window| window == b"\r\n\r\n")
                                {
                                    header_end = Some(pos + 4);
                                    let headers =
                                        String::from_utf8_lossy(&data[..pos]).to_lowercase();
                                    for line in headers.lines() {
                                        if let Some(value) = line.strip_prefix("content-length:") {
                                            content_len = value.trim().parse().unwrap_or(0);
                                        }
                                    }
                                }
                            }
                            if let Some(end) = header_end {
                                if data.len() >= end + content_len {
                                    break;
                                }
                            }
                        }
                        let end = header_end.unwrap_or(data.len());
                        let head = String::from_utf8_lossy(&data[..end]).to_string();
                        let mut lines = head.lines();
                        let first_line = lines.next().unwrap_or("");
                        let mut parts = first_line.split_whitespace();
                        let method = parts.next().unwrap_or_default().to_string();
                        let path = parts.next().unwrap_or_default().to_string();
                        let content_type = lines
                            .find_map(|line| {
                                line.to_lowercase()
                                    .strip_prefix("content-type:")
                                    .map(|value| value.trim().to_string())
                            })
                            .unwrap_or_default();
                        let body =
                            String::from_utf8_lossy(&data[end..end + content_len]).to_string();
                        let (status, reply) = &replies[seen.len()];
                        let text = reply.to_string();
                        let response = format!(
                            "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                            text.len()
                        );
                        let _ = stream.write_all(response.as_bytes());
                        let _ = stream.flush();
                        seen.push(Seen {
                            method,
                            path,
                            content_type,
                            body,
                        });
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
            seen
        });
        (format!("http://{addr}/api/suggest"), handle)
    }

    fn test_agent() -> ureq::Agent {
        ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(5))
            .build()
    }

    #[test]
    fn helpers_match_the_website_suggest_widget() {
        assert_eq!(MAX_CHARS, 2000);
        assert_eq!(ENTRY_ID, "1932994291");
        assert_eq!(REPO_URL, "https://github.com/parth-soni-10/Game-Data");
        let diagnostics = "Page app\nSite 2.12.0\nBrowser Test";
        assert_eq!(
            message("  Bigger text.  ", diagnostics),
            format!("Bigger text.\n\n---\n{diagnostics}")
        );
        assert_eq!(message("Hello ", ""), "Hello");
        let long = "a".repeat(2050);
        assert_eq!(message(&long, "").chars().count(), 2000);
        assert_eq!(
            form_body(ENTRY_ID, "Bigger text.\nThanks & bye"),
            "entry.1932994291=Bigger+text.%0AThanks+%26+bye"
        );
        assert_eq!(
            form_body(ENTRY_ID, &message(" Bigger text. ", "diag"),),
            "entry.1932994291=Bigger+text.%0A%0A---%0Adiag"
        );
        assert_eq!(issue_title("   "), "Suggestion");
        assert_eq!(issue_title("Bigger text\nmore"), "Suggestion: Bigger text");
        let url = issue_url("Suggestion: Bigger text", "Bigger text", diagnostics);
        assert!(url.starts_with("https://github.com/parth-soni-10/Game-Data/issues/new?title="));
        assert!(url.contains("body="));
        assert!(url.contains("Site+2.12.0"));
        assert!(url.contains("Page+app"));
        assert!(!url.contains(' '));
    }

    #[test]
    fn diagnostics_carry_only_page_version_and_system() {
        let text = diagnostics("2.12.0");
        assert_eq!(
            text,
            format!(
                "Page app\nSite 2.12.0\nBrowser Game Hours desktop ({})",
                std::env::consts::OS
            )
        );
    }

    #[test]
    fn suggest_endpoint_shares_the_upload_site() {
        assert_eq!(
            suggest_endpoint_for("https://gamehours.pages.dev/api/upload"),
            "https://gamehours.pages.dev/api/suggest"
        );
        assert_eq!(
            suggest_endpoint_for("http://127.0.0.1:9/api/upload"),
            "http://127.0.0.1:9/api/suggest"
        );
        assert_eq!(
            suggest_endpoint_for("not a url"),
            "https://gamehours.pages.dev/api/suggest"
        );
    }

    #[test]
    fn send_note_posts_the_site_form_body_and_reads_the_answer() {
        let (url, server) = scripted(vec![(200, json!({ "ok": true }))]);
        let outcome = send_with(
            &test_agent(),
            &url,
            " Bigger text. ",
            "Page app\nSite 2.12.0\nBrowser Test",
        );
        assert_eq!(outcome, SuggestOutcome::Sent);
        let seen = server.join().expect("server");
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].method, "POST");
        assert_eq!(seen[0].path, "/api/suggest");
        assert_eq!(
            seen[0].content_type,
            "application/x-www-form-urlencoded; charset=utf-8"
        );
        assert_eq!(
            seen[0].body,
            "entry.1932994291=Bigger+text.%0A%0A---%0APage+app%0ASite+2.12.0%0ABrowser+Test"
        );
    }

    #[test]
    fn closed_form_and_failures_map_like_the_website() {
        let (url, server) = scripted(vec![
            (401, json!({ "ok": false, "formClosed": true })),
            (403, json!({ "ok": false })),
            (200, json!({ "ok": false, "formClosed": true })),
            (502, json!({ "ok": false })),
            (200, json!({ "ok": false })),
            (200, json!({ "ok": true })),
        ]);
        for expected in [
            SuggestOutcome::FormClosed,
            SuggestOutcome::FormClosed,
            SuggestOutcome::FormClosed,
            SuggestOutcome::Failed,
            SuggestOutcome::Failed,
            SuggestOutcome::Sent,
        ] {
            let outcome = send_with(&test_agent(), &url, "Bigger text.", "diag");
            assert_eq!(outcome, expected);
        }
        assert_eq!(server.join().expect("server").len(), 6);
    }

    #[test]
    fn unreachable_endpoint_is_a_failed_send() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        drop(listener);
        let outcome = send_with(
            &test_agent(),
            &format!("http://{addr}/api/suggest"),
            "Bigger text.",
            "diag",
        );
        assert_eq!(outcome, SuggestOutcome::Failed);
    }

    #[test]
    fn send_returns_on_a_background_thread() {
        let (url, server) = scripted(vec![(200, json!({ "ok": true }))]);
        let agent = test_agent();
        let (tx, rx) = mpsc::channel();
        let endpoint = url.clone();
        thread::spawn(move || {
            let outcome = send_with(&agent, &endpoint, "Bigger text.", "diag");
            let _ = tx.send(outcome);
        })
        .join()
        .expect("thread");
        assert_eq!(rx.try_recv().expect("outcome"), SuggestOutcome::Sent);
        assert_eq!(server.join().expect("server").len(), 1);
    }
}
