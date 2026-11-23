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
    let session: OwnedObjectPath = manager.call("GetSessionByPID", &(std::process::id()))?;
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
    let Ok(session) = std::env::var("XDG_SESSION_ID") else {
        return false;
    };
    let output = Command::new("loginctl")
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
