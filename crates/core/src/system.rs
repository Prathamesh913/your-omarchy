use std::path::Path;

use crate::paths::Paths;

#[derive(Debug, Default, Clone)]
pub struct System {
    pub hostname: String,
    pub user: String,
    pub theme: String,
    pub wallpapers: Vec<String>,
    pub binds: usize,
    /// Modifier -> how many binds use it (SUPER, SHIFT, ALT, CTRL).
    pub bind_modifiers: Vec<(String, usize)>,
    /// Dispatcher -> how many binds do that (exec, workspace, resizeactive…).
    pub bind_actions: Vec<(String, usize)>,
    pub config_edits: usize,
    pub desktop_apps: usize,
    /// Directories in pacman's local database, i.e. packages installed right now.
    pub packages: Option<usize>,
    /// Boot entries still in the journal; a lower bound, journald rotates.
    pub boots: Option<usize>,
    pub user_scripts: usize,
    pub nvim_plugins: usize,
    pub user_units: usize,
    pub fonts: usize,
}

pub fn collect(paths: &Paths) -> System {
    let hypr = paths.hypr_dir();
    let (bind_modifiers, bind_actions) = bind_breakdown(&hypr);

    System {
        hostname: std::fs::read_to_string("/etc/hostname")
            .map(|s| s.trim().to_string())
            .unwrap_or_default(),
        user: std::env::var("USER").unwrap_or_default(),
        theme: std::fs::read_to_string(paths.theme_name())
            .map(|s| s.trim().to_string())
            .unwrap_or_default(),
        wallpapers: dir_names(&paths.themes_dir()),
        binds: count_binds(&hypr),
        bind_modifiers,
        bind_actions,
        config_edits: count_backups(&paths.omarchy_config()) + count_backups(&hypr),
        desktop_apps: count_desktop_apps(paths),
        packages: count_packages(),
        boots: boot_count(),
        user_scripts: count_scripts(&paths.home.join(".local/bin")),
        nvim_plugins: count_nvim_plugins(&paths.home.join(".config/nvim/lazy-lock.json")),
        user_units: count_user_units(),
        fonts: count_fonts(),
    }
}

/// `bindd = SUPER SHIFT, RETURN, Terminal, exec, …` and `bind = SUPER, Q, killactive,`
fn bind_breakdown(hypr: &Path) -> (Vec<(String, usize)>, Vec<(String, usize)>) {
    let raw = std::fs::read_to_string(hypr.join("bindings.conf")).unwrap_or_default();
    let mut modifiers: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut actions: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();

    for line in raw.lines() {
        let line = line.trim_start();
        let Some((prefix, rest)) = line.split_once('=') else {
            continue;
        };
        // bind, bindd, bindel, bindeld, bindrd… the trailing `d` means a description
        // field sits before the dispatcher.
        let prefix = prefix.trim();
        if !prefix.starts_with("bind") || prefix == "bindings" {
            continue;
        }
        let described = prefix != "bind" && prefix.ends_with('d');
        let fields: Vec<&str> = rest.split(',').map(str::trim).collect();
        if fields.len() < 3 {
            continue;
        }
        for modifier in fields[0].split_whitespace() {
            if !modifier.is_empty() {
                *modifiers.entry(modifier).or_default() += 1;
            }
        }
        if let Some(action) = fields.get(if described { 3 } else { 2 }) {
            let action = action.split_whitespace().next().unwrap_or("");
            if !action.is_empty() {
                *actions.entry(action).or_default() += 1;
            }
        }
    }

    let sorted = |map: std::collections::HashMap<&str, usize>| {
        let mut pairs: Vec<(String, usize)> = map
            .into_iter()
            .map(|(key, count)| (key.to_string(), count))
            .collect();
        pairs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        pairs
    };
    (sorted(modifiers), sorted(actions))
}

fn count_scripts(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().is_file())
                .count()
        })
        .unwrap_or(0)
}

fn count_nvim_plugins(lock: &Path) -> usize {
    let Ok(raw) = std::fs::read_to_string(lock) else {
        return 0;
    };
    serde_json::from_str::<std::collections::BTreeMap<String, serde_json::Value>>(&raw)
        .map(|map| map.len())
        .unwrap_or(0)
}

fn count_user_units() -> usize {
    std::process::Command::new("systemctl")
        .args([
            "--user",
            "list-unit-files",
            "--state=enabled",
            "--no-legend",
        ])
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count()
        })
        .unwrap_or(0)
}

fn count_fonts() -> usize {
    std::process::Command::new("fc-list")
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count()
        })
        .unwrap_or(0)
}

fn dir_names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    names
}

/// Omarchy still generates `bindings.conf`; personal overrides live beside it in Lua.
fn count_binds(hypr: &Path) -> usize {
    let conf = std::fs::read_to_string(hypr.join("bindings.conf")).unwrap_or_default();
    let binds = conf
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            line.starts_with("bind") && !line.starts_with("bindings")
        })
        .count();
    if binds > 0 {
        return binds;
    }

    let lua = std::fs::read_to_string(hypr.join("bindings.lua")).unwrap_or_default();
    lua.lines()
        .filter(|line| {
            let line = line.trim_start();
            !line.starts_with("--") && (line.starts_with("bind(") || line.contains(".bind("))
        })
        .count()
}

fn count_backups(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(".bak"))
        .count()
}

fn count_packages() -> Option<usize> {
    let entries = std::fs::read_dir("/var/lib/pacman/local").ok()?;
    Some(
        entries
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .count(),
    )
}

fn count_desktop_apps(paths: &Paths) -> usize {
    let mut total = 0;
    for dir in [
        paths.home.join(".local/share/applications"),
        Path::new("/usr/share/applications").to_path_buf(),
    ] {
        if let Ok(entries) = std::fs::read_dir(dir) {
            total += entries
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().ends_with(".desktop"))
                .count();
        }
    }
    total
}

fn boot_count() -> Option<usize> {
    let output = std::process::Command::new("journalctl")
        .args(["--list-boots", "--no-pager"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    Some(text.lines().filter(|line| !line.trim().is_empty()).count())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_bindings_without_comments() {
        let dir = std::env::temp_dir().join(format!("wrapped-binds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("bindings.conf"),
            "# comment\nbind = SUPER, RETURN, exec, kitty\nbind = SUPER, Q, killactive\n",
        )
        .unwrap();
        assert_eq!(count_binds(&dir), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
