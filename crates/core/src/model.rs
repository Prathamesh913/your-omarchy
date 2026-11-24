use std::path::PathBuf;

use chrono::{DateTime, FixedOffset, Local};

use crate::paths::Paths;
use crate::store::{FlowSession, Store};
use crate::{
    agents, git, pacman, plugins, screentime, shell, summary, system, tracked, Agents, Git, Pacman,
    Plugins, Screen, Shell, System,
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
    /// Workspace name -> dwell seconds, biggest first.
    pub workspaces: Vec<(String, u64)>,
    /// (workspace, app that owned it, seconds in that app).
    pub workspace_roles: Vec<(String, String, u64)>,
    /// The longest unbroken focus session on record.
    pub longest_flow: Option<FlowSession>,
    pub media_seconds: u64,
    pub media_artists: Vec<(String, u64)>,
    pub media_titles: Vec<(String, u64)>,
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
            workspaces: Vec::new(),
            workspace_roles: Vec::new(),
            longest_flow: None,
            media_seconds: 0,
            media_artists: Vec::new(),
            media_titles: Vec::new(),
        }
        .fill(paths)
    }

    fn fill(mut self, paths: &Paths) -> Self {
        self.pacman = pacman::parse_files(paths);
        // No usable log (or every generation rotated away): the filesystem still
        // remembers roughly when the disk was written.
        self.installed_at = self
            .pacman
            .installed_at
            .or_else(|| filesystem_installed_at(paths));
        self.plugins = plugins::collect(paths);
        self.screen = screentime::collect(paths);
        self.agents = agents::collect(paths);
        self.shell = shell::collect(paths);
        self.system = system::collect(paths);
        self.git = git::collect(paths);
        self.apps = tracked::collect(paths);

        let store = Store::at(paths.your_omarchy_state());
        let days = store.days();
        self.workspaces = summary::workspace_totals(&days);
        self.workspace_roles = summary::workspace_roles(&days);
        self.media_seconds = days.iter().map(|day| day.media_seconds).sum();
        self.media_artists = summary::media_artists(&days);
        self.media_titles = summary::media_titles(&days);
        self.longest_flow = store.longest_flow();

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

/// Birth time of the root filesystem, or `/var/log` when the filesystem refuses
/// to report one. Not every filesystem supports birth times, hence the chain.
fn filesystem_installed_at(paths: &Paths) -> Option<DateTime<FixedOffset>> {
    [
        PathBuf::from("/"),
        PathBuf::from("/var/log"),
        paths.home.clone(),
    ]
    .into_iter()
    .find_map(|path| {
        std::fs::metadata(path)
            .and_then(|meta| meta.created())
            .ok()
            .map(|created| DateTime::<Local>::from(created).fixed_offset())
    })
}
