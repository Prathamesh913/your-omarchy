use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset};
use serde::Deserialize;

use crate::paths::Paths;

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Shell {
    pub commands: usize,
    pub top_commands: Vec<(String, usize)>,
    /// Earliest "recent file" entry, i.e. the first document something opened.
    pub first_document_at: Option<DateTime<FixedOffset>>,
    pub clipboard_items: usize,
    pub clipboard_images: usize,
    /// The actual newest entries, so the slide matches the clipboard menu.
    /// (kind, preview text, capturedAt)
    pub clipboard_recent: Vec<(String, String, String)>,
}

/// Each shell writes history in its own dialect: bash plain lines, zsh optional
/// `: <epoch>:<duration>;<command>` prefixes, fish a little YAML-ish record,
/// nushell plain lines with an optional `timestamp|` prefix.
#[derive(Debug, Clone, Copy)]
enum Flavor {
    Bash,
    Zsh,
    Fish,
    Nu,
}

pub fn collect(paths: &Paths) -> Shell {
    let histories = read_histories(paths);
    let xbel = std::fs::read_to_string(paths.xbel()).unwrap_or_default();
    let clipboard = std::fs::read_to_string(paths.clipboard_history()).unwrap_or_default();

    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut commands = 0;
    for (flavor, history) in &histories {
        accumulate(*flavor, history, &mut counts, &mut commands);
    }

    let mut shell = Shell {
        first_document_at: first_visit(&xbel),
        ..finish_history(counts, commands)
    }
    .with_clipboard(&clipboard);

    // Omarchy's own clipboard tool is not universal; plain `cliphist` is the
    // common fallback and stores the same kind of history.
    if shell.clipboard_items == 0 {
        if let Some(listing) = cliphist_listing(&paths.cliphist_db()) {
            shell = shell.with_cliphist(&listing);
        }
    }

    shell
}

/// Run `cliphist list`, but only when there is a reason to think it exists.
fn cliphist_listing(db: &Path) -> Option<String> {
    if !db.exists() && !command_exists("cliphist") {
        return None;
    }
    let output = std::process::Command::new("cliphist")
        .arg("list")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).to_string())
}

fn command_exists(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| {
                let candidate = dir.join(name);
                candidate.is_file()
            })
        })
        .unwrap_or(false)
}

/// Read every shell history that exists. Users switch shells and keep old files
/// around; a union is more honest than guessing from `$SHELL` alone.
fn read_histories(paths: &Paths) -> Vec<(Flavor, String)> {
    read_histories_with(paths, paths.histfile())
}

fn read_histories_with(paths: &Paths, histfile: Option<PathBuf>) -> Vec<(Flavor, String)> {
    let mut candidates: Vec<(Flavor, PathBuf)> = Vec::new();
    if let Some(histfile) = histfile {
        candidates.push((flavor_for_path(&histfile), histfile));
    }
    for path in paths.zsh_histories() {
        candidates.push((Flavor::Zsh, path));
    }
    for path in paths.bash_histories() {
        candidates.push((Flavor::Bash, path));
    }
    for path in paths.fish_histories() {
        candidates.push((Flavor::Fish, path));
    }
    for path in paths.nu_histories() {
        candidates.push((Flavor::Nu, path));
    }

    let mut seen: HashSet<PathBuf> = HashSet::new();
    candidates
        .into_iter()
        .filter_map(|(flavor, path)| {
            let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if !seen.insert(key) {
                return None;
            }
            // Never let one bad byte cost the whole file: histories pick up
            // pasted binary, invalid UTF-8 and half-written lines all the time.
            let bytes = std::fs::read(&path).ok()?;
            Some((flavor, String::from_utf8_lossy(&bytes).to_string()))
        })
        .collect()
}

/// Guess the dialect behind `$HISTFILE`, which can point anywhere.
fn flavor_for_path(path: &Path) -> Flavor {
    let text = path.to_string_lossy().to_lowercase();
    if text.contains("fish") {
        Flavor::Fish
    } else if text.contains("nushell") || text.contains("/nu/") {
        Flavor::Nu
    } else if text.contains("zsh") {
        Flavor::Zsh
    } else {
        Flavor::Bash
    }
}

fn accumulate(
    flavor: Flavor,
    history: &str,
    counts: &mut HashMap<String, usize>,
    commands: &mut usize,
) {
    for line in history.lines() {
        let Some(command) = command_of(flavor, line) else {
            continue;
        };
        *commands += 1;
        let Some(word) = command.split_whitespace().next() else {
            continue;
        };
        // History picks up continuation lines, flags and pipes; only keep real commands.
        let plausible = word.starts_with(|c: char| c.is_alphabetic())
            && word
                .chars()
                .all(|c| c.is_alphanumeric() || "._-:".contains(c));
        if plausible {
            *counts.entry(word.to_string()).or_default() += 1;
        }
    }
}

fn finish_history(mut counts: HashMap<String, usize>, commands: usize) -> Shell {
    let mut top: Vec<(String, usize)> = counts.drain().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    top.truncate(8);

    Shell {
        commands,
        top_commands: top,
        ..Shell::default()
    }
}

fn command_of(flavor: Flavor, raw: &str) -> Option<&str> {
    let line = raw.trim();
    if line.is_empty() {
        return None;
    }

    match flavor {
        // fish writes one `- cmd: <command>` header per entry and metadata after it.
        Flavor::Fish => line
            .strip_prefix("- cmd:")
            .map(str::trim)
            .filter(|command| !command.is_empty()),
        Flavor::Zsh => {
            let command = strip_zsh_timestamp(line).unwrap_or(line).trim();
            (!command.is_empty() && !command.starts_with('#')).then_some(command)
        }
        // nushell is close to bash: one command per line, sometimes prefixed by a
        // human-readable timestamp in older releases.
        Flavor::Nu => {
            if line.starts_with('#') {
                return None;
            }
            let command = nu_command(line).trim();
            (!command.is_empty()).then_some(command)
        }
        Flavor::Bash => (!line.starts_with('#')).then_some(line),
    }
}

/// `2023-09-24 21:13:05|git status` -> `git status`. A command can legitimately
/// contain `|`, so only strip the prefix when it really looks like a timestamp.
fn nu_command(line: &str) -> &str {
    match line.rsplit_once('|') {
        Some((stamp, command)) if looks_like_timestamp(stamp.trim()) => command,
        _ => line,
    }
}

fn looks_like_timestamp(value: &str) -> bool {
    !value.is_empty()
        && value.starts_with(|c: char| c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | ' ' | '.' | '+' | 'T'))
}

/// `: 1700000000:0;git status` -> `git status`, but only when it really is one.
fn strip_zsh_timestamp(line: &str) -> Option<&str> {
    let rest = line.strip_prefix(": ")?;
    let (stamp, rest) = rest.split_once(':')?;
    if stamp.is_empty() || !stamp.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let (duration, command) = rest.split_once(';')?;
    if !duration.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(command)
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
    #[serde(rename = "capturedAt")]
    captured_at: Option<String>,
}

impl Shell {
    fn with_clipboard(mut self, raw: &str) -> Self {
        let items = serde_json::from_str::<Vec<ClipboardItem>>(raw).unwrap_or_default();
        self.clipboard_items = items.len();
        self.clipboard_images = items.iter().filter(|i| i.kind == "image").count();
        self.clipboard_recent = items
            .iter()
            .take(6)
            .map(|item| {
                let preview = item.text.lines().next().unwrap_or("").trim().to_string();
                let kind = if item.kind == "image" {
                    "image"
                } else if preview.contains("http://") || preview.contains("https://") {
                    "url"
                } else {
                    "text"
                };
                (
                    kind.to_string(),
                    preview,
                    item.captured_at.clone().unwrap_or_default(),
                )
            })
            .collect();
        self
    }

    /// `cliphist list` prints one entry per line: `<id>\t<preview>`. Binary
    /// entries are rendered as `[[ binary data … png 1080x1920 ]]`.
    fn with_cliphist(mut self, raw: &str) -> Self {
        let lines: Vec<&str> = raw
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        self.clipboard_items = lines.len();
        self.clipboard_images = lines.iter().filter(|line| is_cliphist_image(line)).count();
        self.clipboard_recent = lines
            .iter()
            .take(6)
            .map(|line| {
                let preview = line
                    .split_once('\t')
                    .map(|(_, value)| value.trim())
                    .unwrap_or_else(|| line.trim())
                    .to_string();
                let kind = if is_cliphist_image(line) {
                    "image"
                } else if preview.contains("http://") || preview.contains("https://") {
                    "url"
                } else {
                    "text"
                };
                (kind.to_string(), preview, String::new())
            })
            .collect();
        self
    }
}

fn is_cliphist_image(line: &str) -> bool {
    let line = line.to_lowercase();
    let binary_image = line.contains("binary data")
        && ["png", "jpg", "jpeg", "webp", "gif", "image"]
            .iter()
            .any(|marker| line.contains(marker));
    binary_image || line.contains("image/png")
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
    fn strips_zsh_extended_timestamps() {
        assert_eq!(
            strip_zsh_timestamp(": 1700000000:0;git status"),
            Some("git status")
        );
        assert_eq!(strip_zsh_timestamp("git status"), None);
        assert_eq!(strip_zsh_timestamp(": not-a-stamp:0;git status"), None);
    }

    #[test]
    fn counts_zsh_commands() {
        let history = ": 1700000000:0;git status\n: 1700000001:0;clear\n: 1700000002:0;git push\n: 1700000003:0;clear\n";
        let shell = history_stats_with(Flavor::Zsh, history);
        assert_eq!(shell.commands, 4);
        assert_eq!(shell.top_commands[0], ("clear".to_string(), 2));
        assert_eq!(shell.top_commands[1], ("git".to_string(), 2));
    }

    #[test]
    fn counts_fish_commands_and_skips_metadata() {
        let history = "- cmd: git status\n  when: 1700000000\n  paths:\n    - /tmp\n- cmd: clear\n  when: 1700000001\n- cmd: git push\n  when: 1700000002\n";
        let shell = history_stats_with(Flavor::Fish, history);
        assert_eq!(shell.commands, 3);
        assert_eq!(shell.top_commands[0], ("git".to_string(), 2));
    }

    #[test]
    fn reads_whichever_history_files_exist() {
        let home = std::env::temp_dir().join(format!("wrapped-shell-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = Paths::at(&home);
        std::fs::create_dir_all(paths.home.join(".local/share/fish")).unwrap();
        std::fs::write(paths.zsh_history(), ": 1700000000:0;git status\n").unwrap();
        std::fs::write(paths.fish_history(), "- cmd: git push\n").unwrap();

        // Pass `None` so a developer's real $HISTFILE cannot leak into the test.
        let shell = stats_from(read_histories_with(&paths, None));
        assert_eq!(shell.commands, 2);
        assert_eq!(shell.top_commands[0], ("git".to_string(), 2));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn dedupes_histfile_that_is_also_a_standard_path() {
        let home =
            std::env::temp_dir().join(format!("wrapped-shell-histfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = Paths::at(&home);
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(paths.zsh_history(), ": 1700000000:0;git status\n").unwrap();

        let histories = read_histories_with(&paths, Some(paths.zsh_history()));
        assert_eq!(histories.len(), 1);
        assert_eq!(histories[0].1, ": 1700000000:0;git status\n");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn reads_histories_that_are_not_valid_utf8() {
        let home = std::env::temp_dir().join(format!("wrapped-shell-lossy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let paths = Paths::at(&home);
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(
            paths.bash_history(),
            b"git status\n\xFF\xFE binary paste\nclear\n",
        )
        .unwrap();

        let histories = read_histories_with(&paths, None);
        assert_eq!(histories.len(), 1);
        let shell = stats_from(histories);
        assert_eq!(shell.commands, 3);
        assert_eq!(shell.top_commands[0], ("clear".to_string(), 1));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn counts_nushell_commands() {
        let history =
            "2023-09-24 21:13:05|git status\n# a comment\nls -la\n2023-09-24 21:14:00|git push\n";
        let shell = history_stats_with(Flavor::Nu, history);
        assert_eq!(shell.commands, 3);
        assert_eq!(shell.top_commands[0], ("git".to_string(), 2));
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
    fn recent_entries_keep_the_clipboard_order_and_kind() {
        let shell = Shell::default().with_clipboard(
            r#"[{"type":"image","path":"/tmp/x.png","capturedAt":"Thursday 20:53"},
                {"type":"text","text":"http://localhost:4179/prototype-onboarding","capturedAt":"Thursday 20:52"},
                {"type":"text","text":"Things I like from each version so make a split","capturedAt":"Thursday 20:51"}]"#,
        );
        assert_eq!(shell.clipboard_recent.len(), 3);
        assert_eq!(shell.clipboard_recent[0].0, "image");
        assert_eq!(shell.clipboard_recent[0].2, "Thursday 20:53");
        assert_eq!(shell.clipboard_recent[1].0, "url");
        assert_eq!(shell.clipboard_recent[2].0, "text");
    }

    #[test]
    fn counts_clipboard_by_kind() {
        let shell = Shell::default()
            .with_clipboard(r#"[{"type":"image"},{"type":"text"},{"type":"image"}]"#);
        assert_eq!(shell.clipboard_items, 3);
        assert_eq!(shell.clipboard_images, 2);
    }

    #[test]
    fn falls_back_to_cliphist_listings() {
        let listing = "\
12\tsee https://x.com/a
13\t[[ binary data 4.2 KiB png 1080x1920 ]]
14\thttps://www.x.com/b
15\t[[ binary data 12 KiB image/png ]]
";
        let shell = Shell::default().with_cliphist(listing);
        assert_eq!(shell.clipboard_items, 4);
        assert_eq!(shell.clipboard_images, 2);
        assert_eq!(shell.clipboard_recent[0].0, "url");
        assert_eq!(shell.clipboard_recent[1].0, "image");
    }

    fn history_stats(history: &str) -> Shell {
        history_stats_with(Flavor::Bash, history)
    }

    fn history_stats_with(flavor: Flavor, history: &str) -> Shell {
        let mut counts = HashMap::new();
        let mut commands = 0;
        accumulate(flavor, history, &mut counts, &mut commands);
        finish_history(counts, commands)
    }

    fn stats_from(histories: Vec<(Flavor, String)>) -> Shell {
        let mut counts = HashMap::new();
        let mut commands = 0;
        for (flavor, history) in &histories {
            accumulate(*flavor, history, &mut counts, &mut commands);
        }
        finish_history(counts, commands)
    }
}
