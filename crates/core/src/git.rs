//! What lives in `~/Projects`: repos, the commits you actually authored (cloned
//! upstream histories would otherwise dominate), and the languages you use.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::NaiveDate;

use crate::paths::Paths;

#[derive(Debug, Clone)]
pub struct Repo {
    pub name: String,
    pub commits: usize,
    pub last_commit: Option<NaiveDate>,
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

        let commits = git_output(
            &repo,
            &["log", "--format=%h", &format!("--author={author}")],
        )
        .map(|out| out.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);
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
}
