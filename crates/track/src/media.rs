//! Optional MPRIS tracking. Any player that implements
//! `org.mpris.MediaPlayer2` gets picked up from the session bus; the tracker
//! counts playback seconds and the artist/title that earned them. Machines with
//! no player and no session bus are a no-op.

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::message::Type;
use zbus::zvariant::OwnedValue;
use zbus::MatchRule;

use crate::Signal;

const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const PLAYER_OBJECT: &str = "/org/mpris/MediaPlayer2";
const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NowPlaying {
    pub artist: String,
    pub title: String,
    pub playing: bool,
    /// MPRIS `Identity`, e.g. "Spotify" or "mpv".
    pub player: String,
}

pub fn watch(tx: Sender<Signal>) {
    thread::spawn(move || {
        let mut warned = false;
        loop {
            match listen(&tx) {
                Ok(()) => {}
                Err(error) => {
                    if !warned {
                        eprintln!("your-omarchy-track: MPRIS unavailable: {error}");
                        warned = true;
                    }
                }
            }
            thread::sleep(Duration::from_secs(30));
        }
    });
}

fn listen(tx: &Sender<Signal>) -> zbus::Result<()> {
    let connection = Connection::session()?;

    for player in player_names(&connection)? {
        if let Ok(Some(now_playing)) = query_player(&connection, &player) {
            let _ = tx.send(Signal::Media(now_playing));
        }
    }

    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .add_arg(PLAYER_INTERFACE)?
        .build();
    let mut messages = MessageIterator::for_match_rule(rule, &connection, Some(64))?;

    for message in messages.by_ref() {
        let Ok(message) = message else {
            break;
        };
        let Ok((_interface, changed, _invalidated)) =
            message
                .body()
                .deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
        else {
            continue;
        };
        if !changed.contains_key("PlaybackStatus") && !changed.contains_key("Metadata") {
            continue;
        }
        let Some(sender) = message.header().sender().map(|sender| sender.to_string()) else {
            continue;
        };
        if let Ok(Some(now_playing)) = query_player(&connection, &sender) {
            let _ = tx.send(Signal::Media(now_playing));
        }
    }
    Ok(())
}

fn player_names(connection: &Connection) -> zbus::Result<Vec<String>> {
    let proxy = Proxy::new(
        connection,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )?;
    let names: Vec<String> = proxy.call("ListNames", &())?;
    Ok(names
        .into_iter()
        .filter(|name| name.starts_with(MPRIS_PREFIX))
        .collect())
}

fn query_player(connection: &Connection, player: &str) -> zbus::Result<Option<NowPlaying>> {
    let proxy = Proxy::new(
        connection,
        player,
        PLAYER_OBJECT,
        "org.freedesktop.DBus.Properties",
    )?;
    let properties: HashMap<String, OwnedValue> = proxy.call("GetAll", &(PLAYER_INTERFACE))?;

    let playing = properties
        .get("PlaybackStatus")
        .and_then(string_value)
        .map(|status| status == "Playing")
        .unwrap_or(false);

    let mut artist = String::new();
    let mut title = String::new();
    if let Some(metadata) = properties.get("Metadata") {
        let metadata = metadata
            .try_clone()
            .ok()
            .and_then(|value| HashMap::<String, OwnedValue>::try_from(value).ok())
            .unwrap_or_default();
        if let Some(value) = metadata.get("xesam:title") {
            title = string_value(value).unwrap_or_default();
        }
        if let Some(value) = metadata.get("xesam:artist") {
            artist = value
                .try_clone()
                .ok()
                .and_then(|value| Vec::<String>::try_from(value).ok())
                .map(|artists| artists.join(", "))
                .or_else(|| string_value(value))
                .unwrap_or_default();
        }
    }

    if artist.is_empty() && title.is_empty() {
        return Ok(None);
    }

    let player = Proxy::new(connection, player, PLAYER_OBJECT, "org.mpris.MediaPlayer2")
        .and_then(|root| root.get_property::<String>("Identity"))
        .ok()
        .filter(|identity| !identity.trim().is_empty())
        .unwrap_or_else(|| {
            player
                .trim_start_matches(MPRIS_PREFIX)
                .trim_start_matches("instance")
                .to_string()
        });

    Ok(Some(NowPlaying {
        artist,
        title,
        playing,
        player,
    }))
}

fn string_value(value: &OwnedValue) -> Option<String> {
    value
        .try_clone()
        .ok()
        .and_then(|value| String::try_from(value).ok())
}
