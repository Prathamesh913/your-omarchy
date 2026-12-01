//! Window classes ("zen", "com.t3tools.t3code") to the PNG an app actually ships.
//! PNG only: GPUI can load raster images straight off disk without an asset source.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::UNIX_EPOCH;

use crate::paths::Paths;

#[derive(Debug, Clone)]
pub struct Icon {
    pub path: PathBuf,
    /// The display name from the desktop file, which beats a window class like
    /// `com.t3tools.T3Code` any day.
    pub name: String,
}

/// Everything a slide needs to render an app: its human name and, when the theme
/// ships a PNG, an icon path.
#[derive(Debug, Clone)]
pub struct App {
    pub name: String,
    pub icon: Option<PathBuf>,
}

/// Resolve a window class to a display name even when no icon exists. Window
/// classes are hostile strings: `org.omarchy.terminal`, `com-abdownloadmanager-
/// desktop-AppKt`, `com.t3tools.T3Code`. The desktop entry's `Name=` is the only
/// trustworthy source, so match it first and prettify only as a fallback.
pub fn lookup(paths: &Paths, class: &str) -> App {
    let wanted = class.trim().to_lowercase();
    let mut cache = cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let key = (paths.home.clone(), wanted.clone());
    if let Some(cached) = cache.apps.get(&key) {
        return cached.clone();
    }

    let index = cache
        .indexes
        .entry(paths.home.clone())
        .or_insert_with(|| Arc::new(index_entries(paths)))
        .clone();

    let mut app = match index.find(&wanted) {
        Some(entry) => App {
            name: entry.name.clone(),
            icon: icon_path(paths, &entry.icon),
        },
        None => App {
            name: pretty_class(&wanted),
            icon: None,
        },
    };

    // No desktop entry (or one whose icon name resolves nowhere): derive
    // candidates from the class itself. `org.omarchy.terminal` has no .desktop
    // file at all, yet the Omarchy mark is the right icon for it.
    if app.icon.is_none() {
        app.icon = icon_for_class(paths, &wanted);
    }
    app.icon = app.icon.and_then(|path| as_png(paths, path));

    cache.apps.insert(key, app.clone());
    app
}

/// Rasterise scalable icons once into `~/.cache/your-omarchy/icons`, keyed by
/// path, size and mtime. Desktop SVGs often use features GPUI's asset renderer
/// ignores; a PNG always draws.
fn as_png(paths: &Paths, path: PathBuf) -> Option<PathBuf> {
    let is_svg = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.eq_ignore_ascii_case("svg"))
        .unwrap_or(false);
    if !is_svg {
        return Some(path);
    }

    const SIZE: u32 = 128;
    let meta = std::fs::metadata(&path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    modified.hash(&mut hasher);
    let cache = paths.home.join(".cache/your-omarchy/icons");
    let cached = cache.join(format!("{:016x}.png", hasher.finish()));
    if cached.is_file() {
        return Some(cached);
    }

    let bytes = std::fs::read(&path).ok()?;
    let tree = resvg::usvg::Tree::from_data(&bytes, &resvg::usvg::Options::default()).ok()?;
    let source = tree.size();
    let scale = SIZE as f32 / source.width().max(source.height());
    let dx = (SIZE as f32 - source.width() * scale) / 2.0;
    let dy = (SIZE as f32 - source.height() * scale) / 2.0;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(SIZE, SIZE)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, dx, dy),
        &mut pixmap.as_mut(),
    );
    std::fs::create_dir_all(&cache).ok()?;
    pixmap.save_png(&cached).ok()?;
    Some(cached)
}

fn icon_for_class(paths: &Paths, class: &str) -> Option<PathBuf> {
    let lower = class.to_lowercase();
    let parts: Vec<&str> = lower
        .split(['.', '-', '_'])
        .filter(|part| !part.is_empty())
        .collect();

    let mut candidates: Vec<String> = Vec::new();
    if parts.contains(&"omarchy") {
        candidates.push("omarchy".into());
    }
    candidates.push(lower.clone());
    if let Some(last) = parts.last() {
        candidates.push((*last).to_string());
    }
    if parts.len() >= 2 {
        candidates.push(parts[parts.len() - 2..].join("-"));
    }

    for candidate in candidates {
        if let Some(path) = icon_path(paths, &candidate) {
            return Some(path);
        }
    }
    None
}

/// Backwards-compatible shape for callers that only want icon-capable apps.
pub fn resolve(paths: &Paths, class: &str) -> Option<Icon> {
    let app = lookup(paths, class);
    app.icon.map(|path| Icon {
        path,
        name: app.name,
    })
}

#[derive(Default)]
struct Cache {
    indexes: HashMap<PathBuf, Arc<Index>>,
    apps: HashMap<(PathBuf, String), App>,
}

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Cache::default()))
}

struct Entry {
    stem: String,
    wmclass: String,
    icon: String,
    name: String,
    exec: String,
}

#[derive(Default)]
struct Index {
    entries: Vec<Entry>,
    /// Stem, `StartupWMClass` and executable basename, lower-cased.
    lookup: HashMap<String, usize>,
}

impl Index {
    fn find(&self, wanted: &str) -> Option<&Entry> {
        if let Some(&position) = self.lookup.get(wanted) {
            return self.entries.get(position);
        }

        let wanted_key = normalize(wanted);
        if wanted_key.is_empty() {
            return None;
        }

        // `com-abdownloadmanager-desktop-AppKt` starts with the desktop stem.
        if let Some(entry) = self.entries.iter().find(|entry| {
            let stem = normalize(&entry.stem);
            let wm = normalize(&entry.wmclass);
            (!stem.is_empty() && (wanted_key.starts_with(&stem) || stem.starts_with(&wanted_key)))
                || (!wm.is_empty() && wanted_key == wm)
        }) {
            return Some(entry);
        }

        // Last resort: the most specific shared token (ignore vendor noise).
        let tokens: Vec<String> = wanted
            .split(|ch: char| !ch.is_alphanumeric())
            .filter(|token| {
                !GENERIC_TOKENS.contains(&token.to_lowercase().as_str()) && token.len() >= 3
            })
            .map(|token| token.to_lowercase())
            .collect();
        let longest = tokens.iter().max_by_key(|token| token.len())?;
        self.entries.iter().find(|entry| {
            normalize(&entry.stem).contains(longest)
                || normalize(&entry.wmclass).contains(longest)
                || normalize(&entry.name).contains(longest)
        })
    }
}

const GENERIC_TOKENS: [&str; 12] = [
    "com",
    "org",
    "io",
    "net",
    "dev",
    "app",
    "desktop",
    "desktopapp",
    "appkt",
    "bin",
    "linux",
    "github",
];

fn normalize(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// Last-resort label when no desktop entry matches. Trims vendor prefixes and
/// suffixes, then splits camelCase, kebab-case and dotted names into words.
pub fn pretty_class(class: &str) -> String {
    let mut value = class.trim().to_string();
    for prefix in ["com.", "org.", "io.", "net.", "dev.", "app."] {
        if let Some(stripped) = value.strip_prefix(prefix) {
            value = stripped.to_string();
            break;
        }
    }
    for suffix in [
        ".desktop", "-desktop", "AppKt", "appkt", ".AppKt", "-bin", "-app", "-gtk", ".gtk",
    ] {
        if let Some(stripped) = value.strip_suffix(suffix) {
            value = stripped.to_string();
        }
    }

    let mut words = Vec::new();
    for chunk in value.split(|ch: char| !ch.is_alphanumeric()) {
        if chunk.is_empty() {
            continue;
        }
        let mut current = String::new();
        let mut previous_lower = false;
        for ch in chunk.chars() {
            let lower = ch.is_ascii_lowercase();
            if ch.is_ascii_uppercase() && previous_lower && !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            current.push(ch);
            previous_lower = lower || ch.is_ascii_digit();
        }
        if !current.is_empty() {
            words.push(current);
        }
    }

    if words.is_empty() {
        return "Unknown app".into();
    }

    words
        .into_iter()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn index_entries(paths: &Paths) -> Index {
    let mut index = Index::default();
    for entry in desktop_entries(paths) {
        let position = index.entries.len();
        let exec_key = exec_basename(&entry.exec);
        for key in [
            entry.wmclass.to_lowercase(),
            entry.stem.to_lowercase(),
            exec_key,
        ] {
            if !key.is_empty() {
                // Local files are scanned first, so they keep the slot, just
                // like the old first-match `find` did.
                index.lookup.entry(key).or_insert(position);
            }
        }
        index.entries.push(entry);
    }
    index
}

fn desktop_entries(paths: &Paths) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut dirs = vec![
        paths.home.join(".local/share/applications"),
        paths
            .home
            .join(".local/share/flatpak/exports/share/applications"),
    ];
    if paths.system_dirs() {
        dirs.extend([
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/usr/local/share/applications"),
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
            PathBuf::from("/var/lib/snapd/desktop/applications"),
        ]);
    }
    for dir in dirs {
        let Ok(read) = std::fs::read_dir(dir) else {
            continue;
        };
        for file in read.flatten() {
            let path = file.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            let mut icon = String::new();
            let mut wmclass = String::new();
            let mut name = String::new();
            let mut exec = String::new();
            for line in raw.lines() {
                if let Some(value) = line.strip_prefix("Icon=") {
                    icon = value.trim().to_string();
                }
                if let Some(value) = line.strip_prefix("StartupWMClass=") {
                    wmclass = value.trim().to_string();
                }
                if name.is_empty() {
                    if let Some(value) = line.strip_prefix("Name=") {
                        name = value.trim().to_string();
                    }
                }
                if exec.is_empty() {
                    if let Some(value) = line.strip_prefix("Exec=") {
                        exec = value.trim().to_string();
                    }
                }
            }
            if icon.is_empty() {
                continue;
            }
            entries.push(Entry {
                stem: path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
                wmclass,
                icon,
                name: if name.is_empty() {
                    stem_fallback(&path)
                } else {
                    name
                },
                exec,
            });
        }
    }
    entries
}

/// `/usr/bin/abdownloadmanager %U` -> `abdownloadmanager`
fn exec_basename(exec: &str) -> String {
    exec.split_whitespace()
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_lowercase()
}

fn stem_fallback(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn icon_path(paths: &Paths, icon: &str) -> Option<PathBuf> {
    if icon.starts_with('/') {
        let path = PathBuf::from(icon);
        if path.is_file() {
            return Some(path);
        }
    }

    let file = icon.rsplit('/').next().unwrap_or(icon);
    let mut roots = vec![
        paths.home.join(".local/share/icons"),
        paths.home.join(".icons"),
    ];
    if paths.system_dirs() {
        roots.extend([
            PathBuf::from("/usr/share/icons"),
            PathBuf::from("/var/lib/flatpak/exports/share/icons"),
            paths.home.join(".local/share/flatpak/exports/share/icons"),
            PathBuf::from("/var/lib/snapd/desktop/icons"),
        ]);
    }

    // Vector first: Flea and RPCS3 only ship `scalable` icons, and a 32px PNG
    // would be a downgrade for apps that ship both.
    for root in &roots {
        for theme in theme_dirs(root) {
            if let Some(vector) = find_icon_file(&theme.join("scalable/apps"), file) {
                return Some(vector);
            }
        }
    }

    let mut best: Option<(u32, PathBuf)> = None;
    for root in roots.drain(..) {
        for theme in theme_dirs(&root) {
            let Ok(sizes) = std::fs::read_dir(&theme) else {
                continue;
            };
            for size in sizes.flatten() {
                let name = size.file_name().to_string_lossy().to_string();
                let Some(score) = size_score(&name) else {
                    continue;
                };
                if let Some(candidate) = find_icon_file(&size.path().join("apps"), file) {
                    if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                        best = Some((score, candidate));
                    }
                }
            }
        }
    }
    if let Some((_, path)) = best {
        return Some(path);
    }

    // Last resort: the user's icon drop, then system pixmaps.
    let mut fallback = vec![paths.home.join(".icons")];
    if paths.system_dirs() {
        fallback.push(PathBuf::from("/usr/share/pixmaps"));
    }
    for dir in fallback {
        if let Some(candidate) = find_icon_file(&dir, file) {
            return Some(candidate);
        }
    }
    None
}

fn find_icon_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for extension in ["png", "svg"] {
        let candidate = dir.join(format!("{name}.{extension}"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    // Icon themes are inconsistent about case.
    let wanted = name.to_lowercase();
    let entries = std::fs::read_dir(dir).ok()?;
    let mut loose: Option<PathBuf> = None;
    for entry in entries.flatten() {
        let file = entry.file_name().to_string_lossy().to_lowercase();
        if file == format!("{wanted}.png") || file == format!("{wanted}.svg") {
            return Some(entry.path());
        }
        if loose.is_none() && file.starts_with(&format!("{wanted}.")) {
            loose = Some(entry.path());
        }
    }
    loose
}

fn theme_dirs(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut themes: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    // hicolor is the canonical fallback theme; look at it first.
    themes.sort_by_key(|path| {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if name == "hicolor" {
            0
        } else {
            1
        }
    });
    themes
}

fn size_score(dir: &str) -> Option<u32> {
    let (width, _) = dir.split_once('x')?;
    width.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(tag: &str) -> Paths {
        let home = std::env::temp_dir().join(format!("wrapped-icons-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = Paths::at(&home);

        let apps = paths.home.join(".local/share/applications");
        std::fs::create_dir_all(&apps).unwrap();
        for (file, body) in [
            (
                "zen.desktop",
                "[Desktop Entry]\nName=Zen\nIcon=zen-browser\nStartupWMClass=zen\n",
            ),
            (
                "t3code.desktop",
                "[Desktop Entry]\nName=T3 Code (Nightly)\nIcon=com.t3tools.T3Code\nStartupWMClass=com.t3tools.T3Code\nExec=/usr/bin/t3code %U\n",
            ),
            (
                "com-abdownloadmanager-desktop.desktop",
                "[Desktop Entry]\nName=AB Download Manager\nIcon=abdownloadmanager\nExec=/usr/bin/abdownloadmanager %U\n",
            ),
            (
                "org.omarchy.terminal.desktop",
                "[Desktop Entry]\nName=Terminal\nIcon=terminal\nExec=alacritty\n",
            ),
            (
                "com.thisisgm.flea.desktop",
                "[Desktop Entry]\nName=Flea\nIcon=com.thisisgm.flea\nStartupWMClass=com.thisisgm.flea\n",
            ),
            (
                "rpcs3.desktop",
                "[Desktop Entry]\nName=RPCS3\nIcon=rpcs3\nStartupWMClass=rpcs3\n",
            ),
            (
                "weird.desktop",
                "[Desktop Entry]\nName=Weird\nIcon=WeirdCase\nStartupWMClass=weird\n",
            ),
        ] {
            std::fs::write(apps.join(file), body).unwrap();
        }

        let icons = paths.home.join(".local/share/icons/hicolor/128x128/apps");
        std::fs::create_dir_all(&icons).unwrap();
        std::fs::write(icons.join("zen-browser.png"), b"not really a png").unwrap();

        // Scalable-only apps: Flea ships an SVG in hicolor, RPCS3 one in pixmaps.
        let scalable = paths.home.join(".local/share/icons/hicolor/scalable/apps");
        std::fs::create_dir_all(&scalable).unwrap();
        let square = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\"><rect width=\"16\" height=\"16\" fill=\"#f00\"/></svg>";
        std::fs::write(scalable.join("com.thisisgm.flea.svg"), square).unwrap();
        std::fs::create_dir_all(paths.home.join(".icons")).unwrap();
        std::fs::write(paths.home.join(".icons/rpcs3.svg"), square).unwrap();
        std::fs::write(paths.home.join(".icons/weirdcase.svg"), square).unwrap();

        // The Omarchy terminal has a class and an icon but no desktop entry.
        let omarchy = paths.home.join(".local/share/icons/hicolor/256x256/apps");
        std::fs::create_dir_all(&omarchy).unwrap();
        std::fs::write(omarchy.join("omarchy.png"), b"not really a png").unwrap();

        paths
    }

    #[test]
    fn finds_an_icon_named_in_a_desktop_file() {
        let paths = fixture("find");
        let found = resolve(&paths, "zen").unwrap();
        assert!(found.path.ends_with("128x128/apps/zen-browser.png"));
        assert_eq!(found.name, "Zen");
        assert!(resolve(&paths, "zzzz-no-such-class").is_none());
        let _ = std::fs::remove_dir_all(&paths.home);
    }

    #[test]
    fn resolves_hostile_window_classes_to_names() {
        let paths = fixture("names");
        assert_eq!(
            lookup(&paths, "com.t3tools.T3Code").name,
            "T3 Code (Nightly)"
        );
        assert_eq!(lookup(&paths, "t3code").name, "T3 Code (Nightly)");
        assert_eq!(
            lookup(&paths, "com-abdownloadmanager-desktop-AppKt").name,
            "AB Download Manager"
        );
        assert_eq!(lookup(&paths, "org.omarchy.terminal").name, "Terminal");
        assert_eq!(lookup(&paths, "com.acme.spaceship").name, "Acme Spaceship");
        assert!(lookup(&paths, "com.acme.spaceship").icon.is_none());
        let _ = std::fs::remove_dir_all(&paths.home);
    }

    #[test]
    fn rasterises_scalable_only_icons() {
        let paths = fixture("scalable");
        let flea = lookup(&paths, "com.thisisgm.flea");
        let flea_icon = flea.icon.as_ref().unwrap();
        assert!(flea_icon.to_string_lossy().ends_with(".png"));
        assert!(flea_icon.is_file());
        assert_eq!(flea.name, "Flea");

        let rpcs3 = lookup(&paths, "rpcs3");
        assert!(rpcs3
            .icon
            .as_ref()
            .unwrap()
            .to_string_lossy()
            .ends_with(".png"));
        assert_eq!(rpcs3.name, "RPCS3");

        let again = lookup(&paths, "rpcs3");
        assert_eq!(again.icon, rpcs3.icon);
        let _ = std::fs::remove_dir_all(&paths.home);
    }

    #[test]
    fn falls_back_to_a_class_icon_without_a_desktop_entry() {
        let home =
            std::env::temp_dir().join(format!("wrapped-icons-classless-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = Paths::at(&home);
        let icons = paths.home.join(".local/share/icons/hicolor/256x256/apps");
        std::fs::create_dir_all(&icons).unwrap();
        std::fs::write(icons.join("omarchy.png"), b"not really a png").unwrap();

        let terminal = lookup(&paths, "org.omarchy.terminal");
        assert_eq!(terminal.name, "Omarchy Terminal");
        assert!(terminal
            .icon
            .as_ref()
            .unwrap()
            .to_string_lossy()
            .ends_with("omarchy.png"));
        let _ = std::fs::remove_dir_all(&paths.home);
    }

    #[test]
    fn icon_names_are_matched_case_insensitively() {
        let paths = fixture("case");
        let weird = lookup(&paths, "weird");
        assert!(weird
            .icon
            .as_ref()
            .unwrap()
            .to_string_lossy()
            .ends_with(".png"));
        assert_eq!(weird.name, "Weird");
        let _ = std::fs::remove_dir_all(&paths.home);
    }

    #[test]
    fn remembers_answers_instead_of_rereading_desktop_files() {
        let paths = fixture("cached");
        let first = resolve(&paths, "zen").unwrap();

        // If the second call went back to disk, this would now miss.
        std::fs::remove_file(paths.home.join(".local/share/applications/zen.desktop")).unwrap();
        let second = resolve(&paths, "zen").unwrap();

        assert_eq!(first.path, second.path);
        assert_eq!(first.name, second.name);
        let _ = std::fs::remove_dir_all(&paths.home);
    }
}
