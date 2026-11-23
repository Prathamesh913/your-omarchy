use std::collections::HashMap;

use chrono::{DateTime, FixedOffset};
use serde::Deserialize;

use crate::paths::Paths;

#[derive(Debug, Default, Clone)]
pub struct Shell {
    pub commands: usize,
    pub top_commands: Vec<(String, usize)>,
    /// Earliest "recent file" entry, i.e. the first document something opened.
    pub first_document_at: Option<DateTime<FixedOffset>>,
    pub clipboard_items: usize,
    pub clipboard_images: usize,
    /// Hosts found in copied text, most copied first.
    pub clipboard_domains: Vec<(String, usize)>,
}

pub fn collect(paths: &Paths) -> Shell {
    let history = std::fs::read_to_string(paths.bash_history()).unwrap_or_default();
    let xbel = std::fs::read_to_string(paths.xbel()).unwrap_or_default();
    let clipboard = std::fs::read_to_string(paths.clipboard_history()).unwrap_or_default();

    Shell {
        first_document_at: first_visit(&xbel),
        ..history_stats(&history)
    }
    .with_clipboard(&clipboard)
}

fn history_stats(history: &str) -> Shell {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut commands = 0;

    for line in history.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        commands += 1;
        let Some(word) = line.split_whitespace().next() else {
            continue;
        };
        // History picks up continuation lines, flags and pipes; only keep real commands.
        let plausible = word.starts_with(|c: char| c.is_alphabetic())
            && word
                .chars()
                .all(|c| c.is_alphanumeric() || "._-:".contains(c));
        if plausible {
            *counts.entry(word).or_default() += 1;
        }
    }

    let mut top: Vec<(String, usize)> = counts
        .into_iter()
        .map(|(word, count)| (word.to_string(), count))
        .collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    top.truncate(8);

    Shell {
        commands,
        top_commands: top,
        ..Shell::default()
    }
}

fn first_visit(xbel: &str) -> Option<DateTime<FixedOffset>> {
    xbel.match_indices("visited=\"")
        .filter_map(|(index, _)| {
            let rest = &xbel[index + "visited=\"".len()..];
            let end = rest.find('"')?;
            DateTime::parse_from_rfc3339(&rest[..end]).ok()
        })
        .min()
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ClipboardItem {
    #[serde(rename = "type")]
    kind: String,
    text: String,
}

impl Shell {
    fn with_clipboard(mut self, raw: &str) -> Self {
        let items = serde_json::from_str::<Vec<ClipboardItem>>(raw).unwrap_or_default();
        self.clipboard_items = items.len();
        self.clipboard_images = items.iter().filter(|i| i.kind == "image").count();
        self.clipboard_domains = top_hosts(&items);
        self
    }
}

fn top_hosts(items: &[ClipboardItem]) -> Vec<(String, usize)> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for item in items {
        for host in hosts_in(&item.text) {
            *counts.entry(host).or_default() += 1;
        }
    }
    let mut top: Vec<(String, usize)> = counts.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    top.truncate(6);
    top
}

fn hosts_in(text: &str) -> Vec<String> {
    let mut hosts = Vec::new();
    let mut rest = text;
    while let Some(index) = rest.find("http://").or_else(|| rest.find("https://")) {
        let after = &rest[index..];
        let after = after
            .split_once("://")
            .map(|(_, tail)| tail)
            .unwrap_or(after);
        let host = after
            .split(['/', ' ', '?', '#', '"'])
            .next()
            .unwrap_or("")
            .trim_start_matches("www.")
            .to_lowercase();
        if !host.is_empty() && host.contains('.') {
            hosts.push(host);
        }
        rest = after;
        if rest.is_empty() {
            break;
        }
    }
    hosts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_commands_without_timestamp_lines() {
        let history =
            "#1700000000\nclear\ngit status\nclear\ngit push\nsudo pacman -Syu\n\ngit log\n";
        let shell = history_stats(history);
        assert_eq!(shell.commands, 6);
        assert_eq!(shell.top_commands[0], ("git".to_string(), 3));
        assert_eq!(shell.top_commands[1], ("clear".to_string(), 2));
    }

    #[test]
    fn finds_the_oldest_recent_file() {
        let xbel = r#"
          <bookmark href="file:///a" visited="2026-08-02T10:00:00Z"/>
          <bookmark href="file:///b" visited="2026-07-30T18:24:08.313897Z"/>
          <bookmark href="file:///c" visited="2026-09-01T10:00:00Z"/>
        "#;
        assert_eq!(
            first_visit(xbel).unwrap().to_string(),
            "2026-07-30 18:24:08.313897 +00:00"
        );
    }

    #[test]
    fn counts_copied_hosts() {
        let mut shell = Shell::default();
        shell = shell.with_clipboard(
            r#"[{"type":"text","text":"see https://x.com/a and https://www.x.com/b"},
                {"type":"text","text":"https://cineprint.click/path?q=1"},
                {"type":"image"}]"#,
        );
        assert_eq!(shell.clipboard_domains[0], ("x.com".to_string(), 2));
        assert_eq!(shell.clipboard_domains[1].0, "cineprint.click");
    }

    #[test]
    fn counts_clipboard_by_kind() {
        let shell = Shell::default()
            .with_clipboard(r#"[{"type":"image"},{"type":"text"},{"type":"image"}]"#);
        assert_eq!(shell.clipboard_items, 3);
        assert_eq!(shell.clipboard_images, 2);
    }
}
