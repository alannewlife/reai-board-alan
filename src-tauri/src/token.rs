//! The host-binding token (firmware #13, v1.75+): the 16-byte secret the
//! keyboard uses to tell hosts apart. Whoever it is bound to keeps the
//! Bluetooth link; every other host is kicked ~3s into a connection. The
//! token is generated once, kept in the app data dir, and handed to the
//! SDK, which re-binds the keyboard to it on every USB plug — so Bluetooth
//! belongs to whichever app plugged in last, and day-to-day that is this one.

use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// Reads the persisted token, generating and saving one when the file is
/// absent or unreadable — a file that does not parse is as good as no token.
pub fn load_or_create(dir: &Path) -> std::io::Result<[u8; 16]> {
    let path = dir.join("host-token");
    if let Ok(text) = fs::read_to_string(&path) {
        if let Some(token) = parse_hex(text.trim()) {
            return Ok(token);
        }
        log::warn!("host-token does not hold 32 hex chars, writing a new one");
    }
    let token = random_token();
    fs::create_dir_all(dir)?;
    write_hex(&path, &token)?;
    Ok(token)
}

/// Uppercase hex, the form the SDK examples print and the logs use.
pub fn to_hex(token: &[u8; 16]) -> String {
    token.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn parse_hex(text: &str) -> Option<[u8; 16]> {
    let bytes = text.as_bytes();
    if bytes.len() != 32 || !bytes.iter().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut token = [0u8; 16];
    for (byte, pair) in token.iter_mut().zip(bytes.chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(token)
}

fn random_token() -> [u8; 16] {
    let mut token = [0u8; 16];
    getrandom::fill(&mut token).expect("the OS random source does not fail on macOS");
    token
}

fn write_hex(path: &Path, token: &[u8; 16]) -> std::io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(to_hex(token).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        let token = random_token();
        assert_eq!(parse_hex(&to_hex(&token)), Some(token));
    }

    #[test]
    fn rejects_wrong_shape() {
        assert_eq!(parse_hex(""), None);
        assert_eq!(parse_hex(&"A".repeat(31)), None);
        assert_eq!(parse_hex(&"A".repeat(33)), None);
        assert_eq!(parse_hex(&format!("{}GG", "A".repeat(30))), None);
        assert_eq!(parse_hex(&format!("{}+A", "A".repeat(30))), None);
    }

    #[test]
    fn keeps_one_token_across_calls_and_replaces_a_broken_file() {
        let dir = std::env::temp_dir().join(format!("alan-token-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let first = load_or_create(&dir).unwrap();
        assert_eq!(load_or_create(&dir).unwrap(), first, "the stored token is reused");
        fs::write(dir.join("host-token"), "not a token").unwrap();
        let replaced = load_or_create(&dir).unwrap();
        assert_ne!(replaced, first);
        assert_eq!(load_or_create(&dir).unwrap(), replaced);
        let _ = fs::remove_dir_all(&dir);
    }
}
