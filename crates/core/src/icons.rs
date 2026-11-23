//! Window classes ("zen", "com.t3tools.t3code") to the PNG an app actually ships.
//! PNG only: GPUI can load raster images straight off disk without an asset source.

use std::path::{Path, PathBuf};

use crate::paths::Paths;

#[derive(Debug, Clone)]
pub struct Icon {
    pub path: PathBuf,
    /// The display name from the desktop file, which beats a window class like
    /// `com.t3tools.T3Code` any day.
    pub name: String,
}

pub fn resolve(paths: &Paths, class: &str) -> Option<Icon> {
    let wanted = class.to_lowercase();
    let entry = desktop_entries(paths).into_iter().find(|entry| {
        entry.wmclass.to_lowercase() == wanted || entry.stem.to_lowercase() == wanted
    })?;

    Some(Icon {
        path: icon_path(paths, &entry.icon)?,
        name: entry.name,
    })
}

struct Entry {
    stem: String,
    wmclass: String,
    icon: String,
    name: String,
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

    #[test]
    fn finds_an_icon_named_in_a_desktop_file() {
        let home = std::env::temp_dir().join(format!("wrapped-icons-{}", std::process::id()));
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

        let found = resolve(&paths, "zen").unwrap();
        assert!(found.path.ends_with("128x128/apps/zen-browser.png"));
        assert_eq!(found.name, "Zen");
        assert!(resolve(&paths, "unknown-app").is_none());
        let _ = std::fs::remove_dir_all(&home);
    }
}
