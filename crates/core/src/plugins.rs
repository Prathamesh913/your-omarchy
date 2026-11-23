use std::path::Path;
use std::time::SystemTime;

use chrono::{DateTime, Local};
use serde::Deserialize;

use crate::paths::Paths;

#[derive(Debug, Clone)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub installed_at: Option<DateTime<Local>>,
    pub authored: bool,
}

#[derive(Debug, Default, Clone)]
pub struct Plugins {
    /// Oldest first.
    pub all: Vec<Plugin>,
    pub authored: Vec<Plugin>,
}

impl Plugins {
    pub fn first(&self) -> Option<&Plugin> {
        self.all.first()
    }

    pub fn first_authored(&self) -> Option<&Plugin> {
        self.authored.first()
    }
}

#[derive(Deserialize)]
struct Manifest {
    id: Option<String>,
    name: Option<String>,
    version: Option<String>,
    author: Option<String>,
    description: Option<String>,
}

pub fn collect(paths: &Paths) -> Plugins {
    let dir = paths.plugins_dir();
    let mut all = Vec::new();

    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Plugins::default();
    };

    for entry in entries.flatten() {
        let folder = entry.path();
        let Ok(raw) = std::fs::read_to_string(folder.join("manifest.json")) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_str::<Manifest>(&raw) else {
            continue;
        };

        let folder_name = folder
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let author = manifest.author.unwrap_or_default();
        let id = manifest.id.unwrap_or_else(|| folder_name.clone());
        let authored = author.to_lowercase().contains("prathamesh") || id.contains("prathamesh913");

        all.push(Plugin {
            name: manifest.name.unwrap_or(folder_name),
            version: manifest.version.unwrap_or_default(),
            description: manifest.description.unwrap_or_default(),
            authored,
            installed_at: installed_at(&folder),
            id,
            author,
        });
    }

    all.sort_by(|a, b| match (a.installed_at, b.installed_at) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.name.cmp(&b.name),
    });

    let authored = all.iter().filter(|p| p.authored).cloned().collect();
    Plugins { all, authored }
}

/// Directory birth time is the closest thing to an install date. On filesystems
/// that refuse to report it, fall back to the last write.
fn installed_at(folder: &Path) -> Option<DateTime<Local>> {
    let meta = std::fs::metadata(folder).ok()?;
    let time = meta
        .created()
        .or_else(|_| meta.modified())
        .ok()
        .unwrap_or(SystemTime::UNIX_EPOCH);
    Some(DateTime::<Local>::from(time))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_authored_plugins() {
        let home = std::env::temp_dir().join(format!("wrapped-plugins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = Paths::at(&home);

        for (folder, author) in [
            ("omasot", "kamal"),
            ("io.github.prathamesh913.netintel", "Prathamesh"),
            ("omaconnect", "Jitendra"),
        ] {
            let path = paths.plugins_dir().join(folder);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(
                path.join("manifest.json"),
                format!(
                    r#"{{"id":"{folder}","name":"{folder}","version":"1.0.0","author":"{author}"}}"#
                ),
            )
            .unwrap();
        }

        let plugins = collect(&paths);
        assert_eq!(plugins.all.len(), 3);
        assert_eq!(plugins.authored.len(), 1);
        assert_eq!(
            plugins.first_authored().unwrap().name,
            "io.github.prathamesh913.netintel"
        );
        let _ = std::fs::remove_dir_all(&home);
    }
}
