//! Window classes ("zen", "com.t3tools.t3code") to the PNG an app actually ships.
//! PNG only: GPUI can load raster images straight off disk without an asset source.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::paths::Paths;

#[derive(Debug, Clone)]
pub struct Icon {
    pub path: PathBuf,
    /// The display name from the desktop file, which beats a window class like
    /// `com.t3tools.T3Code` any day.
    pub name: String,
}

/// Resolving a deck's worth of apps used to reread every `.desktop` file once
/// per class. Keep one index per HOME for the life of the process, plus the
/// answers already found, so the second slide costs nothing.
pub fn resolve(paths: &Paths, class: &str) -> Option<Icon> {
    let wanted = class.to_lowercase();
    let mut cache = cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let key = (paths.home.clone(), wanted.clone());
    if let Some(cached) = cache.resolved.get(&key) {
        return cached.clone();
    }

    let index = cache
        .indexes
        .entry(paths.home.clone())
        .or_insert_with(|| Arc::new(index_entries(paths)))
        .clone();

    let icon = index.find(&wanted).and_then(|entry| {
        icon_path(paths, &entry.icon).map(|path| Icon {
            path,
            name: entry.name.clone(),
        })
    });
    cache.resolved.insert(key, icon.clone());
    icon
}

#[derive(Default)]
struct Cache {
    indexes: HashMap<PathBuf, Arc<Index>>,
    resolved: HashMap<(PathBuf, String), Option<Icon>>,
}

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Cache::default()))
}

#[derive(Default)]
struct Index {
    entries: Vec<Entry>,
    /// Both the file stem and `StartupWMClass`, lower-cased, point at the entry.
    lookup: HashMap<String, usize>,
}

impl Index {
    fn find(&self, wanted: &str) -> Option<&Entry> {
        self.lookup
            .get(wanted)
            .map(|&position| &self.entries[position])
    }
}

struct Entry {
    stem: String,
    wmclass: String,
    icon: String,
    name: String,
}

fn index_entries(paths: &Paths) -> Index {
    let mut index = Index::default();
    for entry in desktop_entries(paths) {
        let position = index.entries.len();
        for key in [entry.wmclass.to_lowercase(), entry.stem.to_lowercase()] {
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
    for dir in [
        paths.home.join(".local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ] {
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
            });
        }
    }
    entries
}

fn stem_fallback(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn icon_path(paths: &Paths, icon: &str) -> Option<PathBuf> {
    if icon.starts_with('/') {
        let path = PathBuf::from(icon);
        return path.exists().then_some(path);
    }

    const SIZES: [&str; 4] = ["256x256", "128x128", "64x64", "48x48"];
    const THEMES: [&str; 3] = ["hicolor", "Yaru", "Papirus"];
    let mut roots = vec![
        paths.home.join(".local/share/icons"),
        PathBuf::from("/usr/share/icons"),
    ];

    for root in roots.drain(..) {
        for theme in THEMES {
            for size in SIZES {
                let candidate = Path::new(&root)
                    .join(theme)
                    .join(size)
                    .join("apps")
                    .join(format!("{icon}.png"));
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }

    let pixmap = PathBuf::from("/usr/share/pixmaps").join(format!("{icon}.png"));
    pixmap.exists().then_some(pixmap)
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
        std::fs::write(
            apps.join("zen.desktop"),
            "[Desktop Entry]\nName=Zen\nIcon=zen-browser\nStartupWMClass=zen\n",
        )
        .unwrap();

        let icons = paths.home.join(".local/share/icons/hicolor/128x128/apps");
        std::fs::create_dir_all(&icons).unwrap();
        std::fs::write(icons.join("zen-browser.png"), b"not really a png").unwrap();

        paths
    }

    #[test]
    fn finds_an_icon_named_in_a_desktop_file() {
        let paths = fixture("find");
        let found = resolve(&paths, "zen").unwrap();
        assert!(found.path.ends_with("128x128/apps/zen-browser.png"));
        assert_eq!(found.name, "Zen");
        assert!(resolve(&paths, "unknown-app").is_none());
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
