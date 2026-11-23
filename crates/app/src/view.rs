use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    div, linear_color_stop, linear_gradient, px, transparent_black, Animation, AnimationExt as _,
    AnyElement, Context, FocusHandle, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent,
    Render, Rgba, Task, Window,
};

use crate::slides::{HeatmapDay, Slide};
use crate::theme::Palette;
use your_omarchy_core::text::{full_date, hour_label, span_seconds, thousands};

const DISPLAY: &str = "iA Writer Quattro S";
const MONO: &str = "JetBrainsMono Nerd Font";

/// One segment of the story bar fills over this long, then the deck advances.
const AUTOPLAY_SECONDS: f32 = 6.0;
/// The ticker redraws the filling segment at this cadence.
const TICK_MILLIS: u64 = 50;

#[derive(Clone, Copy, Default, PartialEq)]
struct HoverState {
    /// (column, hour) of the heatmap cell under the pointer.
    heatmap: Option<(usize, usize)>,
    /// Index of the spine event under the pointer.
    spine: Option<usize>,
}

pub struct Deck {
    slides: Vec<Slide>,
    index: usize,
    palette: Palette,
    focus: FocusHandle,
    badge: Option<String>,
    autoplay: bool,
    /// How much of the current segment has filled, 0.0..=1.0.
    progress: f32,
    /// A held space bar pauses without losing the autoplay setting.
    space_held: bool,
    hover: HoverState,
    ticker: Option<Task<()>>,
    /// Bumped whenever the ticker is replaced, so the old loop stops itself.
    generation: u64,
}

impl Deck {
    pub fn new(
        slides: Vec<Slide>,
        palette: Palette,
        start: usize,
        badge: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let index = start.min(slides.len().saturating_sub(1));
        let mut deck = Self {
            slides,
            index,
            palette,
            focus: cx.focus_handle(),
            badge,
            autoplay: true,
            progress: 0.0,
            space_held: false,
            hover: HoverState::default(),
            ticker: None,
            generation: 0,
        };
        deck.restart_ticker(cx);
        deck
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

    fn toggle_autoplay(&mut self, cx: &mut Context<Self>) {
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
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette.clone();
        let accent = palette.hue(self.index);
        let total = self.slides.len();
        let index = self.index;
        let content = render_slide(&self.slides[index], &palette, index, self.hover, cx);

        div()
            .id("deck")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(palette.background())
            .text_color(palette.foreground())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|deck, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "right" | "down" | "pagedown" | "l" | "j" | "n" => deck.next(cx),
                    "left" | "up" | "pageup" | "h" | "k" => deck.prev(cx),
                    "space" => {
                        if deck.autoplay {
                            deck.pause_with_space(cx);
                        } else {
                            deck.next(cx);
                        }
                    }
                    "p" => deck.toggle_autoplay(cx),
                    "escape" | "q" => window.remove_window(),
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
                    // The left half steps back, the right half moves on.
                    if event.position.x < window.viewport_size().width * 0.5 {
                        deck.prev(cx);
                    } else {
                        deck.next(cx);
                    }
                }),
            )
            .child(backdrop(&palette, accent))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .size_full()
                    .px(px(104.))
                    .pt(px(76.))
                    .pb(px(56.))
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
                    ))
                    .child(
                        div().flex().flex_col().flex_grow().justify_center().child(
                            div()
                                .child(content)
                                .with_animation(
                                    gpui::ElementId::named_usize("slide", index),
                                    Animation::new(Duration::from_millis(380))
                                        .with_easing(gpui::ease_out_quint()),
                                    |element, delta| element.ml(px((1.0 - delta) * 90.0)),
                                )
                                .into_any_element(),
                        ),
                    )
                    .child(footer(
                        index,
                        total,
                        &palette,
                        self.badge.as_deref(),
                        self.autoplay,
                    )),
            )
    }
}

/// The ambient wash behind the deck. Three translucent gradients over the
/// palette's background keep the slides from sitting on a flat rectangle.
fn backdrop(palette: &Palette, accent: Rgba) -> AnyElement {
    let wash = linear_gradient(
        118.,
        linear_color_stop(palette.surface_alpha(0.55), 0.0),
        linear_color_stop(transparent_black(), 0.92),
    );
    let glow = linear_gradient(
        300.,
        linear_color_stop(Rgba { a: 0.16, ..accent }, 0.0),
        linear_color_stop(transparent_black(), 0.72),
    );
    let counter = linear_gradient(
        26.,
        linear_color_stop(palette.hue_alpha(3, 0.10), 0.0),
        linear_color_stop(transparent_black(), 0.62),
    );
    let depth = linear_gradient(
        0.,
        linear_color_stop(transparent_black(), 0.0),
        linear_color_stop(palette.background_alpha(0.85), 1.0),
    );

    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .child(div().absolute().inset_0().bg(wash))
        .child(div().absolute().inset_0().bg(glow))
        .child(div().absolute().inset_0().bg(counter))
        .child(div().absolute().inset_0().bg(depth))
        .into_any_element()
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
    let hint = if index + 1 == total {
        "esc closes · p restarts autoplay"
    } else if autoplay {
        "space pauses · p toggles · click the edges"
    } else {
        "click the edges · p plays"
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
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .children((0..total.min(16)).map(|dot| {
                    div()
                        .w(px(if dot == index { 22. } else { 8. }))
                        .h(px(3.))
                        .rounded_full()
                        .bg(if dot == index {
                            palette.accent()
                        } else {
                            palette.surface()
                        })
                })),
        )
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
            .child(mono(&year.to_string(), 208.0, accent, 0.04))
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
                &format!("And {apps} desktop apps still fighting for a spot in the launcher."),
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
        } => column(px(18.))
            .child(body("The day you moved in:", 26.0, soft))
            .child(counted(*count, 140.0, accent, index, |value| {
                format!("{} packages", thousands(value))
            }))
            .child(body(
                &format!("{date}. Nothing since has come close."),
                24.0,
                soft,
            ))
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
            top,
            languages,
            last,
        } => {
            let mut list = column(px(12.));
            for (order, (name, count)) in top.iter().enumerate() {
                list = list.child(staged(
                    stat_line(name, &format!("{count} commits"), palette),
                    index,
                    order,
                ));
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
                    &format!("across {repos} repos. Your last one landed {last}."),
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
                    stat_line_w(name, &format!("{count}"), 340.0, palette),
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
                            "user services",
                            palette.hue(index + 2),
                            palette,
                            index + 2,
                        ))
                        .child(figure(
                            *fonts,
                            "fonts installed",
                            palette.hue(index + 3),
                            palette,
                            index + 3,
                        )),
                ),
            )
            .into_any_element(),

        Slide::Clipboard {
            items,
            images,
            domains,
        } => {
            let mut list = column(px(8.));
            for (order, (host, count)) in domains.iter().enumerate() {
                list = list.child(staged(
                    stat_line(host, &format!("{count}×"), palette),
                    index,
                    order,
                ));
            }
            column(px(18.))
                .child(body("Things you copied:", 26.0, soft))
                .child(counted(*items, 132.0, accent, index, thousands))
                .child(body(
                    &format!("of the last 500 kept. {images} of them were screenshots."),
                    24.0,
                    soft,
                ))
                .child(row(px(820.)).child(list))
                .into_any_element()
        }

        Slide::FirstPlugin { name, author, date } => column(px(16.))
            .child(body("The oldest plugin still installed:", 26.0, soft))
            .child(display(name, 112.0, accent))
            .child(body(
                &format!("{author} · {date}. It would not be the last."),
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
        } => {
            let cell = if *days_as_rows { 26.0 } else { 16.0 };
            let gap = 2.0;

            let cell_at = |minutes: u32, column: usize, hour: usize, cx: &mut Context<Deck>| {
                let intensity = (minutes as f32 / *max as f32).powf(0.55);
                let hovered = hover.heatmap == Some((column, hour));
                div()
                    .id(("heatmap-cell", column * 24 + hour))
                    .w(px(cell))
                    .h(px(cell))
                    .rounded(px(3.))
                    .cursor_pointer()
                    .bg(if hovered {
                        palette.hue(index)
                    } else if minutes == 0 {
                        palette.surface()
                    } else {
                        palette.accent_alpha(0.16 + 0.84 * intensity)
                    })
                    .on_hover(cx.listener(move |deck, hovered: &bool, _window, cx| {
                        deck.set_heatmap_hover((column, hour), *hovered, cx);
                    }))
            };

            let grid = if *days_as_rows {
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
                            cx,
                        ));
                    }
                    rows = rows.child(line);
                }
                rows
            } else {
                let mut rows = div().flex().flex_col().gap(px(gap));
                for hour in 0..24usize {
                    let mut line = div().flex().flex_row().gap(px(gap));
                    for (column, day) in columns.iter().enumerate() {
                        line = line.child(cell_at(
                            day.buckets.get(hour).copied().unwrap_or(0),
                            column,
                            hour,
                            cx,
                        ));
                    }
                    rows = rows.child(line);
                }
                rows
            };

            let grid_width = if *days_as_rows {
                52.0 + gap + 24.0 * (cell + gap)
            } else {
                42.0 + 12.0 + columns.len() as f32 * (cell + gap)
            };

            let mut side = div().flex().flex_col().gap(px(12.)).w(px(360.));
            side = side
                .child(display(title, 52.0, palette.foreground()))
                .child(mono(total, 88.0, accent, 0.0))
                .child(body("awake, hour by hour.", 22.0, soft))
                .child(div().pt(px(10.)).child(mono(
                    &format!("busiest {busiest}"),
                    13.0,
                    soft,
                    0.0,
                )));

            if let Some((column, hour)) = hover.heatmap {
                if let Some(day) = columns.get(column) {
                    side = side.child(div().pt(px(8.)).child(heatmap_popover(day, hour, palette)));
                }
            }

            let grid_block = if *days_as_rows {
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
                                if *days_as_rows {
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
                .child(body("in front of the screen.", 26.0, soft))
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

        Slide::Terminal { rows, commands } => {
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
                .child(body(
                    "The ones you reached for without thinking.",
                    24.0,
                    soft,
                ))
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
            binds,
            edits,
        } => column(px(20.))
            .child(body("And the look you landed on:", 26.0, soft))
            .child(display(theme, 132.0, accent))
            .child(
                row(px(820.))
                    .child(staged(stat_line("Themes tried", themes, palette), index, 0))
                    .child(staged(
                        stat_line("Custom keybinds", binds, palette),
                        index,
                        1,
                    ))
                    .child(staged(
                        stat_line("Config files edited", edits, palette),
                        index,
                        2,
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
            let width = 1240.0;
            let middle = 150.0;
            let count = events.len().max(1);
            let mut timeline = div().relative().w(px(width)).h(px(300.)).child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(middle))
                    .w_full()
                    .h(px(1.))
                    .bg(palette.surface()),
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
                            .left(px(x - 12.))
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
                            .left(px((x - 82.).max(0.)))
                            .w(px(164.))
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

        Slide::PeriodCover { big, label, sub } => column(px(16.))
            .child(mono(big, 180.0, accent, 0.02))
            .child(display(label, 64.0, palette.foreground()))
            .child(body(sub, 26.0, soft))
            .into_any_element(),

        Slide::Count {
            value,
            unit,
            caption,
        } => {
            let suffix = unit.clone();
            column(px(18.))
                .child(counted(*value, 132.0, accent, index, move |count| {
                    format!("{} {}", thousands(count), suffix)
                }))
                .child(body(caption, 26.0, soft))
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

        Slide::Finale {
            rows,
            year,
            hostname,
        } => {
            let mut grid = column(px(10.));
            for (order, (label, value)) in rows.iter().enumerate() {
                grid = grid.child(staged(stat_line(label, value, palette), index, order));
            }
            column(px(26.))
                .child(display("That's a wrap.", 118.0, palette.foreground()))
                .child(body(
                    &format!("{year} on {hostname}, by the numbers."),
                    26.0,
                    soft,
                ))
                .child(row(px(760.)).child(grid))
                .into_any_element()
        }
    }
}

/// The card a heatmap cell reveals on hover: the day, the hour, and what was
/// open while it was ticking.
fn heatmap_popover(day: &HeatmapDay, hour: usize, palette: &Palette) -> AnyElement {
    let date = day.date.map(full_date).unwrap_or_else(|| day.label.clone());
    let minutes = day.buckets.get(hour).copied().unwrap_or(0);
    let active = if minutes == 0 {
        "idle".to_string()
    } else {
        format!("{minutes} min active")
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
            &format!("{} — {active}", hour_label(hour as u8)),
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

pub(crate) fn display(text: &str, size: f32, color: Rgba) -> AnyElement {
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
        Some(path) => gpui::img(path.to_path_buf())
            .w(px(32.))
            .h(px(32.))
            .rounded(px(7.))
            .into_any_element(),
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
