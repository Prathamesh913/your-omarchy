use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{Datelike, Duration as ChronoDuration};
use gpui::prelude::*;
use gpui::{
    div, linear_color_stop, linear_gradient, px, Animation, AnimationExt as _, AnyElement, Context,
    FocusHandle, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent, Render, Rgba, Task, Window,
};

use crate::access;
use crate::export::{self, Format, ShareBundle};
use crate::slides::{self, HeatmapDay, Slide};
use crate::theme::Palette;
use your_omarchy_core::text::{full_date, hour_label, span_minutes, span_seconds, thousands};
use your_omarchy_core::{Paths, Period, Wrapped};

const DISPLAY: &str = "iA Writer Quattro S";
const MONO: &str = "JetBrainsMono Nerd Font";

/// One segment of the story bar fills over this long, then the deck advances.
const AUTOPLAY_SECONDS: f32 = 6.0;
/// The ticker redraws the filling segment at this cadence.
const TICK_MILLIS: u64 = 50;

/// A tiny two-tone grain tile. It is embedded so the binary is self-contained;
/// the first launch writes it into the same cache as the wrapped snapshot.
const GRAIN: &[u8] = include_bytes!("../../../assets/grain.png");

fn ensure_grain(paths: &Paths) -> PathBuf {
    let path = paths.home.join(".cache/your-omarchy/grain.png");
    if std::fs::read(&path).ok().as_deref() == Some(GRAIN) {
        return path;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, GRAIN);
    path
}

#[derive(Clone, Copy, Default, PartialEq)]
struct HoverState {
    /// (column, hour) of the heatmap cell under the pointer.
    heatmap: Option<(usize, usize)>,
    /// Index of the spine event under the pointer.
    spine: Option<usize>,
}

#[derive(Clone, Copy)]
enum Replay {
    Year,
    Week,
}

struct SettingsState {
    access: access::Access,
    week: Period,
    message: Option<String>,
    failed: bool,
    /// Editing the "add a folder" field.
    editing: bool,
    input: String,
    error: Option<String>,
}

pub struct Deck {
    slides: Vec<Slide>,
    index: usize,
    palette: Palette,
    focus: FocusHandle,
    paths: Paths,
    settings: Option<SettingsState>,
    badge: Option<String>,
    inspector: bool,
    no_animate: bool,
    overview: bool,
    studio: Option<ShareBundle>,
    format: Format,
    status: Option<String>,
    autoplay: bool,
    /// How much of the current segment has filled, 0.0..=1.0.
    progress: f32,
    /// A held space bar pauses without losing the autoplay setting.
    space_held: bool,
    hover: HoverState,
    grain: PathBuf,
    ticker: Option<Task<()>>,
    /// Bumped whenever the ticker is replaced, so the old loop stops itself.
    generation: u64,
}

impl Deck {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        slides: Vec<Slide>,
        palette: Palette,
        start: usize,
        badge: Option<String>,
        studio: Option<ShareBundle>,
        paths: Paths,
        no_animate: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let index = start.min(slides.len().saturating_sub(1));
        let grain = ensure_grain(&paths);
        let mut deck = Self {
            slides,
            index,
            palette,
            focus: cx.focus_handle(),
            paths,
            settings: None,
            inspector: false,
            badge,
            no_animate,
            overview: false,
            studio,
            format: Format::Banner,
            status: None,
            autoplay: true,
            progress: 0.0,
            space_held: false,
            hover: HoverState::default(),
            grain,
            ticker: None,
            generation: 0,
        };
        deck.restart_ticker(cx);
        deck
    }

    /// Opens the window before the collectors finish, then fills in the deck.
    pub fn loading(
        palette: Palette,
        paths: Paths,
        no_animate: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let grain = ensure_grain(&paths);
        Self {
            slides: Vec::new(),
            index: 0,
            palette,
            focus: cx.focus_handle(),
            paths,
            settings: None,
            inspector: false,
            badge: None,
            no_animate,
            overview: false,
            studio: None,
            format: Format::Banner,
            status: None,
            autoplay: true,
            progress: 0.0,
            space_held: false,
            hover: HoverState::default(),
            grain,
            ticker: None,
            generation: 0,
        }
    }

    pub fn disable_animation(&mut self) {
        self.no_animate = true;
    }

    pub fn set_slides(
        &mut self,
        slides: Vec<Slide>,
        badge: Option<String>,
        studio: Option<ShareBundle>,
        start: usize,
        cx: &mut Context<Self>,
    ) {
        self.index = start.min(slides.len().saturating_sub(1));
        self.slides = slides;
        self.badge = badge;
        self.studio = studio;
        self.overview = false;
        self.status = None;
        self.progress = 0.0;
        self.hover = HoverState::default();
        if self.autoplay {
            self.restart_ticker(cx);
        }
        cx.notify();
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    fn next(&mut self, cx: &mut Context<Self>) {
        if self.index + 1 < self.slides.len() {
            self.index += 1;
            self.arrived(cx);
        }
    }

    fn prev(&mut self, cx: &mut Context<Self>) {
        if self.index > 0 {
            self.index -= 1;
            self.arrived(cx);
        }
    }

    fn jump(&mut self, index: usize, cx: &mut Context<Self>) {
        self.index = index.min(self.slides.len().saturating_sub(1));
        self.arrived(cx);
    }

    fn arrived(&mut self, cx: &mut Context<Self>) {
        self.progress = 0.0;
        self.hover = HoverState::default();
        cx.notify();
    }

    pub fn toggle_autoplay(&mut self, cx: &mut Context<Self>) {
        self.autoplay = !self.autoplay;
        if self.autoplay {
            if self.index + 1 == self.slides.len() {
                self.index = 0;
                self.progress = 0.0;
                self.hover = HoverState::default();
            }
            self.restart_ticker(cx);
        } else {
            self.stop_ticker();
        }
        cx.notify();
    }

    fn pause_with_space(&mut self, cx: &mut Context<Self>) {
        if self.autoplay && !self.space_held {
            self.space_held = true;
            self.stop_ticker();
            cx.notify();
        }
    }

    fn release_space(&mut self, cx: &mut Context<Self>) {
        if self.space_held {
            self.space_held = false;
            self.restart_ticker(cx);
            cx.notify();
        }
    }

    fn first(&mut self, cx: &mut Context<Self>) {
        if self.index != 0 {
            self.jump(0, cx);
        }
    }

    fn last(&mut self, cx: &mut Context<Self>) {
        let last = self.slides.len().saturating_sub(1);
        if !self.slides.is_empty() && self.index != last {
            self.jump(last, cx);
        }
    }

    fn jump_to(&mut self, index: usize, cx: &mut Context<Self>) {
        self.overview = false;
        self.jump(index, cx);
    }

    fn set_heatmap_hover(&mut self, cell: (usize, usize), hovered: bool, cx: &mut Context<Self>) {
        let next = if hovered {
            Some(cell)
        } else if self.hover.heatmap == Some(cell) {
            None
        } else {
            self.hover.heatmap
        };
        if next != self.hover.heatmap {
            self.hover.heatmap = next;
            cx.notify();
        }
    }

    fn set_spine_hover(&mut self, event: usize, hovered: bool, cx: &mut Context<Self>) {
        let next = if hovered {
            Some(event)
        } else if self.hover.spine == Some(event) {
            None
        } else {
            self.hover.spine
        };
        if next != self.hover.spine {
            self.hover.spine = next;
            cx.notify();
        }
    }

    fn toggle_overview(&mut self, cx: &mut Context<Self>) {
        if self.slides.is_empty() {
            return;
        }
        self.overview = !self.overview;
        cx.notify();
    }

    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.overview = false;
        self.settings = Some(SettingsState {
            access: access::Access::read(&self.paths),
            week: slides::latest_week_period(&self.paths),
            message: None,
            failed: false,
            editing: false,
            input: String::new(),
            error: None,
        });
        self.stop_ticker();
        cx.notify();
    }

    fn close_settings(&mut self, cx: &mut Context<Self>) {
        if self.settings.take().is_some() && self.autoplay {
            self.restart_ticker(cx);
        }
        cx.notify();
    }

    fn start_root_edit(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            state.editing = true;
            state.input.clear();
            state.error = None;
        }
        cx.notify();
    }

    fn add_code_root(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_mut() else {
            return;
        };
        match access::save_project_dir(&self.paths, &state.input) {
            Ok(path) => {
                state.message = Some(format!("Added {path}. New repositories show up next time."));
                state.failed = false;
                state.editing = false;
                state.input.clear();
                state.error = None;
                state.access = access::Access::read(&self.paths);
            }
            Err(error) => state.error = Some(error),
        }
        cx.notify();
    }

    fn toggle_permission(&mut self, index: u8, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_mut() else {
            return;
        };
        let next = match index {
            1 => !state.access.tracking,
            2 => !state.access.titles,
            _ => !state.access.notice,
        };
        let result = match index {
            1 => access::set_tracking(&self.paths, &mut state.access, next),
            2 => access::set_titles(&self.paths, &mut state.access, next),
            _ => access::set_notice(&self.paths, &mut state.access, next),
        };
        match result {
            Ok(message) => {
                state.message = Some(message);
                state.failed = false;
            }
            Err(error) => {
                state.message = Some(error);
                state.failed = true;
            }
        }
        cx.notify();
    }

    fn start_replay(&mut self, target: Replay, window: &mut Window, cx: &mut Context<Self>) {
        let (slides, badge) = match target {
            Replay::Year => {
                let wrapped = Wrapped::load(&self.paths, None);
                (slides::build(&wrapped, &self.paths), None)
            }
            Replay::Week => {
                let period = self
                    .settings
                    .as_ref()
                    .map(|state| state.week)
                    .unwrap_or_else(|| Period::week_of(chrono::Local::now().date_naive()));
                (
                    slides::build_period(&self.paths, period, &slides::user_name_for(&self.paths)),
                    slides::period_badge(&self.paths, period),
                )
            }
        };

        let palette = self.palette.clone();
        let paths = self.paths.clone();
        let deck = window.replace_root(cx, |_window, cx| {
            Deck::new(slides, palette, 0, badge, None, paths, false, cx)
        });
        let focus = deck.read(cx).focus_handle();
        window.focus(&focus);
    }

    fn choose_format(&mut self, format: Format, cx: &mut Context<Self>) {
        self.format = format;
        self.status = None;
        cx.notify();
    }

    fn copy_card(&mut self, cx: &mut Context<Self>) {
        let Some(bundle) = self.studio.clone() else {
            return;
        };
        self.status = Some(match export::copy(&bundle, self.format) {
            Ok(message) => message,
            Err(error) => format!("Copy failed: {error}"),
        });
        cx.notify();
    }

    fn save_card(&mut self, cx: &mut Context<Self>) {
        let Some(bundle) = self.studio.clone() else {
            return;
        };
        self.status = Some(match export::save(&bundle, self.format) {
            Ok(path) => format!("Saved to {}", path.display()),
            Err(error) => format!("Save failed: {error}"),
        });
        cx.notify();
    }

    fn save_every_card(&mut self, cx: &mut Context<Self>) {
        let Some(bundle) = self.studio.clone() else {
            return;
        };
        self.status = Some(match export::save_all(&bundle) {
            Ok((dir, count)) => format!("Saved {count} cards to {}", dir.display()),
            Err(error) => format!("Save failed: {error}"),
        });
        cx.notify();
    }

    /// Format picker, copy and save controls, shown only on the last slide.
    fn studio_controls(
        &self,
        accent: Rgba,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut formats = div().flex().items_center().gap(px(7.));
        for format in Format::ALL {
            let active = self.format == format;
            formats = formats.child(control_button(
                format.label(),
                active,
                palette,
                accent,
                cx,
                move |deck, cx| deck.choose_format(format, cx),
            ));
        }

        let actions = div()
            .flex()
            .items_center()
            .gap(px(7.))
            .child(control_button(
                "Copy",
                false,
                palette,
                accent,
                cx,
                |deck, cx| deck.copy_card(cx),
            ))
            .child(control_button(
                "Save",
                false,
                palette,
                accent,
                cx,
                |deck, cx| deck.save_card(cx),
            ))
            .child(control_button(
                "Save all",
                false,
                palette,
                accent,
                cx,
                |deck, cx| deck.save_every_card(cx),
            ));

        let status = self.status.clone().unwrap_or_else(|| {
            let hint = if export::clipboard_ready() {
                "Copy to clipboard"
            } else {
                "wl-copy missing · Copy saves to ~/Pictures"
            };
            format!("{} ready · {hint}", self.format.label())
        });

        column(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pt(px(16.))
                    .w_full()
                    .child(mono("SHARE", 11.0, palette.muted(), 0.06))
                    .child(formats)
                    .child(div().flex_grow())
                    .child(actions),
            )
            .child(mono(&status, 11.0, palette.muted(), 0.0))
            .into_any_element()
    }

    fn stop_ticker(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.ticker = None;
    }

    fn restart_ticker(&mut self, cx: &mut Context<Self>) {
        self.stop_ticker();
        if !self.autoplay || self.space_held {
            return;
        }

        let generation = self.generation;
        self.ticker = Some(cx.spawn(async move |weak, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(TICK_MILLIS))
                .await;

            let keep_going = weak
                .update(cx, |deck, cx| {
                    if deck.generation != generation || !deck.autoplay || deck.space_held {
                        return false;
                    }
                    let (progress, done) = advance_progress(deck.progress);
                    deck.progress = progress;
                    if done {
                        deck.advance_automatically(cx);
                    }
                    cx.notify();
                    true
                })
                .unwrap_or(false);

            if !keep_going {
                break;
            }
        }));
    }

    fn advance_automatically(&mut self, cx: &mut Context<Self>) {
        self.hover = HoverState::default();
        if self.index + 1 < self.slides.len() {
            self.index += 1;
            self.progress = 0.0;
        } else {
            // Keep the last slide on screen, with a full final segment.
            self.autoplay = false;
            self.progress = 1.0;
            self.generation = self.generation.wrapping_add(1);
        }
        cx.notify();
    }
}

fn control_button(
    label: &str,
    active: bool,
    palette: &Palette,
    accent: Rgba,
    cx: &mut Context<Deck>,
    on_click: impl Fn(&mut Deck, &mut Context<Deck>) + 'static,
) -> AnyElement {
    div()
        .px(px(13.))
        .py(px(7.))
        .rounded(px(8.))
        .border_1()
        .border_color(if active { accent } else { palette.surface() })
        .bg(if active {
            palette.surface()
        } else {
            palette.background()
        })
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |deck, _event, _window, cx| {
                cx.stop_propagation();
                on_click(deck, cx);
            }),
        )
        .child(mono(
            label,
            11.0,
            if active { accent } else { palette.muted() },
            0.0,
        ))
        .into_any_element()
}

/// The story bar and the ticker share this so the fill lands exactly at 1.0
/// after `AUTOPLAY_SECONDS`.
fn advance_progress(progress: f32) -> (f32, bool) {
    let next = progress + (TICK_MILLIS as f32 / 1000.0) / AUTOPLAY_SECONDS;
    let done = next >= 1.0 || (1.0 - next) < 0.001;
    if done {
        (1.0, true)
    } else {
        (next, false)
    }
}

impl Render for Deck {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette.clone();
        let total = self.slides.len();
        let index = self.index.min(total.saturating_sub(1));
        let accent = palette.hue(index);
        let content_width = (f32::from(window.viewport_size().width) - 208.0).clamp(560.0, 1600.0);
        let overview = self.overview && total > 0;
        let show_studio = self.studio.is_some() && total > 0 && index + 1 == total;

        let mut page = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .px(px(104.))
            .pt(px(76.))
            .pb(px(56.));

        if total > 0 {
            page = page
                .child(story_bar(index, total, self.progress, &palette, cx))
                .child(watermark(index + 1, &palette))
                .child(header(
                    &self.slides[index],
                    index,
                    total,
                    accent,
                    &palette,
                    self.autoplay,
                    cx,
                ));
        }

        let content = if total == 0 {
            loading_panel(&palette)
        } else {
            render_slide(
                &self.slides[index],
                &palette,
                index,
                content_width,
                self.hover,
                cx,
            )
        };

        let slide_element = if self.no_animate {
            div().child(content).into_any_element()
        } else {
            div()
                .child(content)
                .with_animation(
                    gpui::ElementId::named_usize("slide", index),
                    Animation::new(Duration::from_millis(380)).with_easing(gpui::ease_out_quint()),
                    |element, delta| element.ml(px((1.0 - delta) * 90.0)),
                )
                .into_any_element()
        };
        let scrollable = matches!(self.slides.get(index), Some(Slide::Finale { .. }));
        let mut center = div().flex().flex_col().flex_grow();
        if scrollable {
            let mut scroll_content = div().flex().flex_col().w_full().child(slide_element);
            if show_studio {
                scroll_content = scroll_content.child(self.studio_controls(accent, &palette, cx));
            }
            center = center.child(
                div()
                    .id("deck-center")
                    .flex_1()
                    .w_full()
                    .overflow_y_scroll()
                    .scrollbar_width(px(6.))
                    .child(scroll_content),
            );
        } else {
            center = center.justify_center().child(slide_element);
            if show_studio {
                center = center.child(self.studio_controls(accent, &palette, cx));
            }
        }

        page = page.child(center).child(footer(
            index,
            total,
            &palette,
            self.badge.as_deref(),
            self.autoplay,
        ));

        let mut root = div()
            .id("deck")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(palette.background())
            .text_color(palette.foreground())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|deck, event: &KeyDownEvent, window, cx| {
                if deck
                    .settings
                    .as_ref()
                    .map(|state| state.editing)
                    .unwrap_or(false)
                {
                    match event.keystroke.key.as_str() {
                        "escape" => {
                            if let Some(state) = deck.settings.as_mut() {
                                state.editing = false;
                                state.input.clear();
                                state.error = None;
                            }
                            cx.notify();
                        }
                        "enter" => deck.add_code_root(cx),
                        "backspace" => {
                            if let Some(state) = deck.settings.as_mut() {
                                state.input.pop();
                                state.error = None;
                            }
                            cx.notify();
                        }
                        "space" => {
                            if let Some(state) = deck.settings.as_mut() {
                                state.input.push(' ');
                            }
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
                                if let Some(state) = deck.settings.as_mut() {
                                    state.input.push_str(&typed);
                                    state.error = None;
                                }
                                cx.notify();
                            }
                        }
                    }
                    return;
                }

                if deck.settings.is_some() {
                    match event.keystroke.key.as_str() {
                        "escape" | "s" | "," | "q" => deck.close_settings(cx),
                        "1" => deck.toggle_permission(1, cx),
                        "2" => deck.toggle_permission(2, cx),
                        "3" => deck.toggle_permission(3, cx),
                        "y" => deck.start_replay(Replay::Year, window, cx),
                        "w" => deck.start_replay(Replay::Week, window, cx),
                        "r" => deck.start_root_edit(cx),
                        _ => {}
                    }
                    return;
                }

                match event.keystroke.key.as_str() {
                    "right" | "down" | "pagedown" | "l" | "j" | "n" => deck.next(cx),
                    "left" | "up" | "pageup" | "h" | "k" => deck.prev(cx),
                    "home" => deck.first(cx),
                    "end" => deck.last(cx),
                    "tab" => deck.toggle_overview(cx),
                    "s" | "," => deck.open_settings(cx),
                    "i" => {
                        deck.inspector = !deck.inspector;
                        cx.notify();
                    }
                    "space" => {
                        if deck.autoplay {
                            deck.pause_with_space(cx);
                        } else {
                            deck.next(cx);
                        }
                    }
                    "p" => deck.toggle_autoplay(cx),
                    "escape" => {
                        if deck.overview {
                            deck.overview = false;
                            cx.notify();
                        } else {
                            window.remove_window();
                        }
                    }
                    "q" => window.remove_window(),
                    _ => {}
                }
            }))
            .on_key_up(cx.listener(|deck, event: &KeyUpEvent, _window, cx| {
                if event.keystroke.key == "space" {
                    deck.release_space(cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|deck, event: &MouseDownEvent, window, cx| {
                    if deck.settings.is_some() {
                        return;
                    }
                    // The left half steps back, the right half moves on.
                    if event.position.x < window.viewport_size().width * 0.5 {
                        deck.prev(cx);
                    } else {
                        deck.next(cx);
                    }
                }),
            )
            .child(backdrop(&palette, accent, !self.no_animate, &self.grain))
            .child(page);

        if overview {
            root = root.child(self.overview_panel(&palette, cx));
        }

        if let Some(state) = &self.settings {
            root = root.child(self.settings_panel(state, &palette, cx));
        }

        if self.inspector && total > 0 {
            root = root.child(self.inspector_panel(&self.slides[index], &palette));
        }

        root
    }
}

impl Deck {
    /// A full-window contact sheet: every slide in one glance, one click away.
    fn overview_panel(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let mut grid = div().flex().flex_wrap().gap(px(14.)).max_w(px(1080.));

        for (position, slide) in self.slides.iter().enumerate() {
            let active = position == self.index;
            let accent = if active {
                palette.accent()
            } else {
                palette.muted()
            };
            let background = if active {
                palette.accent_alpha(0.18)
            } else {
                palette.surface()
            };
            grid = grid.child(
                div()
                    .w(px(196.))
                    .h(px(104.))
                    .p(px(14.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(if active {
                        palette.accent()
                    } else {
                        palette.surface()
                    })
                    .bg(background)
                    .flex()
                    .flex_col()
                    .justify_between()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |deck, _event, _window, cx| {
                            deck.jump_to(position, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(mono(&format!("{:02}", position + 1), 12.0, accent, 0.0))
                    .child(display(slide.kicker(), 16.0, palette.foreground())),
            );
        }

        div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(28.))
            .px(px(104.))
            .pt(px(76.))
            .pb(px(56.))
            .bg(palette.background())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_deck, _event, _window, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .pb(px(20.))
                    .border_b_1()
                    .border_color(palette.surface())
                    .child(mono("OVERVIEW", 14.0, palette.accent(), 0.09))
                    .child(mono(
                        &format!("{} slides · tab or esc to close", self.slides.len()),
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
                    .child(grid),
            )
            .into_any_element()
    }
}

/// The ambient wash behind the deck. Three translucent gradients over the
/// palette's background keep the slides from sitting on a flat rectangle.
fn backdrop(palette: &Palette, accent: Rgba, animate: bool, grain: &Path) -> AnyElement {
    let wash = linear_gradient(
        118.,
        linear_color_stop(palette.surface_alpha(0.55), 0.0),
        linear_color_stop(palette.surface_alpha(0.0), 0.92),
    );
    let depth = linear_gradient(
        0.,
        linear_color_stop(palette.background_alpha(0.0), 0.0),
        linear_color_stop(palette.background_alpha(0.85), 1.0),
    );
    let text_safe = linear_gradient(
        90.,
        linear_color_stop(palette.background_alpha(0.78), 0.0),
        linear_color_stop(palette.background_alpha(0.0), 0.62),
    );

    let grain_layer = div()
        .absolute()
        .inset_0()
        .opacity(if palette.is_light() { 0.35 } else { 0.5 })
        .child(
            gpui::img(grain.to_path_buf())
                .object_fit(gpui::ObjectFit::Fill)
                .w_full()
                .h_full(),
        );

    // Light themes get the paper, not the aurora. Dark ink on a coloured wash
    // turns to mud quickly, so the grain and the typography carry the light look.
    let blobs = if palette.is_light() {
        div().into_any_element()
    } else {
        div()
            .absolute()
            .inset_0()
            .child(blob(
                "blob-accent",
                1400.,
                -260.,
                -320.,
                Rgba { a: 1.0, ..accent },
                38,
                60.,
                34.,
                animate,
            ))
            .child(blob(
                "blob-cool",
                1200.,
                1080.,
                250.,
                palette.hue(3),
                54,
                -46.,
                38.,
                animate,
            ))
            .child(blob(
                "blob-warm",
                1000.,
                300.,
                620.,
                palette.hue(4),
                68,
                52.,
                -30.,
                animate,
            ))
            .into_any_element()
    };

    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .bg(palette.background())
        .child(div().absolute().inset_0().bg(wash))
        .child(blobs)
        .child(div().absolute().inset_0().bg(text_safe))
        .child(div().absolute().inset_0().bg(depth))
        .child(grain_layer)
        .into_any_element()
}

/// GPUI has no radial gradient, so a blob is a stack of concentric filled
/// circles with a low alpha each. Overlap turns the stack into a soft wash.
#[allow(clippy::too_many_arguments)]
fn blob(
    id: &'static str,
    size: f32,
    left: f32,
    top: f32,
    color: Rgba,
    seconds: u64,
    drift_x: f32,
    drift_y: f32,
    animate: bool,
) -> AnyElement {
    let canvas = gpui::canvas(
        |_bounds, _window, _cx| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let radius = f32::from(bounds.size.width).min(f32::from(bounds.size.height)) * 0.5;
            let steps = 48;
            for step in 0..steps {
                let t = step as f32 / (steps - 1) as f32;
                let r = radius * (1.0 - 0.92 * t);
                let alpha = 0.0025 + 0.018 * t;
                if let Some(path) = blob_path(center, r) {
                    window.paint_path(path, Rgba { a: alpha, ..color });
                }
            }
        },
    )
    .absolute()
    .left(px(left))
    .top(px(top))
    .w(px(size))
    .h(px(size));

    if animate {
        canvas
            .with_animation(
                id,
                Animation::new(Duration::from_secs(seconds)).repeat(),
                move |element, delta| {
                    let phase = (delta * std::f32::consts::TAU).sin();
                    element.ml(px(phase * drift_x)).mt(px(phase * drift_y))
                },
            )
            .into_any_element()
    } else {
        canvas.into_any_element()
    }
}

fn blob_path(center: gpui::Point<gpui::Pixels>, radius: f32) -> Option<gpui::Path<gpui::Pixels>> {
    let cx = f32::from(center.x);
    let cy = f32::from(center.y);
    let k = radius * 0.5522848;
    let mut builder = gpui::PathBuilder::default();
    builder.move_to(gpui::point(px(cx + radius), px(cy)));
    builder.cubic_bezier_to(
        gpui::point(px(cx), px(cy + radius)),
        gpui::point(px(cx + radius), px(cy + k)),
        gpui::point(px(cx + k), px(cy + radius)),
    );
    builder.cubic_bezier_to(
        gpui::point(px(cx - radius), px(cy)),
        gpui::point(px(cx - k), px(cy + radius)),
        gpui::point(px(cx - radius), px(cy + k)),
    );
    builder.cubic_bezier_to(
        gpui::point(px(cx), px(cy - radius)),
        gpui::point(px(cx - radius), px(cy - k)),
        gpui::point(px(cx - k), px(cy - radius)),
    );
    builder.cubic_bezier_to(
        gpui::point(px(cx + radius), px(cy)),
        gpui::point(px(cx + k), px(cy - radius)),
        gpui::point(px(cx + radius), px(cy - k)),
    );
    builder.close();
    builder.build().ok()
}

/// A generated contour sigil for the archetype slide. It is not data-bearing;
/// it is the visual equivalent of a fingerprint, drawn from the slide accent.
fn sigil(accent: Rgba, seed: u32) -> AnyElement {
    let canvas = gpui::canvas(
        |_bounds, _window, _cx| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let cx = f32::from(center.x);
            let cy = f32::from(center.y);
            let base = f32::from(bounds.size.width).min(f32::from(bounds.size.height)) * 0.5;
            let rings = 6 + (seed % 3) as usize;
            let phase = seed as f32 * 0.0001;
            for ring in 0..rings {
                let radius = base * (0.24 + ring as f32 * 0.105);
                let mut builder = gpui::PathBuilder::stroke(px(1.2));
                let segments = 96usize;
                for step in 0..=segments {
                    let angle = step as f32 / segments as f32 * std::f32::consts::TAU;
                    let wobble = (angle * 3.0 + ring as f32 * 0.8 + phase).sin() * base * 0.035
                        + (angle * 5.0 - ring as f32 * 1.2 + phase * 2.0).cos() * base * 0.018;
                    let r = radius + wobble;
                    let point = gpui::point(px(cx + r * angle.cos()), px(cy + r * angle.sin()));
                    if step == 0 {
                        builder.move_to(point);
                    } else {
                        builder.line_to(point);
                    }
                }
                builder.close();
                if let Ok(path) = builder.build() {
                    window.paint_path(
                        path,
                        Rgba {
                            a: 0.10 + ring as f32 * 0.012,
                            ..accent
                        },
                    );
                }
            }
            for step in 0..6 {
                let angle = step as f32 / 6.0 * std::f32::consts::TAU + 0.4;
                let r = base * 0.7;
                let point = gpui::point(px(cx + r * angle.cos()), px(cy + r * angle.sin()));
                if let Some(path) = blob_path(point, 4.5) {
                    window.paint_path(path, Rgba { a: 0.5, ..accent });
                }
            }
        },
    )
    .absolute()
    .right(px(-10.))
    .top(px(20.))
    .w(px(560.))
    .h(px(560.))
    .opacity(0.9);
    canvas.into_any_element()
}

/// One segment per slide. Past segments are full, the current fills as time
/// runs out, and clicking a segment jumps there.
fn story_bar(
    index: usize,
    total: usize,
    progress: f32,
    palette: &Palette,
    cx: &mut Context<Deck>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .w_full()
        .pb(px(18.))
        .children((0..total).map(|segment| {
            let fill = if segment < index {
                1.0
            } else if segment == index {
                progress
            } else {
                0.0
            };
            let color = palette.hue(segment);
            div()
                .flex_grow()
                .h(px(3.))
                .rounded_full()
                .overflow_hidden()
                .bg(palette.surface())
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |deck, _event, _window, cx| {
                        deck.jump(segment, cx);
                        cx.stop_propagation();
                    }),
                )
                .child(div().h_full().w(gpui::relative(fill)).bg(color))
        }))
        .into_any_element()
}

impl Deck {
    /// A small provenance card: where the current slide's number came from.
    fn inspector_panel(&self, slide: &Slide, palette: &Palette) -> AnyElement {
        let accent = palette.accent();
        let muted = palette.muted();
        div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .bg(gpui::rgba(0x000000b3))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(520.))
                    .p(px(24.))
                    .rounded(px(14.))
                    .bg(palette.background())
                    .border_1()
                    .border_color(palette.surface())
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(mono("PROVENANCE", 11.0, accent, 0.08))
                    .child(display(slide.kicker(), 28.0, palette.foreground()))
                    .child(mono(slide.source(), 13.0, palette.muted(), 0.05))
                    .child(mono("Press i to close.", 10.0, muted, 0.0)),
            )
            .into_any_element()
    }

    /// The consent sheet, reopened. Permissions you cannot revoke are not
    /// permissions, so the rows are live switches, not a summary.
    fn settings_panel(
        &self,
        state: &SettingsState,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let accent = palette.accent();
        let muted = palette.muted();

        let rows = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(self.permission_row(
                "Focus tracking",
                "Which window has focus, and for how long. Uses Hyprland's event socket.",
                state.access.tracking,
                1,
                palette,
                cx,
            ))
            .child(self.permission_row(
                "Window titles",
                if state.access.tracking {
                    "Store the title as well as the app. Off by default: titles leak URLs and file names."
                } else {
                    "Store the title as well as the app. Needs focus tracking."
                },
                state.access.titles && state.access.tracking,
                2,
                palette,
                cx,
            ))
            .child(self.permission_row(
                "Weekly reminder",
                "A Monday notification when the last week's recap is ready.",
                state.access.notice,
                3,
                palette,
                cx,
            ));

        let mut card = div()
            .w(px(820.))
            .p(px(28.))
            .rounded(px(16.))
            .bg(palette.background())
            .border_1()
            .border_color(palette.surface())
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(mono("SETTINGS & PERMISSIONS", 12.0, accent, 0.08))
                    .child(mono("s or esc closes", 11.0, muted, 0.0)),
            )
            .child(display("What this may record", 38.0, palette.foreground()))
            .child(rows)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .pt(px(2.))
                    .child(
                        div()
                            .flex()
                            .gap(px(22.))
                            .child(mono(
                                &format!("{} stored", plural_days(state.access.days)),
                                11.0,
                                muted,
                                0.0,
                            ))
                            .child(mono("raw intervals kept 90 days", 11.0, muted, 0.0))
                            .child(mono("daily rollups kept forever", 11.0, muted, 0.0)),
                    )
                    .child(mono(
                        &state.access.root.display().to_string(),
                        11.0,
                        muted,
                        0.0,
                    )),
            )
            .child(div().h(px(1.)).w_full().bg(palette.surface()))
            .child({
                let mut roots = div().flex().flex_col().gap(px(4.)).w_full();
                for (path, count) in state.access.roots.iter().take(6) {
                    roots = roots.child(
                        div()
                            .flex()
                            .justify_between()
                            .w(px(760.))
                            .child(mono(path, 12.0, palette.foreground(), 0.0))
                            .child(mono(
                                &if *count == 1 {
                                    "1 repo".to_string()
                                } else {
                                    format!("{count} repos")
                                },
                                11.0,
                                muted,
                                0.0,
                            )),
                    );
                }

                let mut block = div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .child(mono("CODE ROOTS", 11.0, muted, 0.06))
                            .child(if state.editing {
                                mono("enter adds · esc cancels", 11.0, muted, 0.0)
                            } else {
                                div()
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|deck, _event, _window, cx| {
                                            cx.stop_propagation();
                                            deck.start_root_edit(cx);
                                        }),
                                    )
                                    .child(mono("+ add folder  (r)", 11.0, accent, 0.0))
                                    .into_any_element()
                            }),
                    )
                    .child(roots);

                if state.access.roots.len() > 6 {
                    block = block.child(mono(
                        &format!("+{} more", state.access.roots.len() - 6),
                        10.0,
                        muted,
                        0.0,
                    ));
                }

                if state.editing {
                    block = block.child(
                        div()
                            .w(px(760.))
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(accent)
                            .bg(palette.surface())
                            .child(mono(
                                &if state.input.is_empty() {
                                    "~/code, /mnt/work/… ▌".to_string()
                                } else {
                                    format!("{}▌", state.input)
                                },
                                13.0,
                                if state.input.is_empty() {
                                    muted
                                } else {
                                    palette.foreground()
                                },
                                0.0,
                            )),
                    );
                }

                if let Some(error) = &state.error {
                    block = block.child(body(error, 12.0, palette.hue(5)));
                }

                block
            })
            .child(div().h(px(1.)).w_full().bg(palette.surface()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(mono("REPLAY", 11.0, muted, 0.06))
                    .child(
                        div()
                            .flex()
                            .gap(px(10.))
                            .child(self.settings_button(
                                "Yearly Wrapped",
                                true,
                                palette,
                                cx,
                                Replay::Year,
                            ))
                            .child(self.settings_button(
                                &format!("Week {}", state.week.short().trim_start_matches('W')),
                                false,
                                palette,
                                cx,
                                Replay::Week,
                            )),
                    ),
            );

        if let Some(message) = &state.message {
            card = card.child(body(
                message,
                13.0,
                if state.failed { palette.hue(5) } else { muted },
            ));
        }

        card = card.child(
            div()
                .flex()
                .justify_between()
                .w_full()
                .child(mono(
                    "1 focus · 2 titles · 3 reminder · y yearly · w weekly",
                    11.0,
                    muted,
                    0.1,
                ))
                .child(mono("nothing leaves this machine", 11.0, muted, 0.0)),
        );

        div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .bg(gpui::rgba(0x000000d9))
            .flex()
            .items_center()
            .justify_center()
            .child(card)
            .into_any_element()
    }

    fn permission_row(
        &self,
        title: &str,
        description: &str,
        on: bool,
        index: u8,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let dot = if on { palette.hue(2) } else { palette.muted() };
        div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .p(px(16.))
            .rounded(px(10.))
            .bg(palette.surface())
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |deck, _event, _window, cx| {
                    cx.stop_propagation();
                    deck.toggle_permission(index, cx);
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .w(px(600.))
                    .child(display(title, 20.0, palette.foreground()))
                    .child(body(description, 13.0, palette.muted())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().w(px(8.)).h(px(8.)).rounded_full().bg(dot))
                    .child(mono(if on { "ON" } else { "OFF" }, 12.0, dot, 0.0)),
            )
            .into_any_element()
    }

    fn settings_button(
        &self,
        label: &str,
        primary: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
        target: Replay,
    ) -> AnyElement {
        let background = if primary {
            palette.accent()
        } else {
            palette.surface()
        };
        let foreground = if primary {
            palette.background()
        } else {
            palette.foreground()
        };
        div()
            .px(px(16.))
            .py(px(9.))
            .rounded(px(9.))
            .bg(background)
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |deck, _event, window, cx| {
                    cx.stop_propagation();
                    deck.start_replay(target, window, cx);
                }),
            )
            .child(mono(label, 12.0, foreground, 0.0))
            .into_any_element()
    }
}

fn plural_days(count: usize) -> String {
    if count == 1 {
        "1 day".into()
    } else {
        format!("{count} days")
    }
}

fn header(
    slide: &Slide,
    index: usize,
    total: usize,
    accent: Rgba,
    palette: &Palette,
    autoplay: bool,
    cx: &mut Context<Deck>,
) -> AnyElement {
    let toggle = div()
        .flex()
        .items_center()
        .gap(px(7.))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|deck, _event, _window, cx| {
                deck.toggle_autoplay(cx);
                cx.stop_propagation();
            }),
        )
        .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(if autoplay {
            palette.accent()
        } else {
            palette.surface()
        }))
        .child(mono(
            if autoplay { "AUTOPLAY" } else { "PAUSED" },
            11.0,
            palette.muted(),
            0.0,
        ));

    div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .pb(px(28.))
        .border_b_1()
        .border_color(palette.surface())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .child(div().w(px(10.)).h(px(10.)).rounded_full().bg(accent))
                .child(mono(slide.kicker(), 14.0, accent, 0.09)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(18.))
                .child(toggle)
                .child(mono(
                    &format!("{:02} / {:02}", index + 1, total),
                    14.0,
                    palette.muted(),
                    0.02,
                )),
        )
        .into_any_element()
}

fn footer(
    index: usize,
    total: usize,
    palette: &Palette,
    badge: Option<&str>,
    autoplay: bool,
) -> AnyElement {
    let hint = if total == 0 {
        "reading your last year…"
    } else if index + 1 == total {
        "esc closes · s settings · i source"
    } else if autoplay {
        "space pauses · s settings · i source"
    } else {
        "click or → · s settings · i source"
    };

    let mut left = div().flex().items_center().gap(px(18.));
    if let Some(badge) = badge {
        left = left.child(
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(
                    div()
                        .w(px(5.))
                        .h(px(5.))
                        .rounded_full()
                        .bg(palette.accent()),
                )
                .child(mono(badge, 11.0, palette.muted(), 0.0)),
        );
    }

    div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .pt(px(24.))
        .child(left.child(mono(hint, 13.0, palette.muted(), 0.1)))
        .child(pagination(index, total, palette))
        .into_any_element()
}

/// Every slide stays reachable: short decks show every dot, long ones keep the
/// first, last and a window around the current slide with gaps in between.
const MAX_DOTS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DotSlot {
    Dot(usize),
    Gap,
}

fn dot_slots(index: usize, total: usize, max: usize) -> Vec<DotSlot> {
    if total <= max {
        return (0..total).map(DotSlot::Dot).collect();
    }

    let span = max.saturating_sub(4).max(1);
    let mut start = index.saturating_sub(span / 2);
    start = start.min(total.saturating_sub(span + 1));
    start = start.max(1);
    if start == 2 {
        start = 1;
    }
    let mut end = (start + span).min(total.saturating_sub(1));
    if end + 2 == total {
        end += 1;
    }

    let mut slots = vec![DotSlot::Dot(0)];
    if start > 1 {
        slots.push(DotSlot::Gap);
    }
    slots.extend((start..end).map(DotSlot::Dot));
    if end < total - 1 {
        slots.push(DotSlot::Gap);
    }
    slots.push(DotSlot::Dot(total - 1));
    slots
}

fn pagination(index: usize, total: usize, palette: &Palette) -> AnyElement {
    if total <= 1 {
        return div().into_any_element();
    }

    let mut bar = div().flex().items_center().gap(px(6.));
    for slot in dot_slots(index, total, MAX_DOTS) {
        bar = bar.child(match slot {
            DotSlot::Dot(dot) => div()
                .w(px(if dot == index { 22. } else { 8. }))
                .h(px(3.))
                .rounded_full()
                .bg(if dot == index {
                    palette.accent()
                } else {
                    palette.surface()
                })
                .into_any_element(),
            DotSlot::Gap => mono("···", 10.0, palette.muted(), 0.0),
        });
    }
    bar.into_any_element()
}

fn loading_panel(palette: &Palette) -> AnyElement {
    column(px(18.))
        .child(mono("READING YOUR YEAR", 13.0, palette.accent(), 0.09))
        .child(display("One moment.", 96.0, palette.foreground()))
        .child(body(
            "Gathering what your machine already remembers. The window is already yours.",
            24.0,
            palette.muted(),
        ))
        .into_any_element()
}

/// A very large, very quiet slide number bleeding off the bottom-right corner.
fn watermark(number: usize, palette: &Palette) -> AnyElement {
    div()
        .absolute()
        .right(px(-28.))
        .bottom(px(-90.))
        .opacity(0.045)
        .child(mono(
            &format!("{number:02}"),
            340.0,
            palette.foreground(),
            0.9,
        ))
        .into_any_element()
}

fn render_slide(
    slide: &Slide,
    palette: &Palette,
    index: usize,
    width: f32,
    hover: HoverState,
    cx: &mut Context<Deck>,
) -> AnyElement {
    let accent = palette.hue(index);
    let soft = palette.muted();

    match slide {
        Slide::Cover {
            hostname,
            days,
            year,
        } => column(px(18.))
            .child(chroma_mono(&year.to_string(), 208.0, accent, palette, 1.6))
            .child(display(hostname, 68.0, palette.foreground()))
            .child(body(
                &format!("{days} days of Omarchy. Time for the receipts."),
                26.0,
                soft,
            ))
            .into_any_element(),

        Slide::DayZero { date, time, days } => column(px(16.))
            .child(body("The day you wiped the disk.", 26.0, soft))
            .child(display(date, 112.0, palette.foreground()))
            .child(body(
                &format!("{days} days ago, at {time}. No going back."),
                26.0,
                soft,
            ))
            .into_any_element(),

        Slide::FirstLight { date, time } => column(px(16.))
            .child(body("Then, the first light.", 26.0, soft))
            .child(display(date, 112.0, palette.foreground()))
            .child(body(
                &format!("{time} — Omarchy's installer drew its first breath."),
                26.0,
                soft,
            ))
            .into_any_element(),

        Slide::FirstApp { name, date } => column(px(16.))
            .child(body("Your first install, by hand:", 26.0, soft))
            .child(display(name, 124.0, accent))
            .child(body(
                &format!("{date} — the first package that was your idea."),
                26.0,
                soft,
            ))
            .into_any_element(),

        Slide::Packages {
            installs,
            upgrades,
            aur,
            apps,
        } => column(px(28.))
            .child(display(
                &format!("{} packages later", thousands(*installs)),
                88.0,
                palette.foreground(),
            ))
            .child(body(
                &format!("And {apps} apps found in the launcher."),
                24.0,
                soft,
            ))
            .child(
                row(px(760.)).child(
                    div()
                        .flex()
                        .gap(px(72.))
                        .child(figure(*installs, "installed", accent, palette, index))
                        .child(figure(
                            *upgrades,
                            "upgraded",
                            palette.hue(index + 1),
                            palette,
                            index + 1,
                        ))
                        .child(figure(
                            *aur,
                            "from the AUR",
                            palette.hue(index + 2),
                            palette,
                            index + 2,
                        )),
                ),
            )
            .into_any_element(),

        Slide::InstallDay {
            date,
            count,
            second,
            second_count,
            aur,
            caption,
        } => column(px(18.))
            .child(body("The day you moved in:", 26.0, soft))
            .child(counted(*count, 140.0, accent, index, |value| {
                format!("{} packages", thousands(value))
            }))
            .child(body(&format!("{date}. {caption}"), 24.0, soft))
            .child(
                row(px(820.))
                    .child(staged(
                        stat_line(
                            &format!("Runner-up · {second}"),
                            &format!("{} packages", thousands(*second_count)),
                            palette,
                        ),
                        index,
                        0,
                    ))
                    .child(staged(
                        stat_line(
                            "Still running from the AUR",
                            &format!("{aur} packages"),
                            palette,
                        ),
                        index,
                        1,
                    )),
            )
            .into_any_element(),

        Slide::Shipped {
            commits,
            repos,
            projects,
            top,
            languages,
            last,
        } => {
            let mut list = column(px(12.));
            for (order, (name, count, checkouts)) in top.iter().enumerate() {
                let detail = if *checkouts > 1 {
                    format!("{count} commits · {checkouts} checkouts")
                } else {
                    format!("{count} commits")
                };
                list = list.child(staged(stat_line(name, &detail, palette), index, order));
            }
            let langs = languages
                .iter()
                .map(|(extension, count)| format!(".{extension} {count}"))
                .collect::<Vec<_>>()
                .join("    ");
            column(px(16.))
                .child(body("In ~/Projects, you wrote:", 26.0, soft))
                .child(counted(*commits, 118.0, accent, index, |value| {
                    format!("{} commits", thousands(value))
                }))
                .child(body(
                    &format!(
                        "across {projects} projects ({repos} checkouts). Your last one landed {last}."
                    ),
                    24.0,
                    soft,
                ))
                .child(row(px(820.)).child(list))
                .child(mono(&langs, 13.0, soft, 0.0))
                .into_any_element()
        }

        Slide::Binds {
            total,
            modifiers,
            actions,
        } => {
            let mut modifier_list = column(px(8.));
            for (order, (name, count)) in modifiers.iter().enumerate() {
                modifier_list = modifier_list.child(staged(
                    stat_line_w(name, &format!("{count} of {total}"), 340.0, palette),
                    index,
                    order,
                ));
            }
            let mut action_list = column(px(8.));
            for (order, (name, count)) in actions.iter().enumerate() {
                action_list = action_list.child(staged(
                    stat_line_w(name, &format!("{count}×"), 340.0, palette),
                    index,
                    order + 4,
                ));
            }
            column(px(16.))
                .child(body("Your keyboard, remapped:", 26.0, soft))
                .child(counted(*total, 118.0, accent, index, |value| {
                    format!("{value} binds")
                }))
                .child(body(
                    "On top of every default Omarchy ships with.",
                    24.0,
                    soft,
                ))
                .child(
                    div()
                        .flex()
                        .gap(px(72.))
                        .pt(px(20.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .w(px(340.))
                                .child(mono("MODIFIERS", 12.0, soft, 0.0))
                                .child(modifier_list),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(10.))
                                .w(px(380.))
                                .child(mono("WHAT THEY DO", 12.0, soft, 0.0))
                                .child(if actions.len() <= 1 {
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.))
                                        .child(mono(
                                            &actions
                                                .first()
                                                .map(|(name, count)| format!("{name} {count}×"))
                                                .unwrap_or_default(),
                                            30.0,
                                            palette.foreground(),
                                            0.0,
                                        ))
                                        .child(body(
                                            "Every bind launches a command. Nothing is bound to nothing.",
                                            20.0,
                                            soft,
                                        ))
                                        .into_any_element()
                                } else {
                                    action_list.into_any_element()
                                }),
                        ),
                )
                .into_any_element()
        }

        Slide::Toolkit {
            scripts,
            nvim,
            units,
            fonts,
        } => column(px(26.))
            .child(body("The toolkit you built around it:", 26.0, soft))
            .child(display("Your own tools", 96.0, palette.foreground()))
            .child(
                row(px(900.)).child(
                    div()
                        .flex()
                        .gap(px(56.))
                        .child(figure(
                            *scripts,
                            "scripts in ~/.local/bin",
                            accent,
                            palette,
                            index,
                        ))
                        .child(figure(
                            *nvim,
                            "neovim plugins",
                            palette.hue(index + 1),
                            palette,
                            index + 1,
                        ))
                        .child(figure(
                            *units,
                            "services you added",
                            palette.hue(index + 2),
                            palette,
                            index + 2,
                        ))
                        .child(figure(
                            *fonts,
                            "fonts you added",
                            palette.hue(index + 3),
                            palette,
                            index + 3,
                        )),
                ),
            )
            .child(body(
                "Counts are things you added after Omarchy, not the base image.",
                18.0,
                palette.tint_alpha("foreground", 0.55),
            ))
            .into_any_element(),

        Slide::Clipboard {
            items,
            images,
            recent_items,
            copies,
        } => {
            let mut list = column(px(8.));
            for (order, (kind, text, when)) in recent_items.iter().enumerate() {
                let (label, detail) = match kind.as_str() {
                    "image" => (
                        "SCREENSHOT".to_string(),
                        if when.is_empty() {
                            "retained image".to_string()
                        } else {
                            when.clone()
                        },
                    ),
                    "url" => ("URL".to_string(), clip_preview(text)),
                    _ => ("TEXT".to_string(), clip_preview(text)),
                };
                list = list.child(staged(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .w(px(820.))
                        .pb(px(10.))
                        .border_b_1()
                        .border_color(palette.surface())
                        .child(
                            div()
                                .w(px(92.))
                                .child(mono(&label, 11.0, palette.muted(), 0.08)),
                        )
                        .child(mono(&detail, 18.0, palette.foreground(), 0.0))
                        .into_any_element(),
                    index,
                    order,
                ));
            }
            let shown = recent_items.len();
            column(px(18.))
                .child(body("Things you copied:", 26.0, soft))
                .child(counted(
                    if *copies > 0 { *copies } else { *items },
                    132.0,
                    accent,
                    index,
                    thousands,
                ))
                .child(body(
                    &if *copies > 0 {
                        format!(
                            "copied since tracking began. Latest {} entries from Omarchy's {} item history, newest first; {images} screenshots among them.",
                            thousands(shown as u64),
                            thousands(*items)
                        )
                    } else {
                        format!(
                            "kept — latest {} entries from Omarchy's {} item history, newest first. {images} screenshots among them.",
                            thousands(shown as u64),
                            thousands(*items)
                        )
                    },
                    24.0,
                    soft,
                ))
                .child(row(px(820.)).child(list))
                .into_any_element()
        }

        Slide::FirstPlugin {
            name,
            author,
            date,
            has_more,
        } => column(px(16.))
            .child(body("The oldest plugin still installed:", 26.0, soft))
            .child(display(name, 112.0, accent))
            .child(body(
                &format!(
                    "{author} · {date}.{}",
                    if *has_more {
                        " It would not be the last."
                    } else {
                        ""
                    }
                ),
                26.0,
                soft,
            ))
            .into_any_element(),

        Slide::Garden { rows, installed } => {
            let mut list = column(px(14.));
            for (order, (name, date)) in rows.iter().enumerate() {
                list = list.child(staged(stat_line(name, date, palette), index, order));
            }
            let opening = rows
                .first()
                .map(|(name, date)| format!("Starting with {name} on {date} — "))
                .unwrap_or_default();
            column(px(22.))
                .child(display(
                    &format!("{} written by you", rows.len()),
                    92.0,
                    palette.foreground(),
                ))
                .child(body(
                    &format!(
                        "{opening}out of {installed} plugins on this machine. You did not just consume."
                    ),
                    24.0,
                    soft,
                ))
                .child(list)
                .into_any_element()
        }

        Slide::Heatmap {
            columns,
            max,
            total,
            span,
            busiest,
            title,
            days_as_rows,
            yearly,
        } => {
            let cell = if *days_as_rows { 26.0 } else { 16.0 };
            let gap = 2.0;

            let cell_at = |minutes: u32,
                           column: usize,
                           hour: usize,
                           size: f32,
                           measured: bool,
                           cx: &mut Context<Deck>| {
                let intensity = (minutes as f32 / *max as f32).powf(0.55);
                let hovered = hover.heatmap == Some((column, hour));
                let mut cell = div()
                    .id(("heatmap-cell", column * 24 + hour))
                    .w(px(size))
                    .h(px(size))
                    .rounded(px(3.))
                    .cursor_pointer()
                    .bg(if !measured {
                        palette.background()
                    } else if hovered {
                        palette.hue(index)
                    } else if minutes == 0 {
                        palette.surface()
                    } else {
                        palette.accent_alpha(0.16 + 0.84 * intensity)
                    })
                    .on_hover(cx.listener(move |deck, hovered: &bool, _window, cx| {
                        deck.set_heatmap_hover((column, hour), *hovered, cx);
                    }));
                if !measured {
                    cell = cell
                        .border_1()
                        .border_color(palette.tint_alpha("foreground", 0.09));
                }
                cell
            };

            let (grid, grid_width, grid_gap) = if *yearly {
                let first = columns.iter().filter_map(|day| day.date).min();
                let last = columns.iter().filter_map(|day| day.date).max();
                let (start, weeks) = match (first, last) {
                    (Some(first), Some(last)) => {
                        let start = first
                            - ChronoDuration::days(first.weekday().num_days_from_monday() as i64);
                        let end = last
                            + ChronoDuration::days(
                                6 - last.weekday().num_days_from_monday() as i64,
                            );
                        (start, ((end - start).num_days() / 7 + 1) as usize)
                    }
                    _ => (chrono::Local::now().date_naive(), 1),
                };
                let year_gap = 4.0;
                let year_cell = ((900.0 / weeks as f32) - year_gap).clamp(10.0, 28.0);
                let mut grid = div().flex().flex_row().gap(px(year_gap));
                for week in 0..weeks {
                    let mut column = div().flex().flex_col().gap(px(year_gap));
                    for weekday in 0..7 {
                        let date = start + ChronoDuration::days((week * 7 + weekday) as i64);
                        if let Some(column_index) =
                            columns.iter().position(|day| day.date == Some(date))
                        {
                            let total: u32 = columns[column_index].buckets.iter().sum();
                            column = column.child(cell_at(
                                total,
                                column_index,
                                24,
                                year_cell,
                                columns[column_index].measured,
                                cx,
                            ));
                        } else {
                            column = column.child(div().w(px(year_cell)).h(px(year_cell)));
                        }
                    }
                    grid = grid.child(column);
                }
                (grid, weeks as f32 * (year_cell + year_gap), year_gap)
            } else if *days_as_rows {
                let mut rows = div().flex().flex_col().gap(px(gap));
                let mut header = div().flex().flex_row().gap(px(gap)).child(div().w(px(52.)));
                for hour in 0..24u8 {
                    header = header.child(div().w(px(cell)).child(if hour % 6 == 0 {
                        mono(&hour_label(hour), 9.0, soft, 0.0)
                    } else {
                        mono("", 9.0, soft, 0.0)
                    }));
                }
                rows = rows.child(header);
                for (column, day) in columns.iter().enumerate() {
                    let mut line = div().flex().flex_row().gap(px(gap)).items_center();
                    line = line.child(div().w(px(52.)).child(mono(&day.label, 11.0, soft, 0.0)));
                    for hour in 0..24usize {
                        line = line.child(cell_at(
                            day.buckets.get(hour).copied().unwrap_or(0),
                            column,
                            hour,
                            cell,
                            true,
                            cx,
                        ));
                    }
                    rows = rows.child(line);
                }
                (rows, 52.0 + gap + 24.0 * (cell + gap), gap)
            } else {
                let mut rows = div().flex().flex_col().gap(px(gap));
                for hour in 0..24usize {
                    let mut line = div().flex().flex_row().gap(px(gap));
                    for (column, day) in columns.iter().enumerate() {
                        line = line.child(cell_at(
                            day.buckets.get(hour).copied().unwrap_or(0),
                            column,
                            hour,
                            cell,
                            true,
                            cx,
                        ));
                    }
                    rows = rows.child(line);
                }
                (rows, 42.0 + 12.0 + columns.len() as f32 * (cell + gap), gap)
            };

            let mut side = div().flex().flex_col().gap(px(12.)).w(px(360.));
            side = side
                .child(display(title, 52.0, palette.foreground()))
                .child(mono(total, 88.0, accent, 0.0))
                .child(body(
                    &if *yearly {
                        let measured = columns.iter().filter(|day| day.measured).count();
                        format!("{measured} of {} days measured.", columns.len())
                    } else {
                        "awake, hour by hour.".to_string()
                    },
                    22.0,
                    soft,
                ))
                .child(div().pt(px(10.)).child(mono(
                    &format!("busiest {busiest}"),
                    13.0,
                    soft,
                    0.0,
                )));

            if let Some((column, hour)) = hover.heatmap {
                if let Some(day) = columns.get(column) {
                    let hour = if *yearly { 24 } else { hour };
                    side = side.child(
                        div()
                            .pt(px(8.))
                            .child(heatmap_popover(day, hour, *yearly, palette)),
                    );
                }
            }

            let grid_block = if *yearly {
                div().flex().flex_col().gap(px(grid_gap)).child(grid)
            } else if *days_as_rows {
                div().flex().flex_col().gap(px(gap)).child(grid)
            } else {
                let mut labels = div().flex().flex_col().gap(px(gap));
                for hour in 0..24u8 {
                    labels = labels.child(
                        div()
                            .h(px(cell))
                            .w(px(42.))
                            .flex()
                            .items_center()
                            .justify_end()
                            .child(if hour % 3 == 0 {
                                mono(&hour_label(hour), 11.0, soft, 0.0)
                            } else {
                                mono("", 11.0, soft, 0.0)
                            }),
                    );
                }
                div().flex().gap(px(12.)).child(labels).child(grid)
            };

            div()
                .flex()
                .items_center()
                .gap(px(64.))
                .child(side)
                .child(
                    div().flex().flex_col().child(grid_block).child(
                        div()
                            .flex()
                            .justify_between()
                            .w(px(grid_width.max(440.)))
                            .pt(px(10.))
                            .child(mono(span, 12.0, soft, 0.0))
                            .child(mono(
                                if *yearly {
                                    "one cell per day · hover a cell"
                                } else if *days_as_rows {
                                    "one row per day · hover a cell"
                                } else {
                                    "one column per day · hover a cell"
                                },
                                12.0,
                                soft,
                                0.0,
                            )),
                    ),
                )
                .into_any_element()
        }

        Slide::ScreenTime {
            total,
            busiest_date,
            busiest,
            peak,
            latest,
            night,
            streak,
            caption,
        } => {
            let stats = [
                (format!("Busiest day · {busiest_date}"), busiest.clone()),
                ("Peak hour".to_string(), peak.clone()),
                ("Latest night".to_string(), latest.clone()),
                ("Longest streak".to_string(), format!("{streak} days")),
                ("After 10pm".to_string(), format!("{night}% of it")),
            ];
            let mut list = column(px(4.));
            for (order, (label, value)) in stats.iter().enumerate() {
                list = list.child(staged(stat_line(label, value, palette), index, order));
            }
            column(px(20.))
                .child(body("Tracked, hour by hour:", 26.0, soft))
                .child(display(total, 150.0, accent))
                .child(body(caption, 26.0, soft))
                .child(row(px(820.)).child(list))
                .into_any_element()
        }

        Slide::Apps { rows, caption } => {
            let mut bars = column(px(16.));
            let top = rows
                .first()
                .and_then(|(_, span, _)| parse_span(span))
                .unwrap_or(1);
            for (position, (app, span, icon)) in rows.iter().enumerate() {
                let fraction = parse_span(span).unwrap_or(0) as f32 / top.max(1) as f32;
                bars = bars.child(staged(
                    bar(
                        app,
                        span,
                        fraction,
                        palette.hue(index + position),
                        palette,
                        icon.as_deref(),
                    ),
                    index,
                    position,
                ));
            }
            column(px(22.))
                .child(display("Where the time went", 76.0, palette.foreground()))
                .child(body(caption, 24.0, soft))
                .child(bars)
                .into_any_element()
        }

        Slide::Terminal {
            rows,
            commands,
            caption,
        } => {
            let mut list = column(px(12.));
            for (order, (command, count)) in rows.iter().enumerate() {
                list = list.child(staged(
                    stat_line(&format!("$ {command}"), &format!("{count}×"), palette),
                    index,
                    order,
                ));
            }
            column(px(22.))
                .child(counted(
                    *commands,
                    92.0,
                    palette.foreground(),
                    index,
                    |value| format!("{} commands", thousands(value)),
                ))
                .child(body(caption, 24.0, soft))
                .child(list)
                .into_any_element()
        }

        Slide::Agents {
            name,
            tokens,
            days,
            model,
            agents,
        } => column(px(20.))
            .child(body("Your busiest co-pilot:", 26.0, soft))
            .child(display(name, 124.0, accent))
            .child(body(
                &format!("{tokens} tokens across {days} active days."),
                26.0,
                soft,
            ))
            .child(
                row(px(820.))
                    .child(staged(stat_line("Main model", model, palette), index, 0))
                    .child(staged(
                        stat_line("Agents that saw use", agents, palette),
                        index,
                        1,
                    )),
            )
            .into_any_element(),

        Slide::Aesthetic {
            theme,
            themes,
            edits,
        } => column(px(20.))
            .child(body("And the look you landed on:", 26.0, soft))
            .child(display(theme, 132.0, accent))
            .child(
                row(px(820.))
                    .child(staged(stat_line("Themes tried", themes, palette), index, 0))
                    .child(staged(
                        stat_line("Config files edited", edits, palette),
                        index,
                        1,
                    )),
            )
            .into_any_element(),

        Slide::PluginCard {
            kicker,
            headline,
            caption,
            rows,
        } => {
            let mut list = column(px(12.));
            for (order, (label, value)) in rows.iter().enumerate() {
                list = list.child(staged(stat_line(label, value, palette), index, order));
            }
            column(px(22.))
                .child(mono(kicker, 13.0, accent, 0.12))
                .child(display(headline, 84.0, palette.foreground()))
                .child(body(caption, 24.0, soft))
                .child(row(px(820.)).child(list))
                .into_any_element()
        }

        Slide::Spine { events, span } => {
            // Fit the year line to the window instead of assuming a 1240px canvas.
            let width = width.clamp(640.0, 1080.0);
            let middle = 150.0;
            let count = events.len().max(1);
            let label_width = (width / count as f32 * 0.86).clamp(96.0, 172.0);
            let mut timeline = div().relative().w(px(width)).h(px(300.)).child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(middle))
                    .w_full()
                    .h(px(2.))
                    .bg(palette.muted()),
            );

            for (order, event) in events.iter().enumerate() {
                let x = (order as f32 + 0.5) / count as f32 * width;
                let above = order % 2 == 0;
                let color = if event.major {
                    palette.hue(order)
                } else {
                    soft
                };
                let hovered = hover.spine == Some(order);

                timeline = timeline
                    .child(
                        div()
                            .id(("spine-dot", order))
                            .absolute()
                            .left(px((x - 12.).clamp(0., width - 24.)))
                            .top(px(middle - 12.))
                            .w(px(24.))
                            .h(px(24.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_hover(cx.listener(move |deck, hovered: &bool, _window, cx| {
                                deck.set_spine_hover(order, *hovered, cx);
                            }))
                            .child(
                                div()
                                    .w(px(if hovered { 13. } else { 9. }))
                                    .h(px(if hovered { 13. } else { 9. }))
                                    .rounded_full()
                                    .bg(color),
                            ),
                    )
                    .child({
                        let mut label = div()
                            .absolute()
                            .left(px((x - label_width / 2.).clamp(0., width - label_width)))
                            .w(px(label_width))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(mono(&event.date, 11.0, soft, 0.0))
                            .child(display(&event.title, 18.0, color));
                        label = if above {
                            label.bottom(px(300. - middle + 16.))
                        } else {
                            label.top(px(middle + 18.))
                        };
                        label.child(mono(&event.detail, 11.0, soft, 0.0))
                    });

                if hovered {
                    timeline = timeline.child(
                        div()
                            .id(("spine-popover", order))
                            .absolute()
                            .left(px((x - 140.).clamp(0., width - 280.)))
                            .top(px(2.))
                            .w(px(280.))
                            .p(px(14.))
                            .rounded(px(10.))
                            .bg(palette.surface())
                            .border_1()
                            .border_color(palette.accent_alpha(0.4))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .on_hover(cx.listener(move |deck, hovered: &bool, _window, cx| {
                                deck.set_spine_hover(order, *hovered, cx);
                            }))
                            .child(mono(&event.full_date, 11.0, soft, 0.0))
                            .child(display(&event.title, 20.0, color))
                            .child(body(&event.detail, 13.0, soft)),
                    );
                }
            }

            column(px(20.))
                .child(display("From wiped disk to here", 56.0, palette.foreground()))
                .child(body(
                    "One line through the whole year: what you installed, what you used, what you made.",
                    22.0,
                    soft,
                ))
                .child(div().pt(px(8.)).child(timeline))
                .child(mono(span, 12.0, soft, 0.0))
                .into_any_element()
        }

        Slide::Archetype {
            title,
            tagline,
            criteria,
            quote,
        } => {
            let mut bullets = column(px(12.));
            for (order, line) in criteria.iter().enumerate() {
                bullets = bullets.child(staged(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(16.))
                        .child(mono(&format!("0{}", order + 1), 14.0, accent, 0.0))
                        .child(body(line, 23.0, palette.foreground()))
                        .into_any_element(),
                    index,
                    order,
                ));
            }
            let content = column(px(18.))
                .child(mono("PERSONALITY READOUT", 12.0, soft, 0.08))
                .child(chroma_display(title, 104.0, accent, palette, 1.3))
                .child(body(tagline, 28.0, soft))
                .child(div().pt(px(10.)).child(row(px(920.)).child(bullets)))
                .child(
                    div()
                        .pt(px(18.))
                        .pl(px(20.))
                        .border_l_1()
                        .border_color(accent)
                        .child(display(&format!("“{quote}”"), 30.0, palette.foreground())),
                )
                .into_any_element();
            if width >= 1000.0 {
                let seed = title.bytes().fold(2166136261u32, |hash, byte| {
                    (hash ^ byte as u32).wrapping_mul(16777619)
                });
                div()
                    .relative()
                    .w_full()
                    .child(sigil(accent, seed))
                    .child(content)
                    .into_any_element()
            } else {
                content
            }
        }

        Slide::PeriodCover { big, label, sub } => column(px(16.))
            .child(mono(big, 180.0, accent, 0.02))
            .child(display(label, 64.0, palette.foreground()))
            .child(body(sub, 26.0, soft))
            .into_any_element(),

        Slide::Count {
            value,
            unit,
            caption,
            icon,
        } => {
            let suffix = unit.clone();
            let mut content =
                column(px(18.)).child(counted(*value, 132.0, accent, index, move |count| {
                    format!("{} {}", thousands(count), suffix)
                }));
            if let Some(icon) = icon {
                content = content.child(
                    div()
                        .w(px(96.))
                        .h(px(96.))
                        .rounded(px(20.))
                        .bg(palette.surface())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(app_icon(icon, 68.)),
                );
            }
            content.child(body(caption, 26.0, soft)).into_any_element()
        }

        Slide::Desks {
            headline,
            caption,
            rows,
        } => {
            let mut list = column(px(4.));
            for (order, (workspace, duration, app, icon)) in rows.iter().enumerate() {
                list = list.child(staged(
                    desk_line(workspace, duration, app, icon.as_deref(), palette),
                    index,
                    order,
                ));
            }
            column(px(22.))
                .child(display(headline, 76.0, palette.foreground()))
                .child(body(caption, 24.0, soft))
                .child(row(px(900.)).child(list))
                .into_any_element()
        }

        Slide::Rows {
            headline,
            caption,
            rows,
        } => {
            let mut list = column(px(10.));
            for (order, (name, detail)) in rows.iter().enumerate() {
                list = list.child(staged(stat_line(name, detail, palette), index, order));
            }
            column(px(22.))
                .child(display(headline, 84.0, palette.foreground()))
                .child(body(caption, 24.0, soft))
                .child(row(px(820.)).child(list))
                .into_any_element()
        }

        Slide::GatheringSignals {
            headline,
            caption,
            rows,
        } => {
            let mut list = column(px(10.));
            for (order, (label, value)) in rows.iter().enumerate() {
                list = list.child(staged(stat_line(label, value, palette), index, order));
            }
            column(px(22.))
                .child(display(headline, 84.0, palette.foreground()))
                .child(body(caption, 24.0, soft))
                .child(row(px(820.)).child(list))
                .into_any_element()
        }

        Slide::Outro {
            headline,
            sub,
            rows,
        } => {
            let mut list = column(px(10.));
            for (order, (label, value)) in rows.iter().enumerate() {
                list = list.child(staged(stat_line(label, value, palette), index, order));
            }
            column(px(26.))
                .child(display(headline, 84.0, palette.foreground()))
                .child(body(sub, 24.0, soft))
                .child(row(px(760.)).child(list))
                .into_any_element()
        }

        Slide::Empty {
            headline,
            body: text,
        } => column(px(22.))
            .child(display(headline, 88.0, palette.foreground()))
            .child(body(text, 24.0, soft))
            .child(mono(
                "systemctl --user enable --now your-omarchy-track",
                14.0,
                accent,
                0.0,
            ))
            .into_any_element(),

        Slide::WorkVsPlay {
            play_seconds,
            work_seconds,
            top_games,
        } => {
            let play = *play_seconds;
            let work = *work_seconds;
            let total = play + work;
            let play_pct = if total > 0 {
                play as f32 / total as f32 * 100.0
            } else {
                0.0
            };
            let mut games = column(px(10.));
            for (order, (game, time)) in top_games.iter().enumerate() {
                games = games.child(staged(stat_line(game, time, palette), index, order));
            }
            column(px(22.))
                .child(display("Work vs play", 76.0, palette.foreground()))
                .child(body(
                    &format!(
                        "{} of focused time was play. The rest was work.",
                        span_seconds(*play_seconds)
                    ),
                    24.0,
                    soft,
                ))
                .child(
                    div()
                        .flex()
                        .gap(px(64.))
                        .pt(px(18.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .child(mono(&span_seconds(work), 44.0, palette.hue(index), 0.02))
                                .child(mono("work", 14.0, soft, 0.08)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .child(mono(
                                    &span_seconds(*play_seconds),
                                    44.0,
                                    palette.hue(index + 1),
                                    0.02,
                                ))
                                .child(mono("play", 14.0, soft, 0.08)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .child(mono(
                                    &format!("{play_pct:.0}%"),
                                    44.0,
                                    palette.hue(index + 2),
                                    0.02,
                                ))
                                .child(mono("play share", 14.0, soft, 0.08)),
                        ),
                )
                .child(row(px(820.)).child(games))
                .into_any_element()
        }

        Slide::Finale {
            rows,
            icons,
            year,
            hostname,
        } => {
            let collage_width = if width >= 1500.0 { 520.0 } else { 420.0 };
            let show_collage = width >= 1150.0 && !icons.iter().all(Option::is_none);
            let left_width = (width - collage_width - 40.0).min(1040.0);
            let row_width = left_width.min(760.);
            let title_size = if width >= 1500.0 {
                108.0
            } else if width >= 1100.0 {
                96.0
            } else {
                84.0
            };
            let mut grid = column(px(10.));
            for (order, (label, value)) in rows.iter().enumerate() {
                grid = grid.child(staged(
                    stat_line_w(label, value, row_width, palette),
                    index,
                    order,
                ));
            }
            let header = div().w(px(left_width)).child(chroma_display(
                "That's a wrap.",
                title_size,
                palette.foreground(),
                palette,
                1.8,
            ));

            let collage = if show_collage {
                let scale = collage_width / 520.0;
                let mut collage = div()
                    .relative()
                    .w(px(collage_width))
                    .h(px(collage_width))
                    .child(mono(
                        "the apps that carried the year",
                        12.0,
                        palette.tint_alpha("foreground", 0.55),
                        0.08,
                    ));
                let places = [
                    (28.0_f32, 48.0_f32, 104.0_f32),
                    (262.0, 8.0, 82.0),
                    (78.0, 210.0, 92.0),
                    (328.0, 188.0, 70.0),
                    (198.0, 338.0, 86.0),
                ];
                for (order, icon) in icons.iter().flatten().take(5).enumerate() {
                    let (x, y, size) = places[order];
                    let (x, y, size) = (x * scale, y * scale, size * scale);
                    collage = collage.child(
                        div()
                            .absolute()
                            .left(px(x))
                            .top(px(y))
                            .w(px(size))
                            .h(px(size))
                            .rounded(px(size * 0.24))
                            .bg(palette.hue_alpha(order, 0.55))
                            .p(px(5.))
                            .child(
                                div()
                                    .w_full()
                                    .h_full()
                                    .rounded(px(size * 0.2))
                                    .bg(palette.background())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(app_icon(icon, size * 0.64)),
                            ),
                    );
                }
                collage = collage.child(
                    div()
                        .absolute()
                        .left(px(24. * scale))
                        .top(px(448. * scale))
                        .rounded(px(16. * scale))
                        .border_1()
                        .border_color(accent)
                        .px(px(14. * scale))
                        .py(px(7. * scale))
                        .child(mono(&year.to_string(), 22.0 * scale, accent, 0.0)),
                );
                collage.into_any_element()
            } else {
                div().into_any_element()
            };

            let left = column(px(18.))
                .child(header)
                .child(body(
                    &format!("{year} on {hostname}, by the numbers."),
                    26.0,
                    soft,
                ))
                .child(row(px(row_width)).child(grid));

            if show_collage {
                div()
                    .flex()
                    .items_start()
                    .gap(px(40.))
                    .child(div().w(px(left_width)).child(left))
                    .child(collage)
                    .into_any_element()
            } else {
                left.into_any_element()
            }
        }
    }
}

fn clip_preview(text: &str) -> String {
    let mut chars = text.chars();
    let preview: String = chars.by_ref().take(72).collect();
    if chars.next().is_some() {
        format!("{preview}…")
    } else {
        preview
    }
}

/// The card a heatmap cell reveals on hover: the day, the hour, and what was
/// open while it was ticking.
fn heatmap_popover(day: &HeatmapDay, hour: usize, yearly: bool, palette: &Palette) -> AnyElement {
    let date = day.date.map(full_date).unwrap_or_else(|| day.label.clone());
    let (label, active) = if yearly {
        (
            "All day".to_string(),
            if day.measured {
                format!("{} tracked", span_minutes(day.buckets.iter().sum::<u32>()))
            } else {
                "no screen data".to_string()
            },
        )
    } else {
        let minutes = day.buckets.get(hour).copied().unwrap_or(0);
        (
            hour_label(hour as u8),
            if minutes == 0 {
                "idle".to_string()
            } else {
                format!("{minutes} min active")
            },
        )
    };
    let apps = if day.top_apps.is_empty() {
        "no per-app data".to_string()
    } else {
        day.top_apps
            .iter()
            .map(|(name, seconds)| format!("{name} · {}", span_seconds(*seconds)))
            .collect::<Vec<_>>()
            .join("   ")
    };

    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .p(px(14.))
        .rounded(px(10.))
        .bg(palette.surface())
        .border_1()
        .border_color(palette.accent_alpha(0.4))
        .child(mono(&date, 11.0, palette.muted(), 0.0))
        .child(mono(
            &format!("{label} — {active}"),
            16.0,
            palette.foreground(),
            0.0,
        ))
        .child(mono("TOP APPS", 9.0, palette.muted(), 0.12))
        .child(body(&apps, 13.0, palette.muted()))
        .into_any_element()
}

pub(crate) fn column(gap: gpui::Pixels) -> gpui::Div {
    div().flex().flex_col().gap(gap).max_w(px(1080.))
}

pub(crate) fn row(width: gpui::Pixels) -> gpui::Div {
    div().w(width).pt(px(18.))
}

fn display_layer(text: &str, size: f32, color: Rgba) -> AnyElement {
    div()
        .font_family(DISPLAY)
        .font_weight(gpui::FontWeight::BOLD)
        .text_size(px(size))
        .line_height(px(size * 1.04))
        .text_color(color)
        .w_full()
        .child(mono_join(text))
        .into_any_element()
}

pub(crate) fn display(text: &str, size: f32, color: Rgba) -> AnyElement {
    display_layer(text, size, color)
}

/// A 1–2px red/cyan misregistration behind a hero title, the print-shop
/// version of a shader edge.
fn chroma_display(
    text: &str,
    size: f32,
    color: Rgba,
    palette: &Palette,
    offset: f32,
) -> AnyElement {
    let red = div()
        .absolute()
        .left(px(-offset))
        .top(px(-offset))
        .w_full()
        .opacity(0.55)
        .child(display_layer(text, size, palette.hue_alpha(5, 0.55)))
        .into_any_element();
    let cyan = div()
        .absolute()
        .left(px(offset))
        .top(px(offset))
        .w_full()
        .opacity(0.55)
        .child(display_layer(text, size, palette.hue_alpha(3, 0.55)))
        .into_any_element();
    div()
        .relative()
        .child(red)
        .child(cyan)
        .child(display_layer(text, size, color))
        .into_any_element()
}

fn chroma_mono(text: &str, size: f32, color: Rgba, palette: &Palette, offset: f32) -> AnyElement {
    let red = div()
        .absolute()
        .left(px(-offset))
        .top(px(-offset))
        .child(mono(text, size, palette.hue_alpha(5, 0.5), 0.04))
        .into_any_element();
    let cyan = div()
        .absolute()
        .left(px(offset))
        .top(px(offset))
        .child(mono(text, size, palette.hue_alpha(3, 0.5), 0.04))
        .into_any_element();
    div()
        .relative()
        .child(red)
        .child(cyan)
        .child(mono(text, size, color, 0.04))
        .into_any_element()
}

pub(crate) fn body(text: &str, size: f32, color: Rgba) -> AnyElement {
    div()
        .font_family(DISPLAY)
        .text_size(px(size))
        .line_height(px(size * 1.35))
        .text_color(color)
        .w_full()
        .child(mono_join(text))
        .into_any_element()
}

/// SVG or PNG, whichever the icon theme shipped. GPUI loads SVG through the
/// asset source, which the app wires to the filesystem.
pub(crate) fn app_icon(path: &std::path::Path, size: f32) -> AnyElement {
    let is_svg = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.eq_ignore_ascii_case("svg"))
        .unwrap_or(false);

    if is_svg {
        gpui::svg()
            .path(path.to_string_lossy().to_string())
            .w(px(size))
            .h(px(size))
            .into_any_element()
    } else {
        gpui::img(path.to_path_buf())
            .w(px(size))
            .h(px(size))
            .rounded(px(size * 0.22))
            .into_any_element()
    }
}

pub(crate) fn mono(text: &str, size: f32, color: Rgba, line_gap: f32) -> AnyElement {
    div()
        .font_family(MONO)
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_size(px(size))
        .line_height(px(size * (1.0 + line_gap)))
        .text_color(color)
        .child(mono_join(text))
        .into_any_element()
}

/// GPUI renders `&str` fine, but `SharedString` keeps the call sites uniform.
fn mono_join(text: &str) -> gpui::SharedString {
    gpui::SharedString::from(text.to_string())
}

fn desk_line(
    workspace: &str,
    duration: &str,
    app: &str,
    icon: Option<&std::path::Path>,
    palette: &Palette,
) -> AnyElement {
    let mut detail = div().flex().items_center().gap(px(9.)).child(mono(
        duration,
        18.0,
        palette.foreground(),
        0.0,
    ));

    if !app.is_empty() {
        detail = detail.child(mono("· mostly", 12.0, palette.muted(), 0.0));
        if let Some(icon) = icon {
            detail = detail.child(app_icon(icon, 18.));
        }
        detail = detail.child(
            div()
                .font_family(DISPLAY)
                .text_size(px(18.))
                .text_color(palette.foreground())
                .child(mono_join(app)),
        );
    }

    div()
        .flex()
        .items_center()
        .justify_between()
        .w(px(900.))
        .pb(px(10.))
        .border_b_1()
        .border_color(palette.surface())
        .child(
            div()
                .font_family(DISPLAY)
                .text_size(px(22.))
                .text_color(palette.foreground())
                .child(mono_join(workspace)),
        )
        .child(detail)
        .into_any_element()
}

pub(crate) fn stat_line(label: &str, value: &str, palette: &Palette) -> AnyElement {
    stat_line_w(label, value, 820.0, palette)
}

fn stat_line_w(label: &str, value: &str, width: f32, palette: &Palette) -> AnyElement {
    div()
        .flex()
        .items_end()
        .justify_between()
        .w(px(width))
        .pb(px(12.))
        .border_b_1()
        .border_color(palette.surface())
        .child(
            div()
                .font_family(DISPLAY)
                .text_size(px(22.))
                .text_color(palette.muted())
                .child(mono_join(label)),
        )
        .child(mono(value, 24.0, palette.foreground(), 0.0))
        .into_any_element()
}

pub(crate) fn figure(
    target: u64,
    label: &str,
    color: Rgba,
    palette: &Palette,
    order: usize,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(counted(target, 56.0, color, order * 10 + 1, thousands))
        .child(mono(label, 14.0, palette.muted(), 0.08))
        .into_any_element()
}

/// Counts from zero to `target` once, then stays put.
pub(crate) fn counted(
    target: u64,
    size: f32,
    color: Rgba,
    salt: usize,
    format: impl Fn(u64) -> String + 'static,
) -> AnyElement {
    div()
        .with_animation(
            gpui::ElementId::named_usize("count", salt),
            Animation::new(Duration::from_millis(700)).with_easing(gpui::ease_out_quint()),
            move |element, delta| {
                let shown = (target as f64 * delta as f64).round() as u64;
                element.child(mono(&format(shown), size, color, 0.02))
            },
        )
        .into_any_element()
}

/// Fades one row in slightly after the row above it.
pub(crate) fn staged(content: AnyElement, slide: usize, order: usize) -> AnyElement {
    div()
        .child(content)
        .with_animation(
            gpui::ElementId::named_usize("stage", slide * 100 + order),
            Animation::new(Duration::from_millis(880)),
            move |element, delta| {
                let shifted = (delta * 1.6 - order as f32 * 0.10).clamp(0.0, 1.0);
                element.opacity(0.25 + 0.75 * shifted)
            },
        )
        .into_any_element()
}

pub(crate) fn bar(
    label: &str,
    value: &str,
    fraction: f32,
    color: Rgba,
    palette: &Palette,
    icon: Option<&std::path::Path>,
) -> AnyElement {
    let leading = match icon {
        Some(path) => app_icon(path, 32.),
        None => div()
            .w(px(32.))
            .h(px(32.))
            .rounded(px(7.))
            .bg(color)
            .flex()
            .items_center()
            .justify_center()
            .child(mono(
                &label.chars().next().unwrap_or('?').to_string(),
                14.0,
                palette.background(),
                0.0,
            ))
            .into_any_element(),
    };

    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .w(px(880.))
        .child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .child(leading)
                        .child(
                            div()
                                .font_family(DISPLAY)
                                .text_size(px(24.))
                                .text_color(palette.foreground())
                                .child(mono_join(label)),
                        ),
                )
                .child(mono(value, 18.0, palette.muted(), 0.0)),
        )
        .child(
            div()
                .h(px(8.))
                .w_full()
                .rounded_full()
                .bg(palette.surface())
                .child(
                    div()
                        .h_full()
                        .w(px((880.0 * fraction).max(6.0)))
                        .rounded_full()
                        .bg(color),
                ),
        )
        .into_any_element()
}

/// `2h 18m` back into seconds, for the bar widths.
fn parse_span(span: &str) -> Option<u64> {
    let mut seconds = 0;
    let mut number = String::new();
    for ch in span.chars() {
        if ch.is_ascii_digit() {
            number.push(ch);
            continue;
        }
        if number.is_empty() {
            continue;
        }
        let value: u64 = number.parse().ok()?;
        number.clear();
        seconds += match ch {
            'd' => value * 86_400,
            'h' => value * 3_600,
            'm' => value * 60,
            's' => value,
            _ => 0,
        };
    }
    Some(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_human_spans_back_to_seconds() {
        assert_eq!(parse_span("2h 18m"), Some(8_280));
        assert_eq!(parse_span("45m"), Some(2_700));
        assert_eq!(parse_span(""), Some(0));
    }

    #[test]
    fn small_decks_show_every_dot() {
        let slots = dot_slots(9, 19, MAX_DOTS);
        assert_eq!(slots.len(), 19);
        assert!(slots.iter().all(|slot| matches!(slot, DotSlot::Dot(_))));
    }

    #[test]
    fn long_decks_never_lose_the_current_slide() {
        for total in [21, 24, 40, 100] {
            for index in 0..total {
                let slots = dot_slots(index, total, MAX_DOTS);
                let dots = slots
                    .iter()
                    .filter_map(|slot| match slot {
                        DotSlot::Dot(dot) => Some(*dot),
                        DotSlot::Gap => None,
                    })
                    .collect::<Vec<_>>();

                assert!(
                    dots.len() <= MAX_DOTS,
                    "{index}/{total} grew to {}",
                    dots.len()
                );
                assert!(dots.contains(&index), "{index}/{total} lost the active dot");
                assert_eq!(dots.first(), Some(&0));
                assert_eq!(dots.last(), Some(&(total - 1)));
            }
        }
    }

    #[test]
    fn story_segment_fills_in_six_seconds() {
        let mut progress = 0.0;
        let mut ticks = 0;
        loop {
            let (next, done) = advance_progress(progress);
            progress = next;
            ticks += 1;
            if done {
                break;
            }
            assert!(ticks < 1_000, "progress never reached 1.0");
        }
        assert!((progress - 1.0).abs() < f32::EPSILON);
        assert_eq!(
            ticks,
            (AUTOPLAY_SECONDS * 1000.0 / TICK_MILLIS as f32) as usize
        );
    }
}
