use std::path::{Path, PathBuf};

/// Every file the collectors care about, rooted at a HOME so tests can point at fixtures.
#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
    /// Fixtures stay self-contained; a real install also reads system
    /// applications and icon themes.
    system: bool,
}

impl Paths {
    pub fn discover() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        Self { home, system: true }
    }

    pub fn at(home: impl Into<PathBuf>) -> Self {
        Self {
            home: home.into(),
            system: false,
        }
    }

    pub(crate) fn system_dirs(&self) -> bool {
        self.system
    }

    pub fn pacman_log(&self) -> PathBuf {
        self.pacman_log_dir().join("pacman.log")
    }

    fn pacman_log_dir(&self) -> PathBuf {
        if self.home == Path::new("/") {
            return PathBuf::from("/var/log");
        }
        // Fixture trees keep a pacman.log at the root.
        let rooted = self.home.join("var/log");
        if rooted.exists() {
            rooted
        } else {
            PathBuf::from("/var/log")
        }
    }

    /// The active pacman log plus any rotated ones, oldest first. `logrotate`
    /// moves older history into `pacman.log.2`, `.3`, ... and the active file's
    /// first line becomes the rotation date, so reading only the active file
    /// would silently reset the install date.
    pub fn pacman_logs(&self) -> Vec<PathBuf> {
        let dir = self.pacman_log_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            let active = dir.join("pacman.log");
            return active.exists().then_some(active).into_iter().collect();
        };

        let mut rotated: Vec<(u32, PathBuf)> = Vec::new();
        let mut active: Option<PathBuf> = None;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "pacman.log" {
                active = Some(entry.path());
            } else if let Some(index) = name
                .strip_prefix("pacman.log.")
                .and_then(|suffix| suffix.parse::<u32>().ok())
            {
                rotated.push((index, entry.path()));
            }
        }

        // The highest suffix is the oldest generation.
        rotated.sort_by_key(|(index, _)| std::cmp::Reverse(*index));
        let mut logs: Vec<PathBuf> = rotated.into_iter().map(|(_, path)| path).collect();
        if let Some(active) = active {
            logs.push(active);
        }
        logs
    }

    pub fn plugins_dir(&self) -> PathBuf {
        self.home.join(".config/omarchy/plugins")
    }

    pub fn screentime(&self) -> PathBuf {
        self.home.join(".local/state/screentime.json")
    }

    pub fn agent_usage_dir(&self) -> PathBuf {
        self.home.join(".local/state/omarchy/agents/usage")
    }

    pub fn bash_history(&self) -> PathBuf {
        self.home.join(".bash_history")
    }

    pub fn zsh_history(&self) -> PathBuf {
        self.home.join(".zsh_history")
    }

    pub fn fish_history(&self) -> PathBuf {
        self.home.join(".local/share/fish/fish_history")
    }

    /// `$XDG_STATE_HOME`, or `~/.local/state` when unset.
    pub fn xdg_state_home(&self) -> PathBuf {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| self.home.join(".local/state"))
    }

    /// `$HISTFILE`, the override bash and zsh both honour.
    pub fn histfile(&self) -> Option<PathBuf> {
        let raw = std::env::var_os("HISTFILE")?;
        let path = PathBuf::from(raw);
        Some(if path.is_absolute() {
            path
        } else {
            self.home.join(path)
        })
    }

    pub fn bash_histories(&self) -> Vec<PathBuf> {
        vec![
            self.bash_history(),
            self.home.join(".local/state/bash/history"),
        ]
    }

    pub fn zsh_histories(&self) -> Vec<PathBuf> {
        vec![
            self.zsh_history(),
            self.home.join(".config/zsh/.zsh_history"),
            self.xdg_state_home().join("zsh/history"),
            self.home.join(".local/state/zsh/history"),
        ]
    }

    pub fn fish_histories(&self) -> Vec<PathBuf> {
        vec![
            self.fish_history(),
            self.home.join(".config/fish/fish_history"),
        ]
    }

    pub fn nu_histories(&self) -> Vec<PathBuf> {
        vec![
            self.home.join(".config/nushell/history.txt"),
            self.home.join(".local/share/nushell/history.txt"),
        ]
    }

    pub fn xbel(&self) -> PathBuf {
        self.home.join(".local/share/recently-used.xbel")
    }

    pub fn clipboard_history(&self) -> PathBuf {
        self.home
            .join(".local/state/omarchy/clipboard-history.json")
    }

    /// `cliphist`'s backing database, used when Omarchy's own clipboard store
    /// is not present.
    pub fn cliphist_db(&self) -> PathBuf {
        self.home.join(".cache/cliphist/db")
    }

    pub fn hypr_dir(&self) -> PathBuf {
        self.home.join(".config/hypr")
    }

    pub fn omarchy_config(&self) -> PathBuf {
        self.home.join(".config/omarchy")
    }

    pub fn theme_name(&self) -> PathBuf {
        self.home.join(".local/state/omarchy/current/theme.name")
    }

    pub fn themes_dir(&self) -> PathBuf {
        self.home.join(".config/omarchy/themes")
    }

    /// The pre-`your-omarchy` state directory. Only read once, to migrate the
    /// old flat focus log into the current store.
    pub fn state_dir(&self) -> PathBuf {
        self.home.join(".local/state/omarchy-wrapped")
    }

    /// Where Your Omarchy keeps daily rollups, events and meta.
    pub fn your_omarchy_state(&self) -> PathBuf {
        self.home.join(".local/state/your-omarchy")
    }

    pub fn your_omarchy_config(&self) -> PathBuf {
        self.home.join(".config/your-omarchy/config.toml")
    }

    /// The legacy flat event log, migrated into `events.jsonl` on first run.
    pub fn focus_log(&self) -> PathBuf {
        self.state_dir().join("focus.jsonl")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_rotated_pacman_logs_oldest_first() {
        let home = std::env::temp_dir().join(format!("wrapped-paths-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let log_dir = home.join("var/log");
        std::fs::create_dir_all(&log_dir).unwrap();
        for name in ["pacman.log", "pacman.log.1", "pacman.log.2", "pacman.log.3"] {
            std::fs::write(log_dir.join(name), "").unwrap();
        }

        let paths = Paths::at(&home);
        let names: Vec<String> = paths
            .pacman_logs()
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(
            names,
            vec!["pacman.log.3", "pacman.log.2", "pacman.log.1", "pacman.log"]
        );
        assert_eq!(paths.pacman_log(), log_dir.join("pacman.log"));
        let _ = std::fs::remove_dir_all(&home);
    }
}
