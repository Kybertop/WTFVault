use std::path::{Path, PathBuf};
use std::process::Command;

use super::discovery::KNOWN_FLAVORS;

pub const MAX_WINDOWS: u8 = 8;

/// Resolve the game from the configured installation, never a path from the webview.
pub fn game_executable(root: &Path, flavor: &str) -> Option<PathBuf> {
    if !KNOWN_FLAVORS.iter().any(|(id, _)| *id == flavor) {
        return None;
    }
    let dir = root.join(flavor);
    let canonical = dir.canonicalize().ok()?;
    if canonical.parent()? != root.canonicalize().ok()? {
        return None;
    }
    let names: &[&str] = match flavor {
        "_classic_" | "_classic_era_" | "_anniversary_" => &["WowClassic.exe", "Wow.exe"],
        "_ptr_" | "_xptr_" => &["WowT.exe", "WowB.exe", "Wow.exe"],
        _ => &["Wow.exe"],
    };
    names.iter().map(|name| dir.join(name)).find(|path| {
        path.is_file() && !path.is_symlink()
            && path.canonicalize().is_ok_and(|p| p.parent() == Some(canonical.as_path()))
    })
}

/// Launch separately to avoid passing a shell command or changing Config.wtf.
pub fn launch_windows(
    root: &Path, flavor: &str, windowed: bool, count: u8,
    mut spawn: impl FnMut(Command) -> std::io::Result<()>,
) -> Result<(), String> {
    if !(1..=MAX_WINDOWS).contains(&count) {
        return Err(format!("Choose 1 to {MAX_WINDOWS} windows."));
    }
    let exe = game_executable(root, flavor)
        .ok_or("WoW executable not found. Check the game folder in Settings.")?;
    for index in 0..count {
        let mut command = Command::new(&exe);
        command.current_dir(root.join(flavor));
        if windowed {
            command.arg("-windowed");
        }
        spawn(command).map_err(|e| format!("Started {index} of {count}. WoW could not start: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn separate_windowed_processes_in_flavor_directory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("World of Warcraft (Test)");
        for (flavor, name) in [("_retail_", "Wow.exe"), ("_forever_", "Wow.exe"), ("_classic_", "WowClassic.exe")] {
            let game = root.join(flavor);
            fs::create_dir_all(&game).unwrap();
            fs::write(game.join(name), b"fixture").unwrap();
            let mut launches = 0;
            launch_windows(&root, flavor, true, 3, |cmd| {
                assert_eq!(Path::new(cmd.get_program()), game.join(name));
                assert_eq!(cmd.get_current_dir(), Some(game.as_path()));
                assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["-windowed"]);
                launches += 1;
                Ok(())
            }).unwrap();
            assert_eq!(launches, 3);
            launch_windows(&root, flavor, false, 1, |cmd| {
                assert_eq!(cmd.get_args().count(), 0);
                Ok(())
            }).unwrap();
        }
    }

    #[test]
    fn rejects_bad_paths_and_stops_after_first_failure() {
        let root = tempfile::tempdir().unwrap();
        let game = root.path().join("_retail_");
        fs::create_dir_all(&game).unwrap();
        assert!(game_executable(root.path(), "_retail_").is_none());
        fs::write(game.join("Wow.exe"), b"fixture").unwrap();
        for (flavor, count) in [("_retail_", 0), ("_retail_", 9), ("../_retail_", 1), ("_forever_", 2)] {
            assert!(launch_windows(root.path(), flavor, true, count, |_| panic!()).is_err());
        }
        let mut attempts = 0;
        let error = launch_windows(root.path(), "_retail_", true, 3, |_| {
            attempts += 1;
            if attempts == 2 { return Err(std::io::ErrorKind::PermissionDenied.into()); }
            Ok(())
        }).unwrap_err();
        assert_eq!(attempts, 2);
        assert!(error.contains("1 of 3"));
    }
}
