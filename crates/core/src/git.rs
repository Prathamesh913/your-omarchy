//! What lives in `~/Projects`: repos, the commits you actually authored (cloned
//! upstream histories would otherwise dominate), and the languages you use.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::{NaiveDate, Timelike};

use crate::paths::Paths;

#[derive(Debug, Clone)]
pub struct Repo {
    pub name: String,
    pub commits: usize,
    pub last_commit: Option<NaiveDate>,
}

/// Authored commits bucketed by the local hour they were written.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TimeOfDay {
    pub morning: usize,
    pub afternoon: usize,
    pub evening: usize,
    pub night: usize,
}

impl TimeOfDay {
    pub fn add(&mut self, hour: u32) {
        match hour {
            5..=11 => self.morning += 1,
            12..=16 => self.afternoon += 1,
            17..=21 => self.evening += 1,
            _ => self.night += 1,
        }
    }

    pub fn total(&self) -> usize {
        self.morning + self.afternoon + self.evening + self.night
    }

    /// Label and count for the busiest window, or `None` when nothing landed.
    pub fn busiest(&self) -> Option<(&'static str, usize)> {
        [
            ("morning", self.morning),
            ("afternoon", self.afternoon),
            ("evening", self.evening),
            ("night", self.night),
        ]
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .max_by_key(|(_, count)| *count)
    }
}

#[derive(Debug, Default, Clone)]
pub struct Git {
    pub repos: usize,
    pub commits: usize,
    /// Most commits first.
    pub top: Vec<Repo>,
    /// Extension -> files, most first.
    pub languages: Vec<(String, usize)>,
    pub last_commit: Option<NaiveDate>,
    /// Lines added and deleted across authored commits.
    pub added: u64,
    pub deleted: u64,
    /// When those commits happened, by local hour.
    pub by_time: TimeOfDay,
}

const SKIP_DIRS: [&str; 7] = [
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    "vendor",
    ".venv",
];
const LANGUAGE_EXTENSIONS: [&str; 12] = [
    "rs", "ts", "tsx", "js", "jsx", "py", "swift", "lua", "go", "css", "html", "sh",
];

pub fn collect(paths: &Paths) -> Git {
    let root = paths.home.join("Projects");
    let author = author_name();
    let mut git = Git::default();

    let Ok(entries) = std::fs::read_dir(&root) else {
        return git;
    };

    for entry in entries.flatten() {
        let repo = entry.path();
        if !repo.join(".git").exists() {
            continue;
        }
        git.repos += 1;
        let name = repo
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();

        let stamps = git_output(
            &repo,
            &["log", "--format=%aI", &format!("--author={author}")],
        )
        .unwrap_or_default();
        let commits = stamps.lines().filter(|l| !l.trim().is_empty()).count();
        for stamp in stamps.lines() {
            if let Some(hour) = parse_hour(stamp) {
                git.by_time.add(hour);
            }
        }

        let shortstat = git_output(
            &repo,
            &[
                "log",
                "--shortstat",
                "--format=",
                &format!("--author={author}"),
            ],
        )
        .unwrap_or_default();
        let (added, deleted) = parse_shortstat(&shortstat);
        git.added += added;
        git.deleted += deleted;

        let last = git_output(&repo, &["log", "-1", "--format=%cs"])
            .and_then(|out| parse_date(out.lines().next().unwrap_or("")));
        if let Some(date) = last {
            git.last_commit = Some(git.last_commit.map_or(date, |current| current.max(date)));
        }

        git.commits += commits;
        if commits > 0 {
            git.top.push(Repo {
                name,
                commits,
                last_commit: last,
            });
        }
    }

    git.top.sort_by(|a, b| b.commits.cmp(&a.commits));
    git.top.truncate(4);
    git.languages = count_languages(&root);
    git
}

/// Authored commits per calendar day, for backfilling days the tracker never saw.
pub fn commits_per_day(paths: &Paths) -> BTreeMap<NaiveDate, usize> {
    let mut days: BTreeMap<NaiveDate, usize> = BTreeMap::new();
    let author = author_name();
    let Ok(entries) = std::fs::read_dir(paths.home.join("Projects")) else {
        return days;
    };

    for entry in entries.flatten() {
        let repo = entry.path();
        if !repo.join(".git").exists() {
            continue;
        }
        let Some(out) = git_output(
            &repo,
            &["log", "--format=%cs", &format!("--author={author}")],
        ) else {
            continue;
        };
        for line in out.lines() {
            if let Some(date) = parse_date(line) {
                *days.entry(date).or_default() += 1;
            }
        }
    }
    days
}

fn author_name() -> String {
    Command::new("git")
        .args(["config", "--global", "user.name"])
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|name| !name.is_empty())
        .or_else(|| std::env::var("USER").ok())
        .unwrap_or_default()
}

fn git_output(repo: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

fn parse_date(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok()
}

/// Git's `%aI` is an RFC 3339 stamp with the author's offset, so the hour here
/// is the hour the author experienced.
fn parse_hour(value: &str) -> Option<u32> {
    chrono::DateTime::parse_from_rfc3339(value.trim())
        .ok()
        .map(|stamp| stamp.hour())
}

/// ` 2 files changed, 12 insertions(+), 3 deletions(-)` -> (12, 3).
fn parse_shortstat(output: &str) -> (u64, u64) {
    let mut added = 0;
    let mut deleted = 0;
    for line in output.lines() {
        if !line.contains("changed") {
            continue;
        }
        added += number_before(line, "insertion");
        deleted += number_before(line, "deletion");
    }
    (added, deleted)
}

fn number_before(line: &str, marker: &str) -> u64 {
    let Some(index) = line.find(marker) else {
        return 0;
    };
    line[..index]
        .split(|ch: char| !ch.is_ascii_digit())
        .rfind(|part| !part.is_empty())
        .and_then(|part| part.parse().ok())
        .unwrap_or(0)
}

fn count_languages(root: &Path) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    walk(root, 0, &mut counts);
    let mut languages: Vec<(String, usize)> = counts.into_iter().collect();
    languages.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    languages.truncate(5);
    languages
}

fn walk(dir: &Path, depth: usize, counts: &mut BTreeMap<String, usize>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path: PathBuf = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                walk(&path, depth + 1, counts);
            }
            continue;
        }
        if let Some(extension) = path.extension().and_then(|ext| ext.to_str()) {
            if LANGUAGE_EXTENSIONS.contains(&extension) {
                *counts.entry(extension.to_string()).or_default() += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tallies_source_files_and_skips_build_dirs() {
        let home = std::env::temp_dir().join(format!("wrapped-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let project = home.join("Projects/app");
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::create_dir_all(project.join("node_modules/pkg")).unwrap();
        std::fs::write(project.join("src/main.rs"), "").unwrap();
        std::fs::write(project.join("src/lib.rs"), "").unwrap();
        std::fs::write(project.join("src/app.ts"), "").unwrap();
        std::fs::write(project.join("node_modules/pkg/index.js"), "").unwrap();
        std::fs::write(project.join("notes.md"), "").unwrap();

        let languages = count_languages(&home.join("Projects"));
        assert_eq!(languages[0], ("rs".to_string(), 2));
        assert_eq!(languages[1], ("ts".to_string(), 1));
        assert_eq!(languages.len(), 2);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn parses_churn_from_shortstat() {
        assert_eq!(
            parse_shortstat(" 2 files changed, 12 insertions(+), 3 deletions(-)\n"),
            (12, 3)
        );
        assert_eq!(parse_shortstat(" 1 file changed, 1 insertion(+)\n"), (1, 0));
        assert_eq!(parse_shortstat(" 1 file changed, 4 deletions(-)\n"), (0, 4));
        assert_eq!(parse_shortstat("nothing here\n"), (0, 0));
    }

    #[test]
    fn buckets_commits_by_time_of_day() {
        let mut by_time = TimeOfDay::default();
        for hour in [6, 9, 13, 16, 19, 21, 23, 2] {
            by_time.add(hour);
        }
        assert_eq!(by_time.morning, 2);
        assert_eq!(by_time.afternoon, 2);
        assert_eq!(by_time.evening, 2);
        assert_eq!(by_time.night, 2);
        assert_eq!(by_time.total(), 8);
        assert_eq!(parse_hour("2026-11-22T19:45:00+05:30"), Some(19));
    }
}
