//! Stages the board SDK's microphone driver, then runs Tauri's build script.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const DRIVER: &str = "ReAIVibeBoard.driver";
const DRIVER_BINARY: &str = "Contents/MacOS/ReAIVibeBoard";

fn main() {
    match stage_mic_driver() {
        // Re-stage whenever the SDK builds a new driver.
        Ok(Some(built)) => println!("cargo:rerun-if-changed={}", built.display()),
        Ok(None) => {}
        Err(error) => panic!("cannot stage the virtual mic driver: {error}"),
    }
    tauri_build::build()
}

/// Copies the driver the SDK built into `ReAIVibeBoard.driver/` next to this
/// crate, where `tauri build` ships it as a resource. Tauri requires a bundled
/// resource to exist when the crate compiles, so this has to happen here,
/// after the SDK's build script has produced the driver.
/// Returns the built binary, for change detection.
#[cfg(target_os = "macos")]
fn stage_mic_driver() -> io::Result<Option<PathBuf>> {
    let (Some(manifest_dir), Some(out_dir)) = (
        std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from),
        std::env::var_os("OUT_DIR").map(PathBuf::from),
    ) else {
        return Ok(None);
    };
    // <target>/<profile>/build/<this crate>/<hash>/out → <target>/<profile>/build
    let Some(builds) = out_dir.ancestors().nth(3) else {
        return Ok(None);
    };
    let Some(built) = newest_driver_build(builds)? else {
        if !manifest_dir.join(DRIVER).is_dir() {
            println!("cargo:warning=the board SDK has not built its microphone driver yet, so this build cannot bundle it");
        }
        return Ok(None);
    };
    let binary = built.join(DRIVER_BINARY);
    let staged = manifest_dir.join(DRIVER).join(DRIVER_BINARY);
    // `fs::copy` gives the copy the current time, so a staged copy is newer
    // than what it was copied from until a newer build shows up.
    let stale = match fs::metadata(&staged).and_then(|meta| meta.modified()) {
        Ok(copied_at) => copied_at < fs::metadata(&binary)?.modified()?,
        Err(_) => true,
    };
    if stale {
        let staging = manifest_dir.join(format!(".{DRIVER}.staging"));
        let _ = fs::remove_dir_all(&staging);
        copy_tree(&built, &staging)?;
        match fs::remove_dir_all(manifest_dir.join(DRIVER)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        fs::rename(&staging, manifest_dir.join(DRIVER))?;
    }
    Ok(Some(binary))
}

#[cfg(not(target_os = "macos"))]
fn stage_mic_driver() -> io::Result<Option<PathBuf>> {
    Ok(None)
}

/// The `reai-board-sdk` build folder holding the most recently built driver.
/// Cargo lays build folders out as `<name>-<hash>`, or on newer versions
/// `<name>/<hash>`; look under both.
#[cfg(target_os = "macos")]
fn newest_driver_build(builds: &Path) -> io::Result<Option<PathBuf>> {
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(builds)? {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().starts_with("reai-board-sdk") {
            continue;
        }
        let mut folders = vec![entry.path()];
        if let Ok(hashes) = fs::read_dir(entry.path()) {
            folders.extend(hashes.flatten().map(|hash| hash.path()));
        }
        for folder in folders {
            let driver = folder.join("out").join("driver-build").join(DRIVER);
            let Ok(built_at) = fs::metadata(driver.join(DRIVER_BINARY)).and_then(|meta| meta.modified())
            else {
                continue;
            };
            if newest.as_ref().is_none_or(|(at, _)| built_at > *at) {
                newest = Some((built_at, driver));
            }
        }
    }
    Ok(newest.map(|(_, driver)| driver))
}

/// Copies a folder tree, keeping file permissions (the driver's executable bit).
#[cfg(target_os = "macos")]
fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
