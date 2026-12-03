use std::path::PathBuf;

use chrono::{DateTime, Datelike, FixedOffset, Local, NaiveDate};

use crate::paths::Paths;
use crate::store::{FlowSession, Store};
use crate::{
    agents, git, pacman, plugins, screentime, shell, summary, system, tracked, Agents, Git, Pacman,
    Plugins, Screen, Shell, System,
};

/// Everything the slides can talk about, collected once at startup.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Wrapped {
    pub hostname: String,
    /// The year this recap covers, if filtered. `None` means "all time".
    pub year: Option<i32>,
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
    /// First and last store days that actually contain focus time.
    pub focus_first_day: Option<NaiveDate>,
    pub focus_last_day: Option<NaiveDate>,
    /// Workspace name -> dwell seconds, biggest first.
    pub workspaces: Vec<(String, u64)>,
    /// (workspace, app that owned it, seconds in that app).
    pub workspace_roles: Vec<(String, String, u64)>,
    /// The longest unbroken focus session on record.
    pub longest_flow: Option<FlowSession>,
    pub media_seconds: u64,
    pub media_artists: Vec<(String, u64)>,
    pub media_titles: Vec<(String, u64)>,
    pub media_players: Vec<(String, u64)>,
    /// Clipboard entries observed since tracking began.
    pub clipboard_copies: u64,
}

impl Wrapped {
    pub fn load(paths: &Paths, year: Option<i32>) -> Self {
        // Try the cache first: if no input file changed, skip the expensive
        // collectors (git alone is ~5s on a real machine).
        if let Some(cached) = Self::load_cached(paths) {
            return cached;
        }

        let wrapped = Self {
            hostname: String::new(),
            year,
            installed_at: None,
            pacman: Pacman::default(),
            plugins: Plugins::default(),
            screen: Screen::default(),
            agents: Agents::default(),
            shell: Shell::default(),
            system: System::default(),
            git: Git::default(),
            apps: Vec::new(),
            focus_first_day: None,
            focus_last_day: None,
            workspaces: Vec::new(),
            workspace_roles: Vec::new(),
            longest_flow: None,
            media_seconds: 0,
            media_artists: Vec::new(),
            media_titles: Vec::new(),
            media_players: Vec::new(),
            clipboard_copies: 0,
        }
        .fill(paths);

        Self::save_cached(paths, &wrapped);
        wrapped
    }

    /// Load from cache if the inputs haven't changed.
    fn load_cached(paths: &Paths) -> Option<Self> {
        let cache_path = paths.home.join(".cache/your-omarchy/wrapped.json");
        let hash_path = paths.home.join(".cache/your-omarchy/wrapped.hash");
        let raw = std::fs::read_to_string(&cache_path).ok()?;
        let cached_hash = std::fs::read_to_string(&hash_path).ok()?;
        let current_hash = Self::input_hash(paths);
        if cached_hash.trim() != current_hash {
            return None;
        }
        serde_json::from_str(&raw).ok()
    }

    /// Save to cache.
    fn save_cached(paths: &Paths, wrapped: &Self) {
        let cache_dir = paths.home.join(".cache/your-omarchy");
        let _ = std::fs::create_dir_all(&cache_dir);
        if let Ok(raw) = serde_json::to_string(wrapped) {
            let _ = std::fs::write(cache_dir.join("wrapped.json"), raw);
            let _ = std::fs::write(cache_dir.join("wrapped.hash"), Self::input_hash(paths));
        }
    }

    /// Hash of all input file mtimes. If any file changes, the hash changes.
    fn input_hash(paths: &Paths) -> String {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        // A new build can change what a field means even when no input file
        // changed. Include the version so old caches never lie to a fresh app.
        env!("CARGO_PKG_VERSION").hash(&mut hasher);

        // Key files
        for path in [
            paths.pacman_log(),
            paths.screentime(),
            paths.bash_history(),
            paths.xbel(),
            paths.theme_name(),
            paths.hypr_dir().join("bindings.conf"),
            paths.clipboard_history(),
        ] {
            if let Ok(meta) = std::fs::metadata(&path) {
                if let Ok(t) = meta.modified() {
                    t.hash(&mut hasher);
                }
                meta.len().hash(&mut hasher);
            }
            path.hash(&mut hasher);
        }

        // Directories: hash their mtime
        for dir in [
            paths.plugins_dir(),
            paths.agent_usage_dir(),
            paths.hypr_dir(),
            paths.omarchy_config(),
            paths.your_omarchy_state().join("daily"),
        ] {
            if let Ok(meta) = std::fs::metadata(&dir) {
                if let Ok(t) = meta.modified() {
                    t.hash(&mut hasher);
                }
            }
        }

        // Git repos: hash the HEAD of each repo
        if let Ok(entries) = std::fs::read_dir(paths.home.join("Projects")) {
            for entry in entries.flatten() {
                let repo = entry.path();
                if repo.join(".git").exists() {
                    let head = repo.join(".git").join("HEAD");
                    if let Ok(meta) = std::fs::metadata(&head) {
                        if let Ok(t) = meta.modified() {
                            t.hash(&mut hasher);
                        }
                    }
                    // Also hash the refs
                    let refs = repo.join(".git").join("refs");
                    if let Ok(meta) = std::fs::metadata(&refs) {
                        if let Ok(t) = meta.modified() {
                            t.hash(&mut hasher);
                        }
                    }
                }
            }
        }

        format!("{}", hasher.finish())
    }

    fn fill(mut self, paths: &Paths) -> Self {
        self.pacman = pacman::parse_files(paths);
        if let Some(year) = self.year {
            self.pacman
                .per_day
                .retain(|day, _| chrono::Datelike::year(day) == year);
            self.pacman.installs = self.pacman.per_day.values().sum();
            self.pacman.busiest_day = self
                .pacman
                .per_day
                .iter()
                .max_by_key(|(_, count)| **count)
                .map(|(day, count)| (*day, *count));
        }
        // No usable log (or every generation rotated away): the filesystem still
        // remembers roughly when the disk was written.
        self.installed_at = self
            .pacman
            .installed_at
            .or_else(|| filesystem_installed_at(paths));
        self.plugins = plugins::collect(paths);
        if let Some(year) = self.year {
            self.plugins.all.retain(|p| {
                p.installed_at
                    .map(|at| at.with_timezone(&Local).year() == year)
                    .unwrap_or(false)
            });
            self.plugins.authored.retain(|p| {
                p.installed_at
                    .map(|at| at.with_timezone(&Local).year() == year)
                    .unwrap_or(false)
            });
        }
        self.agents = agents::collect(paths);
        self.shell = shell::collect(paths);
        self.system = system::collect(paths, self.installed_at);
        self.git = git::collect(
            paths,
            self.year,
            self.installed_at.map(|at| at.date_naive()),
        );

        let store = Store::at(paths.your_omarchy_state());
        let mut days = store.days();
        if let Some(year) = self.year {
            days.retain(|day| day.date.year() == year);
        }
        self.focus_first_day = days
            .iter()
            .filter(|day| !day.focus.is_empty())
            .map(|day| day.date)
            .min();
        self.focus_last_day = days
            .iter()
            .filter(|day| !day.focus.is_empty())
            .map(|day| day.date)
            .max();

        // `omasot` keeps roughly 30 days. The daily rollups keep the whole
        // install, so use them for dates the live file no longer has. Overlap
        // stays with the live file, which is the more precise copy.
        let mut screen_days = screentime::collect(paths).days;
        for day in &days {
            if !day.screen.iter().any(|minutes| *minutes > 0) {
                continue;
            }
            let entry = screen_days.entry(day.date).or_default();
            if entry.is_empty() {
                for (hour, minutes) in day.screen.iter().enumerate().take(24) {
                    if *minutes > 0 {
                        entry.insert(hour as u8, *minutes);
                    }
                }
            }
        }
        if let Some(year) = self.year {
            screen_days.retain(|day, _| day.year() == year);
        }
        self.screen = screentime::from_days(screen_days);

        // Daily rollups are kept forever; raw events are pruned after 90 days.
        // Use the durable copy whenever it exists so the yearly deck really does
        // describe the year.
        let daily_apps = summary::focus_apps(&days);
        self.apps = if daily_apps.is_empty() {
            tracked::collect(paths)
        } else {
            daily_apps
                .into_iter()
                .map(|(app, seconds)| tracked::AppUsage { app, seconds })
                .collect()
        };
        self.workspaces = summary::workspace_totals(&days);
        self.workspace_roles = summary::workspace_roles(&days);
        self.media_seconds = days.iter().map(|day| day.media_seconds).sum();
        self.media_artists = summary::media_artists(&days);
        self.media_titles = summary::media_titles(&days);
        self.media_players = summary::media_players(&days);
        self.clipboard_copies = days.iter().map(|day| day.clipboard_copies as u64).sum();
        self.longest_flow = summary::longest_flow(&days).or_else(|| store.longest_flow());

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
