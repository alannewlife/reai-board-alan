//! The keyboard Alan last talked to, by its Bluetooth name. The SDK works that
//! name out from a USB session and keeps it in memory only: after a restart it
//! waits for the cable before it so much as scans for the keyboard over
//! Bluetooth. Alan writes the name down instead, and hands it back at start,
//! so the keyboard is found over Bluetooth with no cable at all.
//!
//! It does not go the other way round: a keyboard Alan has never seen over USB
//! has no name here, and is not looked for.

use std::fs;
use std::io;
use std::path::Path;

const FILE: &str = "ble-target";
/// How the SDK names a board over Bluetooth: `REAI_VB_`, then eight hex digits.
const PREFIX: &str = "REAI_VB_";

/// The name written down before, if the file holds one.
pub fn load(dir: &Path) -> Option<String> {
    let name = fs::read_to_string(dir.join(FILE)).ok()?;
    let name = name.trim();
    is_a_board(name).then(|| name.to_string())
}

/// Writes the name down for the next start, replacing what was there.
pub fn save(dir: &Path, name: &str) -> io::Result<()> {
    if !is_a_board(name) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("not a board's Bluetooth name: {name:?}")));
    }
    fs::create_dir_all(dir)?;
    // Written beside the real file and moved into place, so a crash midway
    // cannot leave half a name behind.
    let staging = dir.join(format!(".{FILE}.tmp"));
    fs::write(&staging, name)?;
    fs::rename(&staging, dir.join(FILE))
}

/// Whether `name` is what the SDK calls a board. A chip id of zeroes is what a
/// probe that fell short reports; no board carries it.
fn is_a_board(name: &str) -> bool {
    match name.strip_prefix(PREFIX) {
        Some(chip) => {
            chip.len() == 8 && chip.bytes().all(|byte| byte.is_ascii_hexdigit()) && chip.bytes().any(|byte| byte != b'0')
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    /// A fresh folder for each test, so tests never touch the real file.
    fn scratch(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("reai-board-alan-ble-target-{}-{}", std::process::id(), test));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn nothing_written_down_is_no_keyboard() {
        assert_eq!(load(&scratch("empty")), None);
    }

    #[test]
    fn what_is_written_down_is_read_back() {
        let dir = scratch("roundtrip");
        save(&dir, "REAI_VB_1C06EA2A").unwrap();
        assert_eq!(load(&dir).as_deref(), Some("REAI_VB_1C06EA2A"));

        // Another keyboard later replaces it, and nothing else is left behind.
        save(&dir, "REAI_VB_00a1b2c3").unwrap();
        assert_eq!(load(&dir).as_deref(), Some("REAI_VB_00a1b2c3"));
        let left: Vec<OsString> = fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(left, [OsString::from("ble-target")]);

        // A saved folder is saved into again without complaint.
        save(&dir, "REAI_VB_00a1b2c3").unwrap();
        assert_eq!(load(&dir).as_deref(), Some("REAI_VB_00a1b2c3"));
    }

    #[test]
    fn a_file_that_does_not_name_a_board_is_ignored() {
        let dir = scratch("broken");
        for text in ["", "REAI_VB_", "REAI_VB_12345", "REAI_VB_123456789", "REAI_VB_ZZZZZZZZ", "REAI_VB_00000000", "my keyboard"] {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(FILE), text).unwrap();
            assert_eq!(load(&dir), None, "{text:?}");
        }
    }

    #[test]
    fn only_a_board_s_name_is_written_down() {
        let dir = scratch("refuse");
        assert!(save(&dir, "REAI_VB_00000000").is_err());
        assert!(save(&dir, "whatever").is_err());
        assert_eq!(load(&dir), None);
    }

    #[test]
    fn a_folder_that_is_not_there_yet_is_made() {
        let dir = scratch("new-folder").join("deeper");
        save(&dir, "REAI_VB_1C06EA2A").unwrap();
        assert_eq!(load(&dir).as_deref(), Some("REAI_VB_1C06EA2A"));
    }
}
