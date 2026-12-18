//! Login link and QR code for signing a phone into the same account.
//!
//! The link opens the existing web login page with the account key in the URL
//! fragment, which the browser never sends to the server. The login page reads
//! the key and removes it from the address bar and history.

/// The web login page that takes the account key.
pub const WEB_LOGIN_URL: &str = "https://gamehours.pages.dev/login.html";

/// A square QR matrix: `size` rows and columns, row-major, true is dark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrMatrix {
    pub size: usize,
    pub dark: Vec<bool>,
}

impl QrMatrix {
    pub fn is_dark(&self, row: usize, col: usize) -> bool {
        self.dark[row * self.size + col]
    }
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The web login link for one account key. The key sits after `#`, so it is
/// not sent to the server in the page request.
pub fn login_url(key: &str) -> String {
    format!("{WEB_LOGIN_URL}#key={}", percent_encode(key.trim()))
}

/// The link for the desktop "Open Web Dashboard" button, or `None` when the
/// app has no key yet.
pub fn dashboard_url(key: &str) -> Option<String> {
    let key = key.trim();
    if key.is_empty() {
        None
    } else {
        Some(login_url(key))
    }
}

/// Build the QR code for the login link of one account key.
pub fn login_qr(key: &str) -> Result<QrMatrix, String> {
    let link = login_url(key);
    let code = fast_qr::QRBuilder::new(link)
        .build()
        .map_err(|_| "Could not make the QR code".to_string())?;
    let size = code.size;
    let mut dark = Vec::with_capacity(size * size);
    for row in 0..size {
        dark.extend(code[row].iter().take(size).map(|module| module.value()));
    }
    Ok(QrMatrix { size, dark })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_link_has_the_web_login_page_and_the_key() {
        assert_eq!(
            login_url("abcd-efgh-jkmn-pqrs"),
            "https://gamehours.pages.dev/login.html#key=abcd-efgh-jkmn-pqrs"
        );
        assert_eq!(
            login_url("  Lime Otter-42  "),
            "https://gamehours.pages.dev/login.html#key=Lime%20Otter-42"
        );
        assert!(!login_url("abcd-efgh-jkmn-pqrs").contains("?key="));
    }

    #[test]
    fn dashboard_link_is_absent_without_a_key() {
        assert_eq!(dashboard_url(""), None);
        assert_eq!(dashboard_url("   "), None);
        assert_eq!(
            dashboard_url("  Lime Otter-42 "),
            Some(login_url("Lime Otter-42"))
        );
    }

    #[test]
    fn login_qr_has_finder_patterns_and_matches_its_size() {
        let key = "abcd-efgh-jkmn-pqrs";
        let qr = login_qr(key).expect("qr code");
        assert!(qr.size >= 21, "qr size {}", qr.size);
        assert_eq!(qr.dark.len(), qr.size * qr.size);
        // Top-left finder pattern: dark 7x7 border, light 5x5 ring, dark 3x3 core.
        for row in 0..7 {
            for col in 0..7 {
                let border = row == 0 || row == 6 || col == 0 || col == 6;
                let core = (2..=4).contains(&row) && (2..=4).contains(&col);
                assert_eq!(qr.is_dark(row, col), border || core, "cell {row},{col}");
            }
        }
        // The same key always makes the same code, and another key makes another.
        assert_eq!(login_qr(key).expect("qr code"), qr);
        assert_ne!(login_qr("wxyz-2345-6789-abcd").expect("qr code"), qr);
    }
}
