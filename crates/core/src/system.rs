use std::collections::HashSet;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, FixedOffset};

use crate::paths::Paths;

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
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

pub fn collect(paths: &Paths, installed_at: Option<DateTime<FixedOffset>>) -> System {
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
        user_units: count_user_units(&paths.home.join(".config/systemd/user")),
        fonts: count_user_fonts(paths, installed_at),
    }
}

/// A single keybinding, reduced to the two facts the recap counts. Modifiers are
/// sorted so `SUPER SHIFT` and `SHIFT SUPER` dedupe to the same definition.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Bind {
    modifiers: Vec<String>,
    action: String,
}

type BindingBreakdown = (Vec<(String, usize)>, Vec<(String, usize)>);

/// `bindd = SUPER SHIFT, RETURN, Terminal, exec, …` and `bind = SUPER, Q, killactive,`
fn bind_breakdown(hypr: &Path) -> BindingBreakdown {
    let binds = unique_binds(hypr);
    let mut modifiers: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut actions: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

    for bind in &binds {
        for modifier in &bind.modifiers {
            *modifiers.entry(modifier.clone()).or_default() += 1;
        }
        *actions.entry(bind.action.clone()).or_default() += 1;
    }

    let sorted = |map: std::collections::HashMap<String, usize>| {
        let mut pairs: Vec<(String, usize)> = map.into_iter().collect();
        pairs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        pairs
    };
    (sorted(modifiers), sorted(actions))
}

/// Every file that can hold bindings, in the order they should be trusted.
///
/// Omarchy keeps defaults in `bindings.conf`; stock Hyprland and modular
/// dotfiles put them in `hyprland.conf` and whatever it `source`s. Missing
/// `bindings.conf` falls back to a shallow scan of the whole hypr directory.
fn bind_files(hypr: &Path) -> Vec<PathBuf> {
    let mut visited: HashSet<PathBuf> = HashSet::new();
    let mut files: Vec<PathBuf> = Vec::new();

    let bindings = hypr.join("bindings.conf");
    let has_bindings = bindings.is_file();
    if has_bindings {
        push_conf(&bindings, &mut visited, &mut files);
    }

    let main = hypr.join("hyprland.conf");
    if main.is_file() {
        collect_with_sources(&main, hypr, &mut visited, &mut files);
    }

    if !has_bindings {
        let mut found = Vec::new();
        collect_conf_dir(hypr, 0, &mut found);
        for path in found {
            push_conf(&path, &mut visited, &mut files);
        }
    }

    files
}

/// Record a config file unless we have already read it. Returns false for
/// duplicates, which is what stops `source` cycles.
fn push_conf(path: &Path, visited: &mut HashSet<PathBuf>, files: &mut Vec<PathBuf>) -> bool {
    let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if !visited.insert(key) {
        return false;
    }
    files.push(path.to_path_buf());
    true
}

/// Read `hyprland.conf` and every `source = …` it pulls in, depth-first.
fn collect_with_sources(
    path: &Path,
    hypr: &Path,
    visited: &mut HashSet<PathBuf>,
    files: &mut Vec<PathBuf>,
) {
    if !push_conf(path, visited, files) {
        return;
    }
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    for line in raw.lines() {
        let line = strip_comment(line).trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "source" {
            continue;
        }
        let Some(target) = resolve_source(value.trim(), hypr) else {
            continue;
        };
        if target.is_file() {
            collect_with_sources(&target, hypr, visited, files);
        }
    }
}

/// `source` paths are absolute, relative to the hypr directory, or `~/…`.
fn resolve_source(value: &str, hypr: &Path) -> Option<PathBuf> {
    let value = value.trim().trim_matches('"').trim_matches('\'');
    if value.is_empty() || value.contains('$') {
        return None;
    }
    if let Some(rest) = value.strip_prefix("~/") {
        return Some(home_for(hypr).join(rest));
    }
    let path = PathBuf::from(value);
    Some(if path.is_absolute() {
        path
    } else {
        hypr.join(path)
    })
}

/// Recover `$HOME` from `<home>/.config/hypr` without threading `Paths` through
/// every helper.
fn home_for(hypr: &Path) -> PathBuf {
    let from_layout = hypr
        .parent()
        .filter(|config| {
            config
                .file_name()
                .map(|name| name == "config")
                .unwrap_or(false)
        })
        .and_then(Path::parent)
        .map(Path::to_path_buf);
    from_layout.unwrap_or_else(|| {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"))
    })
}

/// Two levels is enough for `hypr/*.conf`, `hypr/conf/*.conf` and
/// `hypr/conf/keybinds/*.conf` without walking an entire theme tree.
fn collect_conf_dir(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth < 2 {
                collect_conf_dir(&path, depth + 1, out);
            }
        } else if path.extension().map(|ext| ext == "conf").unwrap_or(false) {
            out.push(path);
        }
    }
}

/// Hyprland treats `#` as a comment everywhere on a binding line.
fn strip_comment(line: &str) -> &str {
    line.split('#').next().unwrap_or(line)
}

fn parse_binds(raw: &str, out: &mut Vec<Bind>) {
    for line in raw.lines() {
        let line = strip_comment(line).trim();
        let Some((prefix, rest)) = line.split_once('=') else {
            continue;
        };
        // bind, bindd, bindel, bindeld, bindrd… the trailing `d` means a
        // description field sits before the dispatcher.
        let prefix = prefix.trim();
        if !prefix.starts_with("bind") || prefix == "bindings" {
            continue;
        }
        let described = prefix != "bind" && prefix.ends_with('d');
        let fields: Vec<&str> = rest.split(',').map(str::trim).collect();
        if fields.len() < 3 {
            continue;
        }

        let mut modifiers: Vec<String> = fields[0]
            .split_whitespace()
            .filter(|modifier| !modifier.is_empty())
            .map(|modifier| modifier.to_string())
            .collect();
        modifiers.sort();

        let Some(action) = fields.get(if described { 3 } else { 2 }) else {
            continue;
        };
        let action = action.split_whitespace().next().unwrap_or("");
        if action.is_empty() {
            continue;
        }
        out.push(Bind {
            modifiers,
            action: action.to_string(),
        });
    }
}

/// Parse every discovered file, then drop definitions that appear more than
/// once (a personal override repeated in a sourced fragment, for example).
fn unique_binds(hypr: &Path) -> Vec<Bind> {
    let mut seen: HashSet<Bind> = HashSet::new();
    let mut binds = Vec::new();
    for file in bind_files(hypr) {
        let Ok(raw) = std::fs::read_to_string(&file) else {
            continue;
        };
        let mut parsed = Vec::new();
        parse_binds(&raw, &mut parsed);
        for bind in parsed {
            if seen.insert(bind.clone()) {
                binds.push(bind);
            }
        }
    }
    binds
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
    // Omarchy ships a LazyVim lock file. Count only what the user added on top
    // of that baseline; the full lock is mostly the base image.
    let baseline = std::fs::read_to_string("/usr/share/omarchy-nvim/config/lazy-lock.json")
        .unwrap_or_default();
    added_plugins(&raw, &baseline)
}

fn added_plugins(user: &str, baseline: &str) -> usize {
    let user: std::collections::BTreeMap<String, serde_json::Value> =
        serde_json::from_str(user).unwrap_or_default();
    if baseline.is_empty() {
        return user.len();
    }
    let baseline: std::collections::BTreeMap<String, serde_json::Value> =
        serde_json::from_str(baseline).unwrap_or_default();
    user.keys()
        .filter(|key| !baseline.contains_key(*key))
        .count()
}

/// Units the user put in their own systemd directory. Package-provided units
/// in `/usr/lib/systemd/user` are part of the image, not a personal choice.
fn count_user_units(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let path = entry.path();
            let is_unit = path
                .extension()
                .and_then(|extension| extension.to_str())
                .map(|extension| {
                    matches!(
                        extension.to_lowercase().as_str(),
                        "service" | "timer" | "socket" | "path"
                    )
                })
                .unwrap_or(false);
            is_unit
                && !name.starts_with("your-omarchy-")
                && !name.contains(".bak")
                && (path.is_file() || path.is_symlink())
        })
        .count()
}

/// Fonts the user added: files dropped in their own font directories, plus
/// font packages installed after the base image. `fc-list` counts every style
/// Noto ships; that number says nothing about the user.
fn count_user_fonts(paths: &Paths, installed_at: Option<DateTime<FixedOffset>>) -> usize {
    let mut count = count_font_files(&paths.home.join(".local/share/fonts"))
        + count_font_files(&paths.home.join(".fonts"));
    if let Some(installed_at) = installed_at {
        count += count_font_packages_after(paths, installed_at + Duration::days(1));
    }
    count
}

fn count_font_files(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            entry.path().is_file()
                && entry
                    .path()
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .map(|extension| {
                        matches!(
                            extension.to_lowercase().as_str(),
                            "ttf" | "otf" | "ttc" | "woff" | "woff2"
                        )
                    })
                    .unwrap_or(false)
        })
        .count()
}

fn count_font_packages_after(paths: &Paths, cutoff: DateTime<FixedOffset>) -> usize {
    let mut packages: HashSet<String> = HashSet::new();
    for path in paths.pacman_logs() {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        for line in raw.lines() {
            let Some(rest) = line.split_once("] [ALPM] installed ") else {
                continue;
            };
            let Some(stamp) = rest.0.strip_prefix('[') else {
                continue;
            };
            let Ok(at) = DateTime::parse_from_str(stamp, "%Y-%m-%dT%H:%M:%S%z") else {
                continue;
            };
            if at <= cutoff {
                continue;
            }
            let package = rest
                .1
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_lowercase();
            if is_font_package(&package) {
                packages.insert(package);
            }
        }
    }
    packages.len()
}

fn is_font_package(package: &str) -> bool {
    if matches!(
        package,
        "fontconfig" | "fontconfig1" | "font-util" | "xorg-fonts-encodings"
    ) {
        return false;
    }
    package.contains("font")
        || package.starts_with("ttf-")
        || package.starts_with("otf-")
        || package.contains("nerd")
        || package.contains("noto")
        || package.contains("emoji")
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

/// Omarchy still generates `bindings.conf`; personal overrides live beside it in
/// Lua, and stock Hyprland keeps everything in `hyprland.conf`.
fn count_binds(hypr: &Path) -> usize {
    let binds = unique_binds(hypr).len();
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

    fn fixture(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wrapped-binds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn counts_bindings_without_comments() {
        let dir = fixture("comments");
        std::fs::write(
            dir.join("bindings.conf"),
            "# comment\nbind = SUPER, RETURN, exec, kitty\nbind = SUPER, Q, killactive # close\n",
        )
        .unwrap();
        assert_eq!(count_binds(&dir), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn follows_source_directives_and_dedupes() {
        let dir = fixture("sources");
        let nested = dir.join("conf");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(
            dir.join("hyprland.conf"),
            "source = conf/binds.conf\nsource = hyprland.conf\nbind = SUPER, Q, killactive\n",
        )
        .unwrap();
        std::fs::write(
            nested.join("binds.conf"),
            "bind = SUPER, Q, killactive\nbindd = SUPER SHIFT, RETURN, Terminal, exec, kitty\n",
        )
        .unwrap();
        // The same definition again in bindings.conf must not be counted twice.
        std::fs::write(dir.join("bindings.conf"), "bind = SUPER, Q, killactive\n").unwrap();

        assert_eq!(count_binds(&dir), 2);
        let (modifiers, actions) = bind_breakdown(&dir);
        assert_eq!(
            modifiers
                .iter()
                .find(|(name, _)| name.as_str() == "SUPER")
                .unwrap()
                .1,
            2
        );
        assert_eq!(
            modifiers
                .iter()
                .find(|(name, _)| name.as_str() == "SHIFT")
                .unwrap()
                .1,
            1
        );
        assert_eq!(
            actions
                .iter()
                .find(|(name, _)| name.as_str() == "exec")
                .unwrap()
                .1,
            1
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scans_conf_tree_when_bindings_conf_is_missing() {
        let dir = fixture("scan");
        let nested = dir.join("conf/keybinds");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(dir.join("hyprland.conf"), "bind = SUPER, Q, killactive\n").unwrap();
        std::fs::write(
            nested.join("extra.conf"),
            "bind = ALT, F, fullscreen\nbind = ALT, F, fullscreen\n",
        )
        .unwrap();

        assert_eq!(count_binds(&dir), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_all_bind_prefixes() {
        let raw = "\
bind = SUPER, Q, killactive
binde = SUPER, R, exec, rofi
bindm = SUPER, mouse:272, movewindow
bindl = , XF86AudioPlay, exec, playerctl play-pause
bindrd = SUPER, N, Note, exec, foot nvim
# bind = SUPER, Z, exec, commented
bindings = SUPER, Y, exec, not-a-bind
";
        let mut binds = Vec::new();
        parse_binds(raw, &mut binds);
        let actions: Vec<&str> = binds.iter().map(|bind| bind.action.as_str()).collect();
        assert_eq!(
            actions,
            vec!["killactive", "exec", "movewindow", "exec", "exec"]
        );
    }

    #[test]
    fn counts_only_user_units() {
        let dir = fixture("units");
        std::fs::write(dir.join("mine.service"), "").unwrap();
        std::fs::write(dir.join("your-omarchy-track.service"), "").unwrap();
        std::fs::write(dir.join("old.service.bak.20260101"), "").unwrap();
        std::fs::create_dir_all(dir.join("default.target.wants")).unwrap();
        assert_eq!(count_user_units(&dir), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn counts_only_plugins_added_on_top_of_the_base_image() {
        let user = r#"{"a":{},"b":{},"c":{}}"#;
        let baseline = r#"{"a":{},"b":{}}"#;
        assert_eq!(added_plugins(user, baseline), 1);
        assert_eq!(added_plugins(user, ""), 3);
    }

    #[test]
    fn recognises_font_packages() {
        assert!(is_font_package("ttf-nunito"));
        assert!(is_font_package("noto-fonts-extra"));
        assert!(is_font_package("ttf-jetbrains-mono-nerd"));
        assert!(!is_font_package("fontconfig"));
        assert!(!is_font_package("firefox"));
    }

    #[test]
    fn counts_font_packages_after_the_base_install() {
        let home = fixture("fonts");
        let log = home.join("var/log");
        std::fs::create_dir_all(&log).unwrap();
        std::fs::write(
            log.join("pacman.log"),
            "[2026-07-30T23:33:00+0530] [ALPM] installed ttf-base (1)\n\
             [2026-08-03T12:37:58+0530] [ALPM] installed ttf-nunito (3.601-3)\n\
             [2026-08-04T12:37:58+0530] [ALPM] installed firefox (1)\n",
        )
        .unwrap();
        let paths = Paths::at(&home);
        let cutoff =
            DateTime::parse_from_str("2026-07-31T23:33:00+0530", "%Y-%m-%dT%H:%M:%S%z").unwrap();
        assert_eq!(count_font_packages_after(&paths, cutoff), 1);
        let _ = std::fs::remove_dir_all(&home);
    }
}
