use chrono::{DateTime, FixedOffset, Local};

use crate::paths::Paths;
use crate::{
    agents, git, pacman, plugins, screentime, shell, system, tracked, Agents, Git, Pacman, Plugins,
    Screen, Shell, System,
};

/// Everything the slides can talk about, collected once at startup.
#[derive(Debug, Clone, Default)]
pub struct Wrapped {
    pub hostname: String,
    pub installed_at: Option<DateTime<FixedOffset>>,
    pub pacman: Pacman,
    pub plugins: Plugins,
    pub screen: Screen,
    pub agents: Agents,
    pub shell: Shell,
    pub system: System,
    pub git: Git,
    /// Focus time per app, from the interval log the tracker writes.
    pub apps: Vec<tracked::AppUsage>,
}

impl Wrapped {
    pub fn load(paths: &Paths) -> Self {
        Self {
            hostname: String::new(),
            installed_at: None,
            pacman: Pacman::default(),
            plugins: Plugins::default(),
            screen: Screen::default(),
            agents: Agents::default(),
            shell: Shell::default(),
            system: System::default(),
            git: Git::default(),
            apps: Vec::new(),
        }
        .fill(paths)
    }

    fn fill(mut self, paths: &Paths) -> Self {
        let log = std::fs::read_to_string(paths.pacman_log()).unwrap_or_default();
        self.pacman = pacman::parse(&log);
        self.installed_at = self.pacman.installed_at;
        self.plugins = plugins::collect(paths);
        self.screen = screentime::collect(paths);
        self.agents = agents::collect(paths);
        self.shell = shell::collect(paths);
        self.system = system::collect(paths);
        self.git = git::collect(paths);
        self.apps = tracked::collect(paths);
        self.hostname = self.system.hostname.clone();
        self
    }

    pub fn days_since_install(&self) -> Option<i64> {
        let installed = self.installed_at?.with_timezone(&Local).date_naive();
        Some((Local::now().date_naive() - installed).num_days())
    }

    pub fn tracked_minutes_total(&self) -> u32 {
        self.apps.iter().map(|a| a.seconds / 60).sum::<u64>() as u32
    }

    /// The personality the yearly deck and share cards agree on.
    pub fn archetype(&self) -> crate::archetype::ArchetypeProfile {
        crate::archetype::evaluate(&crate::archetype::Signals::from_wrapped(self))
    }
}
