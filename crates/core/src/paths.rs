use std::path::{Path, PathBuf};

/// Every file the collectors care about, rooted at a HOME so tests can point at fixtures.
#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
}

impl Paths {
    pub fn discover() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        Self { home }
    }

    pub fn at(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into() }
    }

    pub fn pacman_log(&self) -> PathBuf {
        if self.home == Path::new("/") {
            return PathBuf::from("/var/log/pacman.log");
        }
        // Fixture trees keep a pacman.log at the root.
        let rooted = self.home.join("var/log/pacman.log");
        if rooted.exists() {
            return rooted;
        }
        PathBuf::from("/var/log/pacman.log")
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

    pub fn xbel(&self) -> PathBuf {
        self.home.join(".local/share/recently-used.xbel")
    }

    pub fn clipboard_history(&self) -> PathBuf {
        self.home
            .join(".local/state/omarchy/clipboard-history.json")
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

    pub fn focus_log(&self) -> PathBuf {
        self.state_dir().join("focus.jsonl")
    }
}
