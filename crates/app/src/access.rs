//! The permissions a person granted in setup, and the switches to change them
//! later. The settings sheet reads this; nothing else should shell out to
//! systemd for consent state.

use std::path::{Path, PathBuf};
use std::process::Command;

use your_omarchy_core::store::{load_config, save_config, Store};
use your_omarchy_core::{git, Paths};

pub const TRACKER: &str = "your-omarchy-track";
pub const TIMER: &str = "your-omarchy-weekly.timer";

#[derive(Debug, Clone)]
pub struct Access {
    pub tracking: bool,
    pub titles: bool,
    pub notice: bool,
    pub retention_days: u32,
    /// Every code root that exists, with its repository count.
    pub roots: Vec<(String, usize)>,
    pub days: usize,
    pub root: PathBuf,
}

impl Access {
    pub fn read(paths: &Paths) -> Self {
        let config = load_config(&paths.your_omarchy_config());
        let store = Store::at(paths.your_omarchy_state());
        Self {
            tracking: active(TRACKER),
            titles: config.store_titles,
            notice: config.weekly_notice,
            retention_days: config.retention_days,
            roots: git::detected_roots(paths),
            days: store.dates().len(),
            root: store.root().to_path_buf(),
        }
    }
}

/// Enabling focus tracking also makes the state readable in `systemctl --user`.
pub fn set_tracking(paths: &Paths, access: &mut Access, on: bool) -> Result<String, String> {
    set_service(TRACKER, on)?;
    access.tracking = on;
    persist(paths, access)?;
    Ok(if on {
        "Focus tracking is on. New intervals start now.".into()
    } else {
        "Focus tracking is off. The tracker will not write again until you turn it back on.".into()
    })
}

pub fn set_titles(paths: &Paths, access: &mut Access, on: bool) -> Result<String, String> {
    access.titles = on;
    persist(paths, access)?;
    Ok(if !access.tracking {
        "Saved. Titles only matter while focus tracking is on.".into()
    } else if on {
        "Window titles will be stored with each interval.".into()
    } else {
        "Window titles are off. Only the app class is stored.".into()
    })
}

pub fn set_notice(paths: &Paths, access: &mut Access, on: bool) -> Result<String, String> {
    set_service(TIMER, on)?;
    access.notice = on;
    persist(paths, access)?;
    Ok(if on {
        "Weekly reminder on: Mondays at 09:00.".into()
    } else {
        "Weekly reminder off.".into()
    })
}

/// Validates and stores an extra code root, in the same `~/…` form setup shows.
pub fn save_project_dir(paths: &Paths, raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("Type a folder first.".into());
    }

    let expanded = expand(raw, &paths.home);
    if !expanded.is_dir() {
        return Err(format!("No folder at {raw}."));
    }

    let stored = display_root(&expanded, &paths.home);
    let mut config = load_config(&paths.your_omarchy_config());
    let duplicate = config
        .project_dirs
        .iter()
        .any(|entry| expand(entry, &paths.home) == expanded);
    if !duplicate {
        config.project_dirs.push(stored.clone());
        save_config(&paths.your_omarchy_config(), &config).map_err(|error| error.to_string())?;
    }
    Ok(stored)
}

fn expand(raw: &str, home: &Path) -> PathBuf {
    let raw = raw.trim();
    if let Some(rest) = raw.strip_prefix("~/") {
        home.join(rest)
    } else if raw == "~" {
        home.to_path_buf()
    } else {
        let path = PathBuf::from(raw);
        if path.is_absolute() {
            path
        } else {
            home.join(path)
        }
    }
}

fn display_root(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

fn persist(paths: &Paths, access: &Access) -> Result<(), String> {
    // Reload first so unrelated settings (project_dirs) survive the write.
    let mut config = load_config(&paths.your_omarchy_config());
    config.store_titles = access.titles;
    config.weekly_notice = access.notice;
    config.retention_days = access.retention_days;
    save_config(&paths.your_omarchy_config(), &config).map_err(|error| error.to_string())
}

fn active(unit: &str) -> bool {
    Command::new("systemctl")
        .args(["--user", "is-active", unit])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim() == "active")
        .unwrap_or(false)
}

fn set_service(unit: &str, on: bool) -> Result<(), String> {
    let action = if on { "enable" } else { "disable" };
    let output = Command::new("systemctl")
        .args(["--user", action, "--now", unit])
        .output()
        .map_err(|error| error.to_string())?;

    if output.status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if stderr.contains("does not exist") {
        return Err(format!(
            "{unit} is not installed. Run ./install.sh, then try again."
        ));
    }
    Err(if stderr.is_empty() {
        format!("systemctl could not change {unit}")
    } else {
        stderr
    })
}
