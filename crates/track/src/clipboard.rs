//! Omarchy's clipboard history keeps only the latest 500 entries, so its size
//! can never answer "how much did I copy". This watcher counts entries that
//! appear while the tracker runs and adds them to the daily rollup.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, SystemTime};

use serde::Deserialize;
use your_omarchy_core::Paths;

use crate::Signal;

const POLL: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
struct Item {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    path: String,
}

pub fn watch(paths: Paths, tx: Sender<Signal>) {
    let path = paths
        .home
        .join(".local/state/omarchy/clipboard-history.json");

    thread::spawn(move || {
        let mut seen: HashSet<u64> = HashSet::new();
        let mut stamp: Option<SystemTime> = None;
        let mut primed = false;

        loop {
            thread::sleep(POLL);

            let modified = std::fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .ok();
            if modified == stamp {
                continue;
            }
            stamp = modified;

            let hashes = read_hashes(&path);
            if hashes.is_empty() {
                continue;
            }

            if !primed {
                // The first read is the baseline: those entries predate us.
                seen = hashes.into_iter().collect();
                primed = true;
                continue;
            }

            let fresh = hashes.iter().filter(|hash| !seen.contains(hash)).count() as u32;
            if fresh > 0 {
                let _ = tx.send(Signal::Clipboard(fresh));
            }
            seen.extend(hashes);

            // Keep the seen set bounded; 4000 is still years of history at 500.
            if seen.len() > 4000 {
                seen.clear();
            }
        }
    });
}

fn read_hashes(path: &PathBuf) -> Vec<u64> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(items) = serde_json::from_str::<Vec<Item>>(&raw) else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| {
            let mut hasher = DefaultHasher::new();
            item.kind.hash(&mut hasher);
            item.text.hash(&mut hasher);
            item.path.hash(&mut hasher);
            hasher.finish()
        })
        .collect()
}
