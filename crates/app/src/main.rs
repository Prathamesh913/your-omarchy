mod cli;
mod export;
mod onboarding;
mod slides;
mod theme;
mod tui;
mod view;

use gpui::prelude::*;
use gpui::{px, size, App, Application, Bounds, WindowBounds, WindowOptions};
use slides::Slide;
use your_omarchy_core::store::Store;
use your_omarchy_core::{summary, Paths, Wrapped};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let command = args.get(1).map(String::as_str);
    let paths = Paths::discover();

    if matches!(command, Some("help") | Some("--help") | Some("-h")) {
        print!("{}", cli::usage());
        return;
    }

    if command == Some("notify") {
        print!("{}", cli::notify_week(&paths));
        return;
    }

    let store = Store::discover();
    let wants_setup = command == Some("setup");
    let first_run = command.is_none() && !store.onboarded();
    if wants_setup || first_run {
        let palette = theme::Palette::load(&paths);
        run_onboarding(paths.clone(), palette);
        return;
    }

    if command == Some("backfill") {
        let store = Store::discover();
        print!("{}", cli::run_backfill(&paths, &store));
        return;
    }

    let palette = theme::Palette::load(&paths);
    let windowed = args.iter().any(|arg| arg == "--windowed");
    let terminal_mode = args.iter().any(|arg| arg == "--cli" || arg == "--tui");
    let start = args
        .windows(2)
        .find(|pair| pair[0] == "--slide")
        .and_then(|pair| pair[1].parse::<usize>().ok())
        .map(|slide| slide.saturating_sub(1))
        .unwrap_or(0);

    if command == Some("tui") {
        let kind = args.get(2).map(String::as_str).unwrap_or("year");
        let value = args
            .iter()
            .position(|arg| arg == "--period")
            .and_then(|index| args.get(index + 1))
            .map(String::as_str);
        let slides = match kind {
            "week" | "month" => match cli::parse_period(kind, value) {
                Ok(period) => slides::build_period(&paths, period, &slides::user_name()),
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(2);
                }
            },
            "year" => {
                let wrapped = Wrapped::load(&paths);
                slides::build(&wrapped, &paths)
            }
            other => {
                eprintln!("unknown period `{other}`; use week, month or year");
                std::process::exit(2);
            }
        };
        run_tui(slides, &palette, start);
        return;
    }

    if command == Some("recap") {
        let kind = args.get(2).map(String::as_str).unwrap_or("year");
        let value = args
            .iter()
            .position(|arg| arg == "--period")
            .and_then(|index| args.get(index + 1))
            .map(String::as_str);

        if let Some(index) = args.iter().position(|arg| arg == "--export") {
            let out = args
                .get(index + 1)
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from("your-omarchy"));
            let result = match kind {
                "week" | "month" => match cli::parse_period(kind, value) {
                    Ok(period) => {
                        let store = Store::discover();
                        let summary = summary::load(&store, period);
                        export::write_period(&summary, &palette, &out)
                    }
                    Err(error) => {
                        eprintln!("{error}");
                        std::process::exit(2);
                    }
                },
                "year" => export::write(&Wrapped::load(&paths), &palette, &out),
                other => {
                    eprintln!("unknown period `{other}`; use week, month or year");
                    std::process::exit(2);
                }
            };
            match result {
                Ok(path) => println!("{}", path.display()),
                Err(error) => eprintln!("export failed: {error}"),
            }
            return;
        }

        let (slides, badge) = match kind {
            "week" | "month" => match cli::parse_period(kind, value) {
                Ok(period) => (
                    slides::build_period(&paths, period, &slides::user_name()),
                    slides::period_badge(&paths, period),
                ),
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(2);
                }
            },
            "year" => {
                let wrapped = Wrapped::load(&paths);
                (slides::build(&wrapped, &paths), None)
            }
            other => {
                eprintln!("unknown period `{other}`; use week, month or year");
                std::process::exit(2);
            }
        };
        run_tui_or_deck(slides, palette, start, badge, windowed, terminal_mode);
        return;
    }

    let wrapped = Wrapped::load(&paths);

    if command == Some("doctor") {
        let store = Store::discover();
        print!("{}", cli::doctor(&paths, &wrapped, &store));
        return;
    }

    if let Some(index) = args.iter().position(|arg| arg == "--export") {
        let out = args
            .get(index + 1)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("your-omarchy"));
        match export::write(&wrapped, &palette, &out) {
            Ok(path) => println!("{}", path.display()),
            Err(error) => eprintln!("export failed: {error}"),
        }
        return;
    }

    let slides = slides::build(&wrapped, &paths);
    run_tui_or_deck(slides, palette, start, None, windowed, terminal_mode);
}

fn run_tui_or_deck(
    slides: Vec<Slide>,
    palette: theme::Palette,
    start: usize,
    badge: Option<String>,
    windowed: bool,
    terminal_mode: bool,
) {
    if terminal_mode {
        run_tui(slides, &palette, start);
    } else {
        run_deck(slides, palette, start, badge, windowed);
    }
}

fn run_tui(slides: Vec<Slide>, palette: &theme::Palette, start: usize) {
    if let Err(error) = tui::run(&slides, palette, start) {
        eprintln!("tui failed: {error}");
    }
}

fn run_deck(
    slides: Vec<Slide>,
    palette: theme::Palette,
    start: usize,
    badge: Option<String>,
    windowed: bool,
) {
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
        let deck = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(if windowed {
                        WindowBounds::Windowed(bounds)
                    } else {
                        WindowBounds::Fullscreen(bounds)
                    }),
                    app_id: Some("your-omarchy".into()),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some("Your Omarchy".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                {
                    let palette = palette.clone();
                    move |window, cx| {
                        let deck =
                            cx.new(|cx| view::Deck::new(slides, palette.clone(), start, badge, cx));
                        let focus = deck.read(cx).focus_handle();
                        window.focus(&focus);
                        deck
                    }
                },
            )
            .expect("open window");
        let _ = deck;

        cx.activate(true);
    });
}

fn run_onboarding(paths: Paths, palette: theme::Palette) {
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1180.), px(820.)), cx);
        let view = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Fullscreen(bounds)),
                    app_id: Some("your-omarchy".into()),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some("Your Omarchy — setup".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |window, cx| {
                    let view = cx.new(|cx| onboarding::Onboarding::new(paths, palette, cx));
                    let focus = view.read(cx).focus_handle();
                    window.focus(&focus);
                    view
                },
            )
            .expect("open window");
        let _ = view;
        cx.activate(true);
    });
}
