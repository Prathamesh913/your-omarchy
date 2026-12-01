use std::path::Path;
use std::process::Command;
use std::time::SystemTime;

use chrono::{DateTime, Local};
use serde::Deserialize;

use crate::paths::Paths;

/// Installed plugins capped to this many, so a machine with a hundred plugins
/// cannot turn the deck into an endless catalogue.
const MAX_PROVIDERS: usize = 12;

/// A provider may not dump more than this much JSON at us.
const MAX_PROVIDER_OUTPUT: usize = 256 * 1024;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub installed_at: Option<DateTime<Local>>,
    pub authored: bool,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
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

/// The JSON contract a plugin speaks to add its own slides.
///
/// A plugin can ship either a static `wrapped.json` beside its `manifest.json`
/// or an executable `wrapped-provider` that prints the same object to stdout.
/// The provider wins when both exist, so it can answer with fresh numbers.
///
/// ```json
/// {
///   "title": "Netintel",
///   "slides": [
///     {
///       "kicker": "NETINTEL",
///       "headline": "34 networks probed",
///       "caption": "Every one of them from this machine.",
///       "rows": [{ "label": "Busiest band", "value": "5GHz" }]
///     }
///   ]
/// }
/// ```
#[derive(Debug, Clone, Default, Deserialize)]
pub struct PluginDeck {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub slides: Vec<PluginSlide>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PluginSlide {
    #[serde(default)]
    pub kicker: Option<String>,
    #[serde(default)]
    pub headline: String,
    #[serde(default)]
    pub caption: Option<String>,
    #[serde(default)]
    pub rows: Vec<PluginRow>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PluginRow {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone)]
pub struct PluginProvider {
    pub id: String,
    pub name: String,
    pub deck: PluginDeck,
}

#[derive(Deserialize)]
struct Manifest {
    id: Option<String>,
    name: Option<String>,
    version: Option<String>,
    author: Option<String>,
    description: Option<String>,
}

/// Names that count as "this machine's author". Nothing is hardcoded: the login
/// user, the home directory name and the git identity are all read from the
/// machine, so forks and renamed checkouts keep working.
fn local_identities(paths: &Paths) -> Vec<String> {
    let mut identities = Vec::new();
    for key in ["USER", "LOGNAME"] {
        if let Ok(value) = std::env::var(key) {
            identities.push(value);
        }
    }
    if let Some(name) = paths.home.file_name() {
        identities.push(name.to_string_lossy().to_string());
    }
    if let Ok(output) = Command::new("git")
        .args(["config", "--global", "user.name"])
        .output()
    {
        if output.status.success() {
            let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !name.is_empty() {
                identities.push(name);
            }
        }
    }
    identities.retain(|identity| !identity.trim().is_empty());
    identities
}

/// A plugin counts as locally authored when it is linked into the plugins
/// directory from somewhere inside this home (`omarchy dev link`) or when its
/// manifest names this user.
///
/// System plugins are often symlinked too — `/opt/superwhisper/...`,
/// `/usr/share/voxtype/...` — so a bare "is a symlink" test credits the user
/// with work they did not do.
fn is_authored(
    paths: &Paths,
    folder: &Path,
    author: &str,
    id: &str,
    identities: &[String],
) -> bool {
    if is_home_link(paths, folder) {
        return true;
    }

    let author = author.trim().to_lowercase();
    let id = id.to_lowercase();
    identities.iter().any(|identity| {
        let identity = identity.trim().to_lowercase();
        // Short logins would match almost any manifest.
        if identity.chars().count() < 3 {
            return false;
        }
        (!author.is_empty() && author.contains(&identity)) || id.contains(&identity)
    })
}

fn is_home_link(paths: &Paths, folder: &Path) -> bool {
    let is_link = folder
        .symlink_metadata()
        .map(|meta| meta.is_symlink())
        .unwrap_or(false);
    if !is_link {
        return false;
    }
    let Ok(target) = std::fs::canonicalize(folder) else {
        return false;
    };
    let home = std::fs::canonicalize(&paths.home).unwrap_or_else(|_| paths.home.clone());
    target.starts_with(&home)
}

pub fn collect(paths: &Paths) -> Plugins {
    let dir = paths.plugins_dir();
    let mut all = Vec::new();
    let identities = local_identities(paths);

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
        let authored = is_authored(paths, &folder, &author, &id, &identities);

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

/// Deck contributions from installed plugins.
///
/// Only plugins that live in `~/.config/omarchy/plugins/` are considered, and a
/// provider is only executed when the file is present and executable. Invalid
/// JSON, failing scripts and decks without slides are ignored rather than
/// failing the whole Wrapped.
pub fn provider_decks(paths: &Paths) -> Vec<PluginProvider> {
    let dir = paths.plugins_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut providers = Vec::new();
    for entry in entries.flatten() {
        let folder = entry.path();
        if !folder.is_dir() {
            continue;
        }
        let Some(deck) = deck_for(&folder) else {
            continue;
        };
        if deck.slides.is_empty() {
            continue;
        }
        let id = folder
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let name = deck.title.clone().unwrap_or_else(|| id.clone());
        providers.push(PluginProvider { id, name, deck });
    }

    providers.sort_by(|a, b| a.id.cmp(&b.id));
    providers.truncate(MAX_PROVIDERS);
    providers
}

fn deck_for(folder: &Path) -> Option<PluginDeck> {
    if let Some(deck) = run_provider(folder) {
        return Some(deck);
    }
    let raw = std::fs::read_to_string(folder.join("wrapped.json")).ok()?;
    parse_deck(&raw)
}

fn run_provider(folder: &Path) -> Option<PluginDeck> {
    let script = folder.join("wrapped-provider");
    if !script.is_file() {
        return None;
    }
    let output = Command::new(&script)
        .current_dir(folder)
        .env(
            "YOUR_OMARCHY_PLUGIN",
            folder
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default(),
        )
        .output()
        .ok()?;
    if !output.status.success() || output.stdout.len() > MAX_PROVIDER_OUTPUT {
        return None;
    }
    parse_deck(std::str::from_utf8(&output.stdout).ok()?)
}

/// Parse the shared provider contract. Exposed so tools can validate a
/// `wrapped.json` before shipping it.
///
/// A full deck (`{"slides": [...]}`), one bare slide, and a bare array of
/// slides are all accepted; the deck form is the documented one.
pub fn parse_deck(raw: &str) -> Option<PluginDeck> {
    if let Ok(deck) = serde_json::from_str::<PluginDeck>(raw) {
        if !deck.slides.is_empty() {
            return Some(deck);
        }
    }
    if let Ok(slides) = serde_json::from_str::<Vec<PluginSlide>>(raw) {
        if !slides.is_empty() {
            return Some(PluginDeck {
                title: None,
                slides,
            });
        }
    }
    let slide = serde_json::from_str::<PluginSlide>(raw).ok()?;
    if slide.headline.trim().is_empty() && slide.rows.is_empty() {
        return None;
    }
    Some(PluginDeck {
        title: None,
        slides: vec![slide],
    })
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
    fn matches_authored_plugins_by_local_identity() {
        let identities = vec!["alice".to_string()];
        let paths = Paths::at("/nonexistent-home");
        let folder = Path::new("/nonexistent/plugin");

        assert!(is_authored(&paths, folder, "Alice", "example", &identities));
        assert!(is_authored(
            &paths,
            folder,
            "",
            "com.alice.example",
            &identities
        ));
        assert!(!is_authored(
            &paths,
            folder,
            "Bob",
            "com.bob.example",
            &identities
        ));
        assert!(!is_authored(&paths, folder, "", "example", &[]));
    }

    #[cfg(unix)]
    #[test]
    fn system_symlinks_are_not_authored() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!("wrapped-plugins-sys-{}", std::process::id()));
        let home = root.join("home");
        let paths = Paths::at(&home);
        std::fs::create_dir_all(paths.plugins_dir()).unwrap();

        // A vendor plugin installed under /opt, linked into the plugins dir.
        let vendor = root.join("opt/superwhisper");
        std::fs::create_dir_all(&vendor).unwrap();
        std::fs::write(
            vendor.join("manifest.json"),
            r#"{"id":"superwhisper.panel","name":"Superwhisper","author":"Superwhisper"}"#,
        )
        .unwrap();
        symlink(&vendor, paths.plugins_dir().join("superwhisper-panel")).unwrap();

        let plugins = collect(&paths);
        assert_eq!(plugins.all.len(), 1);
        assert!(plugins.authored.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn ranks_symlinked_authored_plugins() {
        use std::os::unix::fs::symlink;

        let home = std::env::temp_dir().join(format!("wrapped-plugins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = Paths::at(&home);
        std::fs::create_dir_all(paths.plugins_dir()).unwrap();

        for folder in ["example-one", "example-two"] {
            let path = paths.plugins_dir().join(folder);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(
                path.join("manifest.json"),
                format!(r#"{{"id":"{folder}","name":"{folder}","version":"1.0.0","author":""}}"#),
            )
            .unwrap();
        }

        // `omarchy dev link` leaves a symlink in the plugins directory.
        let checkout = home.join("checkout");
        std::fs::create_dir_all(&checkout).unwrap();
        std::fs::write(
            checkout.join("manifest.json"),
            r#"{"id":"local-dev","name":"local-dev","version":"0.1.0","author":"Elsewhere"}"#,
        )
        .unwrap();
        symlink(&checkout, paths.plugins_dir().join("local-dev")).unwrap();

        let plugins = collect(&paths);
        assert_eq!(plugins.all.len(), 3);
        assert_eq!(plugins.authored.len(), 1);
        assert_eq!(plugins.first_authored().unwrap().name, "local-dev");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn reads_static_wrapped_json_from_plugins() {
        let home = std::env::temp_dir().join(format!("wrapped-provider-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = Paths::at(&home);

        let plugin = paths.plugins_dir().join("netintel");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(
            plugin.join("wrapped.json"),
            r#"{"title":"Netintel","slides":[{"kicker":"NETINTEL","headline":"34 networks","rows":[{"label":"Band","value":"5GHz"}]}]}"#,
        )
        .unwrap();

        let empty = paths.plugins_dir().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::write(empty.join("wrapped.json"), r#"{"slides":[]}"#).unwrap();

        let providers = provider_decks(&paths);
        assert_eq!(providers.len(), 1);
        assert_eq!(providers[0].name, "Netintel");
        assert_eq!(providers[0].deck.slides[0].headline, "34 networks");
        assert_eq!(providers[0].deck.slides[0].rows[0].value, "5GHz");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn ignores_malformed_provider_json() {
        assert!(parse_deck("not json").is_none());
        assert!(parse_deck(r#"{"slides":[]}"#).is_none());
        assert!(parse_deck(r#"{"slides":[{"headline":"ok"}]}"#).is_some());
        assert!(parse_deck(r#"{"headline":"one slide"}"#).is_some());
        assert!(parse_deck(r#"[{"headline":"first"},{"headline":"second"}]"#).is_some());
        assert!(parse_deck(r#"{"rows":[]}"#).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn runs_an_executable_wrapped_provider() {
        use std::os::unix::fs::PermissionsExt;

        let home = std::env::temp_dir().join(format!("wrapped-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = Paths::at(&home);

        let plugin = paths.plugins_dir().join("live-plugin");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(
            plugin.join("wrapped.json"),
            r#"{"title":"Static","slides":[{"headline":"static stats"}]}"#,
        )
        .unwrap();
        let script = plugin.join("wrapped-provider");
        std::fs::write(
            &script,
            "#!/bin/sh\nprintf '%s' '{\"title\":\"Live\",\"slides\":[{\"headline\":\"live stats\"}]}'",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        // Filesystems mounted noexec make this test meaningless rather than broken.
        let runnable = Command::new(&script)
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false);
        if runnable {
            let providers = provider_decks(&paths);
            assert_eq!(providers.len(), 1);
            assert_eq!(providers[0].name, "Live");
            assert_eq!(providers[0].deck.slides[0].headline, "live stats");
        }
        let _ = std::fs::remove_dir_all(&home);
    }
}
