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

    let palette = theme::Palette::load(&paths);
    let windowed = args.iter().any(|arg| arg == "--windowed");
    let requested_terminal = args.iter().any(|arg| arg == "--cli" || arg == "--tui");
    let headless = !wayland_available();
    let terminal_mode = requested_terminal || headless;
    let start = args
        .windows(2)
        .find(|pair| pair[0] == "--slide")
        .and_then(|pair| pair[1].parse::<usize>().ok())
        .map(|slide| slide.saturating_sub(1))
        .unwrap_or(0);

    let store = Store::discover();
    let wants_setup = command == Some("setup");
    let first_run = command.is_none() && !store.onboarded();
    if wants_setup || first_run {
        if headless {
            if !requested_terminal {
                announce_terminal_fallback();
            }
            let wrapped = Wrapped::load(&paths);
            let slides = slides::build(&wrapped, &paths);
            run_tui(slides, &palette, start);
        } else {
            run_onboarding(paths.clone(), palette);
        }
        return;
    }

    if command == Some("backfill") {
        let store = Store::discover();
        print!("{}", cli::run_backfill(&paths, &store));
        return;
    }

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
        let kind = args
            .get(2)
            .map(String::as_str)
            .unwrap_or("year")
            .to_string();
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

            let result = match kind.as_str() {
                "week" | "month" => match cli::parse_period(&kind, value) {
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

        // Fail on a bad period before a window opens; collect off the UI thread.
        let period = match kind.as_str() {
            "week" | "month" => match cli::parse_period(&kind, value) {
                Ok(period) => Some(period),
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(2);
                }
            },
            "year" => None,
            other => {
                eprintln!("unknown period `{other}`; use week, month or year");
                std::process::exit(2);
            }
        };
        if terminal_mode {
            if headless && !requested_terminal {
                announce_terminal_fallback();
            }
            let slides = match period {
                Some(period) => slides::build_period(&paths, period, &slides::user_name()),
                None => {
                    let wrapped = Wrapped::load(&paths);
                    slides::build(&wrapped, &paths)
                }
            };
            run_tui(slides, &palette, start);
            return;
        }

        let deck_paths = paths.clone();
        let deck_palette = palette.clone();
        run_deck(palette, start, windowed, move || match period {
            Some(period) => {
                let store = Store::discover();
                let summary = summary::load(&store, period);
                (
                    slides::build_period(&deck_paths, period, &slides::user_name()),
                    slides::period_badge(&deck_paths, period),
                    Some(export::bundle_period(&summary, &deck_palette)),
                )
            }
            None => {
                let wrapped = Wrapped::load(&deck_paths);
                (
                    slides::build(&wrapped, &deck_paths),
                    None,
                    Some(export::bundle_year(&wrapped, &deck_palette)),
                )
            }
        });
        return;
    }

    if command == Some("doctor") {
        let wrapped = Wrapped::load(&paths);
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
        let wrapped = Wrapped::load(&paths);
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

    if terminal_mode {
        if headless && !requested_terminal {
            announce_terminal_fallback();
        }
        let wrapped = Wrapped::load(&paths);
        let slides = slides::build(&wrapped, &paths);
        run_tui(slides, &palette, start);
        return;
    }

    let deck_paths = paths.clone();
    let deck_palette = palette.clone();
    run_deck(palette, start, windowed, move || {
        let wrapped = Wrapped::load(&deck_paths);
        (
            slides::build(&wrapped, &deck_paths),
            None,
            Some(export::bundle_year(&wrapped, &deck_palette)),
        )
    });
}

fn announce_terminal_fallback() {
    eprintln!(
        "your-omarchy: no Wayland display detected ($WAYLAND_DISPLAY unset); \
         running in terminal mode."
    );
}

/// GPUI needs a compositor. Check for a Wayland display, and under SSH make
/// sure the advertised socket actually exists before trying to open a window.
fn wayland_available() -> bool {
    let Ok(display) = std::env::var("WAYLAND_DISPLAY") else {
        return false;
    };
    if display.trim().is_empty() {
        return false;
    }

    let ssh = std::env::var_os("SSH_CONNECTION").is_some() || std::env::var_os("SSH_TTY").is_some();
    if !ssh {
        return true;
    }

    let display = std::path::PathBuf::from(display);
    let socket = if display.is_absolute() {
        display
    } else if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        std::path::PathBuf::from(runtime).join(display)
    } else {
        return false;
    };
    socket.exists()
}

fn run_tui(slides: Vec<Slide>, palette: &theme::Palette, start: usize) {
    if let Err(error) = tui::run(&slides, palette, start) {
        eprintln!("tui failed: {error}");
    }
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

/// Open the window immediately, then collect and swap in the slides. The
/// collectors can take a second or two on a real machine; the frame should not.
fn run_deck(
    palette: theme::Palette,
    start: usize,
    windowed: bool,
    load: impl FnOnce() -> (Vec<Slide>, Option<String>, Option<export::ShareBundle>) + Send + 'static,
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
                        let deck = cx.new(|cx| view::Deck::loading(palette, cx));
                        let focus = deck.read(cx).focus_handle();
                        window.focus(&focus);
                        deck
                    }
                },
            )
            .expect("open window");

        cx.activate(true);

        let worker = cx.background_executor().spawn(async move { load() });
        cx.spawn(async move |cx| {
            let (slides, badge, studio) = worker.await;
            deck.update(cx, |deck, _window, cx| {
                deck.set_slides(slides, badge, studio, start, cx)
            })
            .ok();
        })
        .detach();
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
