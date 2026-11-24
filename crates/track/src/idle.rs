//! Idle detection without polling. logind emits `PropertiesChanged` on the
//! session object when `IdleHint` or `LockedHint` flips, so the tracker can
//! sleep until the user actually stops working instead of waking every five
//! seconds to ask `loginctl`.

use std::collections::HashMap;
use std::process::Command;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::MatchRule;

use crate::Signal;

/// logind reports sessions as `(id, uid, user, seat, object_path)`.
type SessionEntry = (String, u32, String, String, OwnedObjectPath);

pub fn watch(tx: Sender<Signal>) {
    thread::spawn(move || loop {
        match listen(&tx) {
            Ok(()) => thread::sleep(Duration::from_secs(5)),
            Err(error) => {
                eprintln!(
                    "your-omarchy-track: logind DBus unavailable ({error}); \
                     falling back to 60s loginctl polling"
                );
                poll(&tx);
            }
        }
    });
}

fn listen(tx: &Sender<Signal>) -> zbus::Result<()> {
    let connection = Connection::system()?;
    let manager = Proxy::new(
        &connection,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )?;
    let session = find_session(&manager)?;
    let session_proxy = Proxy::new(
        &connection,
        "org.freedesktop.login1",
        session.as_str(),
        "org.freedesktop.login1.Session",
    )?;

    let mut idle_hint = read_hint(&session_proxy, "IdleHint");
    let mut locked_hint = read_hint(&session_proxy, "LockedHint");
    let _ = tx.send(Signal::Idle(idle_hint || locked_hint));

    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .path(session.as_str())?
        .add_arg("org.freedesktop.login1.Session")?
        .build();
    let mut messages = MessageIterator::for_match_rule(rule, &connection, Some(64))?;

    for message in messages.by_ref() {
        let Ok(message) = message else {
            break;
        };
        let Ok((_interface, changed, invalidated)) =
            message
                .body()
                .deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
        else {
            continue;
        };

        let update = |name: &str, hint: &mut bool| {
            if let Some(value) = changed.get(name) {
                if let Ok(value) = bool::try_from(value) {
                    *hint = value;
                }
            }
            if invalidated.iter().any(|invalidated| invalidated == name) {
                *hint = read_hint(&session_proxy, name);
            }
        };
        update("IdleHint", &mut idle_hint);
        update("LockedHint", &mut locked_hint);
        let _ = tx.send(Signal::Idle(idle_hint || locked_hint));
    }
    Ok(())
}

/// Find the graphical session belonging to this user.
///
/// The tracker runs as a systemd user service, so its PID is not part of a
/// logind session and `GetSessionByPID` fails with `NoSessionForPID`. Listing
/// sessions and filtering by UID finds the real seat instead. Prefer an active
/// Wayland/X11 session, then a session with a seat, then whatever logind says
/// the session ID is.
fn find_session(manager: &Proxy<'_>) -> zbus::Result<OwnedObjectPath> {
    let uid = unsafe { libc::getuid() };
    let preferred = std::env::var("XDG_SESSION_ID")
        .ok()
        .filter(|session| !session.trim().is_empty());

    let listed: zbus::Result<Vec<SessionEntry>> = manager.call("ListSessions", &());
    if let Ok(sessions) = listed {
        let mut candidates = Vec::new();
        for (id, session_uid, _user, seat, path) in sessions {
            if session_uid != uid {
                continue;
            }
            let (kind, active) = {
                let session = Proxy::new(
                    manager.connection(),
                    "org.freedesktop.login1",
                    path.as_str(),
                    "org.freedesktop.login1.Session",
                );
                match &session {
                    Ok(session) => (
                        session.get_property::<String>("Type").unwrap_or_default(),
                        session.get_property::<bool>("Active").unwrap_or(false),
                    ),
                    Err(_) => (String::new(), false),
                }
            };

            let mut score = 0;
            if active {
                score += 4;
            }
            if matches!(kind.as_str(), "wayland" | "x11") {
                score += 2;
            }
            if !seat.is_empty() {
                score += 1;
            }
            if preferred.as_deref() == Some(id.as_str()) {
                score += 8;
            }
            candidates.push((score, path));
        }
        candidates.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        if let Some((score, path)) = candidates.into_iter().next() {
            if score > 0 {
                return Ok(path);
            }
        }
    }

    if let Some(id) = preferred {
        let session: zbus::Result<OwnedObjectPath> = manager.call("GetSession", &(id.as_str()));
        if let Ok(path) = session {
            return Ok(path);
        }
    }

    manager.call("GetSessionByPID", &(std::process::id()))
}

fn read_hint(proxy: &Proxy<'_>, name: &str) -> bool {
    proxy.get_property::<bool>(name).unwrap_or(false)
}

/// Last-resort fallback for machines without a reachable system bus. This is
/// intentionally one wakeup a minute, not one every five seconds.
fn poll(tx: &Sender<Signal>) {
    loop {
        let _ = tx.send(Signal::Idle(session_idle()));
        thread::sleep(Duration::from_secs(60));
    }
}

fn session_idle() -> bool {
    session_ids().iter().any(|session| {
        let output = Command::new("loginctl")
            .args([
                "show-session",
                session,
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
    })
}

/// The service environment rarely has `XDG_SESSION_ID`, so ask logind which
/// sessions belong to this user instead of silently reporting "never idle".
fn session_ids() -> Vec<String> {
    if let Ok(session) = std::env::var("XDG_SESSION_ID") {
        if !session.trim().is_empty() {
            return vec![session];
        }
    }

    let uid = unsafe { libc::getuid() };
    if let Ok(output) = Command::new("loginctl")
        .args(["show-user", &uid.to_string(), "-p", "Sessions"])
        .output()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        let sessions = parse_show_user_sessions(&text);
        if !sessions.is_empty() {
            return sessions;
        }
    }

    let Ok(output) = Command::new("loginctl")
        .args(["list-sessions", "--no-legend"])
        .output()
    else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    parse_list_sessions(&text, uid)
}

fn parse_show_user_sessions(text: &str) -> Vec<String> {
    text.lines()
        .find_map(|line| line.trim().strip_prefix("Sessions="))
        .map(|sessions| sessions.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

/// `loginctl list-sessions --no-legend` prints `SESSION UID USER SEAT TTY`.
fn parse_list_sessions(text: &str, uid: u32) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let session = fields.next()?;
            let session_uid = fields.next()?.parse::<u32>().ok()?;
            (session_uid == uid).then(|| session.to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sessions_from_show_user() {
        assert_eq!(
            parse_show_user_sessions("Sessions=2 8\n"),
            vec!["2".to_string(), "8".to_string()]
        );
        assert!(parse_show_user_sessions("Sessions=\n").is_empty());
        assert!(parse_show_user_sessions("").is_empty());
    }

    #[test]
    fn parses_list_sessions_for_current_uid_only() {
        let table = " 2 1000 user seat0 tty2\n 4 1001 guest seat0 tty3\n";
        assert_eq!(parse_list_sessions(table, 1000), vec!["2".to_string()]);
        assert!(parse_list_sessions(table, 4242).is_empty());
    }
}
