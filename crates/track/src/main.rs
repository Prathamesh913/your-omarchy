//! Listens to Hyprland's event socket and turns it into two things: raw focus
//! intervals in `events.jsonl`, and today's rollup in `daily/<date>.json`.
//!
//! Event-driven beats polling: focus changes arrive the moment they happen, so an
//! interval is exact to the second instead of rounded to a five-second sample.

use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, NaiveDate, Timelike};
use your_omarchy_core::store::{load_config, Config, Day, Event, Store, MEASURED};
use your_omarchy_core::Paths;

const FLUSH: Duration = Duration::from_secs(15);
const IDLE_POLL: Duration = Duration::from_secs(5);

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

    let mut tracker = Tracker::new(store, config);
    loop {
        match socket_path() {
            Some(path) => match UnixStream::connect(&path) {
                Ok(stream) => {
                    eprintln!("your-omarchy-track: listening on {}", path.display());
                    tracker.run(stream);
                }
                Err(_) => thread::sleep(Duration::from_secs(3)),
            },
            None => thread::sleep(Duration::from_secs(3)),
        }
    }
}

struct Open {
    name: String,
    title: String,
    start: DateTime<Local>,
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
    last_idle_poll: Instant,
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
            workspace: None,
            idle: false,
            dirty: false,
            last_flush: Instant::now(),
            last_idle_poll: Instant::now(),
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
    }

    fn run(&mut self, stream: UnixStream) {
        let (tx, rx) = channel::<String>();
        thread::spawn(move || {
            for line in BufReader::new(stream).lines() {
                match line {
                    Ok(line) => {
                        if tx.send(line).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        loop {
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(line) => self.handle(&line),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.close_all();
                    self.flush();
                    return;
                }
            }

            self.tick();
        }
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
        let locked = matches!(class, "hyprlock" | "swaylock" | "gtklock");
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

        if self.last_idle_poll.elapsed() >= IDLE_POLL {
            self.last_idle_poll = Instant::now();
            let idle = session_idle();
            if idle && !self.idle {
                self.close_all();
            }
            self.idle = idle;
        }

        if !self.idle && self.focus.is_some() {
            let hour = now.hour() as usize;
            self.screen_seconds[hour.min(23)] += 1;
            self.dirty = true;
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

    fn flush(&mut self) {
        if !self.dirty {
            return;
        }
        self.apply_screen();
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
            let _ = self.store.append_event(&event);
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

fn socket_path() -> Option<std::path::PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let signature = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    let path = std::path::Path::new(&runtime)
        .join("hypr")
        .join(signature)
        .join(".socket2.sock");
    path.exists().then_some(path)
}

fn session_idle() -> bool {
    let Ok(session) = std::env::var("XDG_SESSION_ID") else {
        return false;
    };
    let output = std::process::Command::new("loginctl")
        .args([
            "show-session",
            &session,
            "-p",
            "IdleHint",
            "-p",
            "LockedHint",
        ])
        .output();
    let Ok(output) = output else {
        return false;
    };
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().any(|line| line.trim().ends_with("=yes"))
}
