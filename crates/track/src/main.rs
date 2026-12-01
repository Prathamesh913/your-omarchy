//! Listens to Hyprland's event socket and turns it into two things: raw focus
//! intervals in `events.jsonl`, and today's rollup in `daily/<date>.json`.
//!
//! Nothing is polled. Focus changes arrive on Hyprland's socket, idle changes
//! arrive as logind DBus signals, and playback changes arrive on the MPRIS
//! session bus. The loop only wakes for an event, a reconnect, or the periodic
//! flush.

mod clipboard;
mod hypr;
mod idle;
mod media;

use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, NaiveDate, Timelike};
use your_omarchy_core::store::{
    load_config, Config, Day, Event, Store, FLOW_GAP_MINUTES, MEASURED,
};
use your_omarchy_core::Paths;

const FLUSH: Duration = Duration::from_secs(15);

/// Everything that can wake the tracker loop.
enum Signal {
    Hypr(String),
    Idle(bool),
    Media(media::NowPlaying),
    /// New clipboard entries observed since the previous poll.
    Clipboard(u32),
    /// The Hyprland stream dropped; close any open intervals.
    HyprDown,
}

fn main() {
    let paths = Paths::discover();
    let store = Store::discover();
    if let Err(error) = store.ensure() {
        eprintln!("your-omarchy-track: cannot create store: {error}");
        std::process::exit(1);
    }

    let config = load_config(&paths.your_omarchy_config());
    let _ = store.prune_events(config.retention_days);
    eprintln!(
        "your-omarchy-track: {} (titles {})",
        store.root().display(),
        if config.store_titles { "on" } else { "off" }
    );

    let (tx, rx) = channel();
    hypr::watch(tx.clone());
    idle::watch(tx.clone());
    media::watch(tx.clone());
    clipboard::watch(paths.clone(), tx.clone());

    let mut tracker = Tracker::new(store, config);
    tracker.run(rx);
}

struct Open {
    name: String,
    title: String,
    start: DateTime<Local>,
}

/// The unbroken-focus session currently building. Sessions tolerate gaps under
/// `FLOW_GAP_MINUTES`, matching how the store derives them from events.
struct Flow {
    start: DateTime<Local>,
    end: DateTime<Local>,
    seconds: u64,
    apps: BTreeMap<String, u64>,
}

struct Tracker {
    store: Store,
    config: Config,
    day: Day,
    screen_seconds: [u64; 24],
    focus: Option<Open>,
    workspace: Option<Open>,
    idle: bool,
    dirty: bool,
    last_flush: Instant,
    now_playing: Option<media::NowPlaying>,
    media_seconds: u64,
    media_artists: BTreeMap<String, u64>,
    media_titles: BTreeMap<String, u64>,
    media_players: BTreeMap<String, u64>,
    clipboard_copies: u32,
    flow: Option<Flow>,
}

impl Tracker {
    fn new(store: Store, config: Config) -> Self {
        let date = Local::now().date_naive();
        let mut tracker = Self {
            store,
            config,
            day: Day::new(date),
            screen_seconds: [0; 24],
            focus: None,
            workspace: hypr::active_workspace().map(|name| Open {
                name,
                title: String::new(),
                start: Local::now(),
            }),
            idle: false,
            dirty: false,
            last_flush: Instant::now(),
            now_playing: None,
            media_seconds: 0,
            media_artists: BTreeMap::new(),
            media_titles: BTreeMap::new(),
            media_players: BTreeMap::new(),
            clipboard_copies: 0,
            flow: None,
        };
        tracker.load_day(date);
        tracker
    }

    fn load_day(&mut self, date: NaiveDate) {
        self.day = self.store.day(date).unwrap_or_else(|| Day::new(date));
        self.screen_seconds = [0; 24];
        for (hour, minutes) in self.day.screen.iter().enumerate().take(24) {
            self.screen_seconds[hour] = (*minutes as u64) * 60;
        }
        self.media_seconds = self.day.media_seconds;
        self.media_artists = self.day.media_artists.clone();
        self.media_titles = self.day.media_titles.clone();
        self.media_players = self.day.media_players.clone();
        self.clipboard_copies = self.day.clipboard_copies;
        // A session does not survive the day boundary in the rollup.
        self.flow = None;
    }

    fn run(&mut self, rx: Receiver<Signal>) {
        loop {
            // While idle there is nothing to accrue: block on the channel so the
            // daemon takes zero timer wakeups until logind says the user is back.
            let received = if self.idle {
                rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                rx.recv_timeout(Duration::from_secs(1))
            };

            match received {
                Ok(Signal::Hypr(line)) => self.handle(&line),
                Ok(Signal::Idle(idle)) => self.set_idle(idle),
                Ok(Signal::Media(now_playing)) => self.now_playing = Some(now_playing),
                Ok(Signal::Clipboard(copies)) => {
                    self.clipboard_copies = self.clipboard_copies.saturating_add(copies);
                    self.day.clipboard_copies = self.clipboard_copies;
                    self.dirty = true;
                }
                Ok(Signal::HyprDown) => self.close_all(),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.close_all();
                    return;
                }
            }

            if self.idle {
                self.flush();
            } else {
                self.tick();
            }
        }
    }

    fn set_idle(&mut self, idle: bool) {
        if idle && !self.idle {
            self.close_all();
        } else if !idle && self.idle {
            // Coming back from idle: reopen the workspace and window the user
            // returned to, since both were closed while locked.
            if self.workspace.is_none() {
                self.workspace = hypr::active_workspace().map(|name| Open {
                    name,
                    title: String::new(),
                    start: Local::now(),
                });
            }
            if self.focus.is_none() {
                if let Some((class, title)) = hypr::active_window() {
                    if !is_lock_class(&class) {
                        self.focus = Some(Open {
                            name: class,
                            title: if self.config.store_titles {
                                title
                            } else {
                                String::new()
                            },
                            start: Local::now(),
                        });
                    }
                }
            }
        }
        self.idle = idle;
    }

    fn handle(&mut self, line: &str) {
        let Some((event, data)) = line.split_once(">>") else {
            return;
        };
        let now = Local::now();

        match event {
            "activewindow" => {
                let (class, title) = data.split_once(',').unwrap_or((data, ""));
                self.switch_focus(class.trim(), title.trim(), now);
            }
            "workspace" => {
                // Split the open focus interval at the workspace boundary so the
                // new workspace gets credited with the work done on it.
                let previous = self.focus.take();
                if let Some(open) = previous {
                    let name = open.name.clone();
                    let title = open.title.clone();
                    self.record(open, now);
                    self.focus = Some(Open {
                        name,
                        title,
                        start: now,
                    });
                }
                self.close_workspace(now);
                self.workspace = Some(Open {
                    name: data.trim().to_string(),
                    title: String::new(),
                    start: now,
                });
            }
            "closewindow" | "movewindow" => {}
            _ => {}
        }
    }

    fn switch_focus(&mut self, class: &str, title: &str, now: DateTime<Local>) {
        let locked = is_lock_class(class);
        if class.is_empty() || locked {
            self.close_focus(now);
            if locked {
                self.close_workspace(now);
            }
            return;
        }
        if let Some(open) = &self.focus {
            if open.name == class {
                return;
            }
        }
        self.close_focus(now);
        self.focus = Some(Open {
            name: class.to_string(),
            title: if self.config.store_titles {
                title.to_string()
            } else {
                String::new()
            },
            start: now,
        });
    }

    fn tick(&mut self) {
        let now = Local::now();

        if now.date_naive() != self.day.date {
            self.close_all();
            self.flush();
            self.load_day(now.date_naive());
        }

        if !self.idle && self.focus.is_some() {
            let hour = now.hour() as usize;
            self.screen_seconds[hour.min(23)] += 1;
            self.dirty = true;
        }

        if !self.idle {
            if let Some(playing) = &self.now_playing {
                if playing.playing {
                    self.media_seconds += 1;
                    if !playing.artist.is_empty() {
                        *self
                            .media_artists
                            .entry(playing.artist.clone())
                            .or_default() += 1;
                    }
                    if !playing.title.is_empty() {
                        *self.media_titles.entry(playing.title.clone()).or_default() += 1;
                    }
                    if !playing.player.is_empty() {
                        *self
                            .media_players
                            .entry(playing.player.clone())
                            .or_default() += 1;
                    }
                    self.dirty = true;
                }
            }
        }

        if self.last_flush.elapsed() >= FLUSH {
            self.flush();
        }
    }

    fn apply_screen(&mut self) {
        if self.day.screen.len() < 24 {
            self.day.screen.resize(24, 0);
        }
        for hour in 0..24 {
            self.day.screen[hour] = (self.screen_seconds[hour] / 60) as u32;
        }
        if self.day.screen.iter().any(|minutes| *minutes > 0) {
            self.day.sources.insert("screen".into(), MEASURED.into());
        }
    }

    fn apply_media(&mut self) {
        self.day.media_seconds = self.media_seconds;
        self.day.media_artists = self.media_artists.clone();
        self.day.media_titles = self.media_titles.clone();
        self.day.media_players = self.media_players.clone();
        if self.media_seconds > 0 {
            self.day.sources.insert("media".into(), MEASURED.into());
        }
    }

    fn flush(&mut self) {
        if !self.dirty {
            return;
        }
        self.apply_screen();
        self.apply_media();
        if let Err(error) = self.store.save_day(&self.day) {
            eprintln!("your-omarchy-track: could not write day: {error}");
        }
        self.dirty = false;
        self.last_flush = Instant::now();
    }

    fn close_focus(&mut self, now: DateTime<Local>) {
        let Some(open) = self.focus.take() else {
            return;
        };
        self.record(open, now);
    }

    fn close_workspace(&mut self, now: DateTime<Local>) {
        let Some(open) = self.workspace.take() else {
            return;
        };
        if open.name.is_empty() {
            return;
        }
        let event = Event {
            kind: "workspace".into(),
            start: open.start.fixed_offset(),
            end: now.fixed_offset(),
            name: open.name.clone(),
            title: String::new(),
        };
        let seconds = event.seconds();
        if seconds >= 1 {
            self.day.add_workspace(&open.name, seconds as u64);
            let _ = self.store.append_event(&event);
            self.dirty = true;
        }
    }

    fn record(&mut self, open: Open, now: DateTime<Local>) {
        let event = Event {
            kind: "focus".into(),
            start: open.start.fixed_offset(),
            end: now.fixed_offset(),
            name: open.name.clone(),
            title: open.title,
        };
        let seconds = event.seconds();
        if seconds >= 1 {
            self.day.add_focus(&open.name, seconds as u64);
            self.track_flow(&open.name, open.start, now, seconds as u64);
            if let Some(workspace) = &self.workspace {
                self.day
                    .add_workspace_focus(&workspace.name, &open.name, seconds as u64);
            }
            let _ = self.store.append_event(&event);
            self.dirty = true;
        }
    }

    fn track_flow(
        &mut self,
        app: &str,
        start: DateTime<Local>,
        end: DateTime<Local>,
        seconds: u64,
    ) {
        let continues = self
            .flow
            .as_ref()
            .map(|flow| (start - flow.end).num_minutes() < FLOW_GAP_MINUTES)
            .unwrap_or(false);

        if continues {
            if let Some(flow) = self.flow.as_mut() {
                flow.end = end;
                flow.seconds += seconds;
                *flow.apps.entry(app.to_string()).or_default() += seconds;
            }
        } else {
            let mut apps = BTreeMap::new();
            apps.insert(app.to_string(), seconds);
            self.flow = Some(Flow {
                start,
                end,
                seconds,
                apps,
            });
        }

        let Some(flow) = &self.flow else {
            return;
        };
        if flow.seconds > self.day.longest_flow_seconds {
            self.day.longest_flow_seconds = flow.seconds;
            self.day.longest_flow_app = flow
                .apps
                .iter()
                .max_by_key(|(_, seconds)| **seconds)
                .map(|(app, _)| app.clone())
                .unwrap_or_default();
            self.day.longest_flow_start = Some(flow.start.fixed_offset());
            self.day.sources.insert("flow".into(), MEASURED.into());
            self.dirty = true;
        }
    }

    fn close_all(&mut self) {
        let now = Local::now();
        self.close_focus(now);
        self.close_workspace(now);
        self.flush();
    }
}

fn is_lock_class(class: &str) -> bool {
    matches!(class, "hyprlock" | "swaylock" | "gtklock")
}
