mod cli;
mod export;
mod onboarding;
mod slides;
mod theme;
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
    let start = args
        .windows(2)
        .find(|pair| pair[0] == "--slide")
        .and_then(|pair| pair[1].parse::<usize>().ok())
        .map(|slide| slide.saturating_sub(1))
        .unwrap_or(0);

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
            let (every, format) = export_choice(&args);

            let result = match kind {
                "week" | "month" => match cli::parse_period(kind, value) {
                    Ok(period) => {
                        let store = Store::discover();
                        let summary = summary::load(&store, period);
                        if every {
                            export::write_period_all(&summary, &palette, &out)
                        } else {
                            export::write_period_format(&summary, &palette, &out, format)
                                .map(|path| vec![path])
                        }
                    }
                    Err(error) => {
                        eprintln!("{error}");
                        std::process::exit(2);
                    }
                },
                "year" => {
                    let wrapped = Wrapped::load(&paths);
                    if every {
                        export::write_all(&wrapped, &palette, &out)
                    } else {
                        export::write_format(&wrapped, &palette, &out, format)
                            .map(|path| vec![path])
                    }
                }
                other => {
                    eprintln!("unknown period `{other}`; use week, month or year");
                    std::process::exit(2);
                }
            };
            match result {
                Ok(paths) => {
                    for path in paths {
                        println!("{}", path.display());
                    }
                }
                Err(error) => eprintln!("export failed: {error}"),
            }
            return;
        }

        let (slides, badge, studio) = match kind {
            "week" | "month" => match cli::parse_period(kind, value) {
                Ok(period) => {
                    let store = Store::discover();
                    let summary = summary::load(&store, period);
                    (
                        slides::build_period(&paths, period, &slides::user_name()),
                        slides::period_badge(&paths, period),
                        Some(export::bundle_period(&summary, &palette)),
                    )
                }
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(2);
                }
            },
            "year" => {
                let wrapped = Wrapped::load(&paths);
                (
                    slides::build(&wrapped, &paths),
                    None,
                    Some(export::bundle_year(&wrapped, &palette)),
                )
            }
            other => {
                eprintln!("unknown period `{other}`; use week, month or year");
                std::process::exit(2);
            }
        };
        run_deck(slides, palette, start, badge, windowed, studio);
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
        let (every, format) = export_choice(&args);
        let result = if every {
            export::write_all(&wrapped, &palette, &out)
        } else {
            export::write_format(&wrapped, &palette, &out, format).map(|path| vec![path])
        };
        match result {
            Ok(paths) => {
                for path in paths {
                    println!("{}", path.display());
                }
            }
            Err(error) => eprintln!("export failed: {error}"),
        }
        return;
    }

    let studio = Some(export::bundle_year(&wrapped, &palette));
    let slides = slides::build(&wrapped, &paths);
    run_deck(slides, palette, start, None, windowed, studio);
}

/// `--format` parsing shared by both export paths. `all` is not a `Format`
/// variant, so it gets its own bool.
fn export_choice(args: &[String]) -> (bool, export::Format) {
    let raw = args
        .iter()
        .position(|arg| arg == "--format")
        .and_then(|index| args.get(index + 1))
        .map(String::as_str);
    if raw
        .map(|value| value.eq_ignore_ascii_case("all"))
        .unwrap_or(false)
    {
        return (true, export::Format::Banner);
    }
    match raw {
        Some(value) => match export::Format::from_arg(value) {
            Some(format) => (false, format),
            None => {
                eprintln!("unknown format `{value}`; use story, square, banner, terminal or all");
                std::process::exit(2);
            }
        },
        None => (false, export::Format::Banner),
    }
}

fn run_deck(
    slides: Vec<Slide>,
    palette: theme::Palette,
    start: usize,
    badge: Option<String>,
    windowed: bool,
    studio: Option<export::ShareBundle>,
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
                        let deck = cx.new(|cx| {
                            view::Deck::new(slides, palette.clone(), start, badge, studio, cx)
                        });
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
