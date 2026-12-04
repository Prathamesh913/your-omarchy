//! First-run setup: say what this is, ask what may be recorded, rebuild history,
//! then open the deck that has the most to say.

use std::process::Command;

use gpui::prelude::*;
use gpui::{
    div, px, AnyElement, Context, FocusHandle, KeyDownEvent, MouseButton, Render, Rgba, Window,
};

use your_omarchy_core::store::{load_config, save_config, Config, Store};
use your_omarchy_core::{backfill, git, plugins, screentime, summary, Paths, Wrapped};

use crate::export;
use crate::slides;
use crate::theme::Palette;
use crate::view::{self, Deck};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Welcome,
    Consent,
    Projects,
    History,
    Ready,
}

pub struct Onboarding {
    paths: Paths,
    palette: Palette,
    step: Step,
    config: Config,
    tracking: bool,
    titles: bool,
    notice: bool,
    /// Existing roots and their repository counts.
    project_roots: Vec<(String, usize)>,
    /// What is being typed into "add another folder".
    path_input: String,
    path_error: Option<String>,
    sources: Vec<(String, String)>,
    report: Option<backfill::Report>,
    error: Option<String>,
    focus: FocusHandle,
}

impl Onboarding {
    pub fn new(paths: Paths, palette: Palette, cx: &mut Context<Self>) -> Self {
        let store = Store::discover();
        let config = load_config(&paths.your_omarchy_config());
        // First run opts in by default; `setup` reflects what is actually running.
        let tracking = if store.onboarded() {
            tracker_active()
        } else {
            true
        };
        Self {
            project_roots: git::detected_roots(&paths),
            path_input: String::new(),
            path_error: None,
            sources: detect_sources(&paths, &store),
            paths,
            palette,
            step: Step::Welcome,
            titles: config.store_titles,
            notice: config.weekly_notice,
            config,
            tracking,
            report: None,
            error: None,
            focus: cx.focus_handle(),
        }
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.step == Step::Projects {
            match event.keystroke.key.as_str() {
                "escape" => {
                    let _ = Store::discover().set_onboarded(true);
                    window.remove_window();
                }
                "enter" => self.project_enter(window, cx),
                "right" | "down" => self.advance(window, cx),
                "backspace" => {
                    self.path_input.pop();
                    self.path_error = None;
                    cx.notify();
                }
                "space" => {
                    self.path_input.push(' ');
                    cx.notify();
                }
                _ => {
                    let blocked = event.keystroke.modifiers.control
                        || event.keystroke.modifiers.alt
                        || event.keystroke.modifiers.platform;
                    if blocked {
                        return;
                    }
                    let typed = event
                        .keystroke
                        .key_char
                        .clone()
                        .unwrap_or_else(|| event.keystroke.key.clone());
                    if typed.chars().count() == 1 {
                        self.path_input.push_str(&typed);
                        self.path_error = None;
                        cx.notify();
                    }
                }
            }
            return;
        }

        match event.keystroke.key.as_str() {
            "enter" | "space" | "right" | "down" => self.advance(window, cx),
            "1" if self.step == Step::Consent => {
                self.tracking = !self.tracking;
                cx.notify();
            }
            "2" if self.step == Step::Consent => {
                if self.tracking {
                    self.titles = !self.titles;
                }
                cx.notify();
            }
            "3" if self.step == Step::Consent => {
                self.notice = !self.notice;
                cx.notify();
            }
            "b" if self.step == Step::History && self.report.is_none() => {
                self.run_backfill(cx);
            }
            "y" if self.step == Step::Ready => self.finish(window, cx, Target::Year),
            "escape" => {
                let _ = Store::discover().set_onboarded(true);
                window.remove_window();
            }
            _ => {}
        }
    }

    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.step {
            Step::Welcome => {
                self.step = Step::Consent;
                cx.notify();
            }
            Step::Consent => {
                self.persist();
                self.step = Step::Projects;
                cx.notify();
            }
            Step::Projects => {
                self.step = Step::History;
                cx.notify();
            }
            Step::History => {
                self.step = Step::Ready;
                cx.notify();
            }
            Step::Ready => self.finish(window, cx, Target::Period),
        }
    }

    /// Enter on an empty field continues; Enter with a path adds it and rescans.
    fn project_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.path_input.trim().is_empty() {
            self.advance(window, cx);
            return;
        }

        match crate::access::save_project_dir(&self.paths, &self.path_input) {
            Ok(_) => {
                self.project_roots = git::detected_roots(&self.paths);
                self.path_input.clear();
                self.path_error = None;
            }
            Err(error) => self.path_error = Some(error),
        }
        cx.notify();
    }

    fn persist(&mut self) {
        self.config.store_titles = self.titles;
        self.config.weekly_notice = self.notice;
        if let Err(error) = save_config(&self.paths.your_omarchy_config(), &self.config) {
            self.error = Some(format!("could not write config: {error}"));
            return;
        }

        if self.tracking {
            match Command::new("systemctl")
                .args(["--user", "enable", "--now", "your-omarchy-track"])
                .output()
            {
                Ok(output) if output.status.success() => self.error = None,
                Ok(output) => {
                    let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
                    self.error = Some(format!(
                        "could not start the tracker ({message}). Run ./install.sh, then \
                         `systemctl --user enable --now your-omarchy-track`."
                    ));
                }
                Err(error) => {
                    self.error = Some(format!(
                        "could not run systemctl ({error}). Enable your-omarchy-track manually."
                    ));
                }
            }
        } else {
            let _ = Command::new("systemctl")
                .args(["--user", "disable", "--now", "your-omarchy-track"])
                .output();
        }

        let timer_action = if self.notice { "enable" } else { "disable" };
        let _ = Command::new("systemctl")
            .args(["--user", timer_action, "--now", "your-omarchy-weekly.timer"])
            .output();
    }

    fn run_backfill(&mut self, cx: &mut Context<Self>) {
        let store = Store::discover();
        self.report = Some(backfill::run(&self.paths, &store));
        self.sources = detect_sources(&self.paths, &store);
        cx.notify();
    }

    fn finish(&mut self, window: &mut Window, cx: &mut Context<Self>, target: Target) {
        let _ = Store::discover().set_onboarded(true);

        let who = slides::user_name_for(&self.paths);
        let (slides, badge, studio) = match target {
            Target::Period => {
                let period = slides::best_period(&self.paths);
                let store = Store::at(self.paths.your_omarchy_state());
                let summary = summary::load(&store, period);
                (
                    slides::build_period(&self.paths, period, &who),
                    slides::period_badge(&self.paths, period),
                    Some(export::bundle_period(&summary, &self.palette, &who)),
                )
            }
            Target::Year => {
                let wrapped = Wrapped::load(&self.paths, None);
                (
                    slides::build(&wrapped, &self.paths),
                    None,
                    Some(export::bundle_year(&wrapped, &self.palette, &who)),
                )
            }
        };

        let palette = self.palette.clone();
        let paths = self.paths.clone();
        cx.defer_in(window, move |_this, window, cx| {
            let deck = window.replace_root(cx, |_window, cx| {
                Deck::new(slides, palette, 0, badge, studio, paths, false, cx)
            });
            let focus = deck.read(cx).focus_handle();
            window.focus(&focus);
        });
    }
}

enum Target {
    Period,
    Year,
}

impl Render for Onboarding {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette.clone();
        let accent = palette.accent();
        let body = self.body(&palette, cx);
        let step_number = match self.step {
            Step::Welcome => 1,
            Step::Consent => 2,
            Step::Projects => 3,
            Step::History => 4,
            Step::Ready => 5,
        };

        div()
            .id("onboarding")
            .size_full()
            .bg(palette.background())
            .text_color(palette.foreground())
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, window, cx| this.key(event, window, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .px(px(96.))
                    .pt(px(64.))
                    .pb(px(48.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .pb(px(24.))
                            .border_b_1()
                            .border_color(palette.surface())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(14.))
                                    .child(div().w(px(10.)).h(px(10.)).rounded_full().bg(accent))
                                    .child(view::mono("YOUR OMARCHY · SETUP", 14.0, accent, 0.09)),
                            )
                            .child(view::mono(
                                &format!("{step_number} / 5"),
                                13.0,
                                palette.muted(),
                                0.02,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_grow()
                            .justify_center()
                            .child(body),
                    )
                    .child(self.footer(&palette)),
            )
    }
}

impl Onboarding {
    fn footer(&self, palette: &Palette) -> AnyElement {
        let hint = match self.step {
            Step::Welcome => "enter continues · esc skips setup",
            Step::Consent => "1 · focus    2 · titles    3 · weekly reminder    enter continues",
            Step::Projects => "type a folder · enter adds · enter again continues",
            Step::History => "b rebuilds history · enter continues",
            Step::Ready => "enter opens your recap · y opens the year · esc closes",
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .pt(px(24.))
            .child(view::mono(hint, 12.0, palette.muted(), 0.1))
            .child(view::mono(
                "nothing leaves this machine",
                11.0,
                palette.muted(),
                0.0,
            ))
            .into_any_element()
    }

    fn body(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let accent = palette.accent();
        let soft = palette.muted();

        match self.step {
            Step::Welcome => {
                let mut rows = view::column(px(10.));
                for (label, value) in &self.sources {
                    rows = rows.child(view::stat_line(label, value, palette));
                }
                view::column(px(18.))
                    .child(view::display("Your Omarchy", 92.0, palette.foreground()))
                    .child(view::body(
                        "Recaps of what you installed, used and made — weekly, monthly, and a yearly \
                         Wrapped. It reads files your machine already has.",
                        24.0,
                        soft,
                    ))
                    .child(div().pt(px(12.)).child(rows))
                    .into_any_element()
            }

            Step::Consent => {
                let tracking = self.toggle(
                    "Focus tracking",
                    "Which window has focus, for how long. Uses Hyprland's event socket.",
                    self.tracking,
                    1,
                    palette,
                    cx,
                );
                let titles = self.toggle(
                    "Window titles",
                    "Store the title as well as the app. Off by default: titles leak URLs and file names.",
                    self.titles && self.tracking,
                    2,
                    palette,
                    cx,
                );
                let notice = self.toggle(
                    "Weekly reminder",
                    "A Monday notification when last week's recap is ready.",
                    self.notice,
                    3,
                    palette,
                    cx,
                );
                let mut block = view::column(px(20.))
                    .child(view::display("What gets recorded", 76.0, palette.foreground()))
                    .child(view::body(
                        "Daily rollups live in ~/.local/state/your-omarchy and are kept forever. Raw \
                         events are pruned after the retention window.",
                        22.0,
                        soft,
                    ))
                    .child(tracking)
                    .child(titles)
                    .child(notice);
                if let Some(error) = &self.error {
                    block = block.child(view::body(error, 16.0, palette.hue(5)));
                }
                block.into_any_element()
            }

            Step::Projects => {
                let mut roots = view::column(px(6.));
                for (path, count) in &self.project_roots {
                    let detail = if *count == 1 {
                        "1 repository".to_string()
                    } else {
                        format!("{count} repositories")
                    };
                    roots = roots.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w(px(720.))
                            .pb(px(8.))
                            .border_b_1()
                            .border_color(palette.surface())
                            .child(view::mono(path, 15.0, palette.foreground(), 0.0))
                            .child(view::mono(&detail, 12.0, soft, 0.0)),
                    );
                }

                let typed = if self.path_input.is_empty() {
                    view::mono("~/code, /mnt/work/… ▌", 15.0, soft, 0.0)
                } else {
                    view::mono(
                        &format!("{}▌", self.path_input),
                        15.0,
                        palette.foreground(),
                        0.0,
                    )
                };

                let mut block = view::column(px(18.))
                    .child(view::display(
                        "Where's your code?",
                        72.0,
                        palette.foreground(),
                    ))
                    .child(view::body(
                        "These folders are scanned for git repositories. Add anything else — a \
                         second drive, a client folder, a monorepo root. Nothing is uploaded.",
                        22.0,
                        soft,
                    ))
                    .child(roots)
                    .child(
                        div()
                            .w(px(720.))
                            .px(px(16.))
                            .py(px(12.))
                            .rounded(px(9.))
                            .border_1()
                            .border_color(palette.surface())
                            .bg(palette.surface())
                            .child(typed),
                    );

                if let Some(error) = &self.path_error {
                    block = block.child(view::body(error, 14.0, palette.hue(5)));
                }

                block.into_any_element()
            }

            Step::History => {
                let mut block = view::column(px(20.))
                    .child(view::display("Rebuild your history", 76.0, palette.foreground()))
                    .child(view::body(
                        "Your machine already remembers. Pacman's log, git commits, screen-time \
                         buckets and plugin install dates can be folded into daily files, tagged as \
                         backfilled.",
                        22.0,
                        soft,
                    ));

                if let Some(report) = &self.report {
                    if report.days_written == 0 {
                        block = block.child(view::mono(
                            "Nothing new — every day is already covered.",
                            24.0,
                            accent,
                            0.0,
                        ));
                    } else {
                        let sources = report
                            .sources
                            .iter()
                            .map(|(source, days)| format!("{source} {days}d"))
                            .collect::<Vec<_>>()
                            .join("  ·  ");
                        block = block
                            .child(view::mono(
                                &format!(
                                    "{} days reconstructed · {} → {}",
                                    report.days_written,
                                    report
                                        .first
                                        .map(|date| date.format("%Y-%m-%d").to_string())
                                        .unwrap_or_default(),
                                    report
                                        .last
                                        .map(|date| date.format("%Y-%m-%d").to_string())
                                        .unwrap_or_default()
                                ),
                                28.0,
                                accent,
                                0.0,
                            ))
                            .child(view::mono(&sources, 13.0, soft, 0.0));
                    }
                }

                if let Some(error) = &self.error {
                    block = block.child(view::body(error, 16.0, palette.hue(5)));
                }

                if self.report.is_none() {
                    block = block.child(
                        div()
                            .w(px(300.))
                            .py(px(14.))
                            .rounded(px(10.))
                            .bg(palette.surface())
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _event, _window, cx| this.run_backfill(cx)),
                            )
                            .child(view::mono("Rebuild history  (b)", 14.0, accent, 0.0)),
                    );
                }
                block.into_any_element()
            }

            Step::Ready => {
                let period = slides::best_period(&self.paths);
                let badge = slides::period_badge(&self.paths, period)
                    .unwrap_or_else(|| "no data yet".into());
                let noun = period.noun();

                let open = self
                    .action_button(
                        format!("Open my {noun}"),
                        accent,
                        palette.background(),
                        palette,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _event, window, cx| {
                            this.finish(window, cx, Target::Period)
                        }),
                    );
                let yearly = self
                    .action_button(
                        "Open the yearly recap".into(),
                        palette.surface(),
                        palette.foreground(),
                        palette,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _event, window, cx| {
                            this.finish(window, cx, Target::Year)
                        }),
                    );

                view::column(px(20.))
                    .child(view::display("You're set.", 96.0, palette.foreground()))
                    .child(view::body(
                        &format!(
                            "{} · {}. Nothing leaves this machine, and the tracker only writes \
                             while you work.",
                            period.label(),
                            badge
                        ),
                        22.0,
                        soft,
                    ))
                    .child(view::mono(
                        "Press s in the deck any time to change these permissions or replay a recap.",
                        11.0,
                        soft,
                        0.05,
                    ))
                    .child(
                        div()
                            .flex()
                            .gap(px(16.))
                            .pt(px(10.))
                            .child(open)
                            .child(yearly),
                    )
                    .children(
                        self.error
                            .as_ref()
                            .map(|error| view::body(error, 14.0, palette.hue(5))),
                    )
                    .into_any_element()
            }
        }
    }

    fn toggle(
        &self,
        title: &str,
        description: &str,
        on: bool,
        index: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let dot = if on { palette.hue(2) } else { palette.muted() };
        let label = if on { "ON" } else { "OFF" };
        div()
            .flex()
            .items_center()
            .justify_between()
            .w(px(760.))
            .p(px(18.))
            .rounded(px(10.))
            .bg(palette.surface())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _event, _window, cx| {
                    match index {
                        1 => this.tracking = !this.tracking,
                        2 => {
                            if this.tracking {
                                this.titles = !this.titles;
                            }
                        }
                        _ => this.notice = !this.notice,
                    }
                    cx.notify();
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(view::display(title, 24.0, palette.foreground()))
                    .child(view::body(description, 15.0, palette.muted())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().w(px(8.)).h(px(8.)).rounded_full().bg(dot))
                    .child(view::mono(label, 13.0, dot, 0.0)),
            )
            .into_any_element()
    }

    fn action_button(
        &self,
        label: String,
        background: Rgba,
        foreground: Rgba,
        _palette: &Palette,
    ) -> gpui::Div {
        div()
            .px(px(22.))
            .py(px(12.))
            .rounded(px(9.))
            .bg(background)
            .child(view::mono(&label, 14.0, foreground, 0.0))
    }
}

fn detect_sources(paths: &Paths, store: &Store) -> Vec<(String, String)> {
    let pacman = your_omarchy_core::pacman::parse_files(paths);
    let screen = screentime::collect(paths);
    let plugins = plugins::collect(paths);
    let repos = count_repos(paths);

    vec![
        ("Omarchy".into(), omarchy_version()),
        (
            "pacman log".into(),
            format!("{} installs, {} upgrades", pacman.installs, pacman.upgrades),
        ),
        ("git projects".into(), format!("{repos} repositories")),
        (
            "screen time".into(),
            format!("{} days of data", screen.days_tracked),
        ),
        ("plugins".into(), format!("{} installed", plugins.all.len())),
        (
            "store".into(),
            format!("{} days recorded", store.dates().len()),
        ),
    ]
}

fn count_repos(paths: &Paths) -> usize {
    let roots = your_omarchy_core::git::project_roots(paths);
    your_omarchy_core::git::find_repositories(&roots).len()
}

fn omarchy_version() -> String {
    Command::new("omarchy")
        .arg("version")
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|version| !version.is_empty())
        .unwrap_or_else(|| "not found".into())
}

fn tracker_active() -> bool {
    Command::new("systemctl")
        .args(["--user", "is-active", "your-omarchy-track"])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim() == "active")
        .unwrap_or(false)
}
