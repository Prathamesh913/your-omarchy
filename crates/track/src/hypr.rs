//! Keeps a connection to Hyprland's event socket alive across reloads. The
//! daemon never polls: it blocks on the socket and only reconnects when the
//! stream drops, backing off so a broken compositor cannot spin the CPU.

use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use crate::Signal;

const MIN_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
/// A connection that lived this long was healthy; a reload deserves a quick retry.
const STABLE: Duration = Duration::from_secs(10);

pub fn watch(tx: Sender<Signal>) {
    thread::spawn(move || {
        let mut backoff = MIN_BACKOFF;
        loop {
            let Some(path) = socket_path() else {
                thread::sleep(backoff);
                backoff = grow(backoff);
                continue;
            };

            if let Ok(stream) = UnixStream::connect(&path) {
                eprintln!("your-omarchy-track: listening on {}", path.display());
                let connected = Instant::now();
                for line in BufReader::new(stream).lines() {
                    match line {
                        Ok(line) => {
                            if tx.send(Signal::Hypr(line)).is_err() {
                                return;
                            }
                        }
                        Err(_) => break,
                    }
                }

                // Hyprland reloaded or exited. Close open intervals, then wait
                // before trying again so a hot-reload is not a busy loop.
                let _ = tx.send(Signal::HyprDown);
                let pause = if connected.elapsed() >= STABLE {
                    MIN_BACKOFF
                } else {
                    backoff
                };
                eprintln!(
                    "your-omarchy-track: Hyprland socket closed, reconnecting in {}s",
                    pause.as_secs()
                );
                thread::sleep(pause);
                backoff = grow(pause);
                continue;
            }

            thread::sleep(backoff);
            backoff = grow(backoff);
        }
    });
}

fn grow(backoff: Duration) -> Duration {
    (backoff * 2).min(MAX_BACKOFF)
}

/// One-shot read of the workspace the user is on when the daemon starts.
/// Hyprland only announces workspace *changes*, so without this a session that
/// never leaves workspace 1 would have no workspace dwell at all.
pub fn active_workspace() -> Option<String> {
    let value = json_query(&["activeworkspace", "-j"])?;
    let name = value.get("name")?.as_str()?.trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// One-shot read of the focused window, used when the user comes back from
/// idle: the session was closed while locked, and Hyprland may not re-announce
/// an unchanged window.
pub fn active_window() -> Option<(String, String)> {
    let value = json_query(&["activewindow", "-j"])?;
    let class = value.get("class")?.as_str()?.trim().to_string();
    if class.is_empty() {
        return None;
    }
    let title = value
        .get("title")
        .and_then(|title| title.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    Some((class, title))
}

fn json_query(args: &[&str]) -> Option<serde_json::Value> {
    let output = std::process::Command::new("hyprctl")
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}

fn socket_path() -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let signature = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    let path = std::path::Path::new(&runtime)
        .join("hypr")
        .join(signature)
        .join(".socket2.sock");
    path.exists().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_doubles_until_the_cap() {
        let mut backoff = MIN_BACKOFF;
        for _ in 0..10 {
            backoff = grow(backoff);
        }
        assert_eq!(backoff, MAX_BACKOFF);
    }
}
