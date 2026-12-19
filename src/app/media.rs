//! Signal-driven MPRIS controller for the Home media card.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use futures_util::StreamExt;
use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;

use crate::dbus::media::{self, MPRIS_PATH, MPRIS_PREFIX, MediaAction};
use crate::domain::media::{MediaPlayerSnapshot, choose_player};
use crate::ui::media::MediaWidgets;
use crate::ui::window::PanelWidgets;

#[derive(Default)]
struct Artwork {
    key: Option<(String, String)>,
    generation: u64,
}

type Players = Rc<RefCell<HashMap<String, MediaPlayerSnapshot>>>;

/// Start initial session-bus discovery and signal subscriptions. An absent
/// session bus or absent MPRIS players is intentionally a normal hidden-card
/// state.
pub(crate) fn setup(widgets: &PanelWidgets) {
    let media_widgets = widgets.media.clone();
    glib::spawn_future_local(async move {
        let Ok(connection) = zbus::Connection::session().await else {
            log::debug!("MPRIS unavailable: no session bus");
            return;
        };

        let players: Players = Rc::new(RefCell::new(HashMap::new()));
        let watching = Rc::new(RefCell::new(HashMap::new()));
        let sequence = Rc::new(Cell::new(0_u64));
        let artwork_generation = Rc::new(RefCell::new(Artwork::default()));

        let bus = match zbus::fdo::DBusProxy::new(&connection).await {
            Ok(bus) => bus,
            Err(error) => {
                log::debug!("MPRIS ownership watch unavailable: {error}");
                return;
            }
        };
        let mut names_stream = match bus.receive_name_owner_changed().await {
            Ok(stream) => stream,
            Err(error) => {
                log::debug!("MPRIS ownership watch unavailable: {error}");
                return;
            }
        };

        let names = match media::list_player_names(&connection).await {
            Ok(names) => names,
            Err(error) => {
                log::debug!("MPRIS discovery unavailable: {error}");
                return;
            }
        };

        for bus_name in names {
            start_player_watcher(
                connection.clone(),
                bus_name,
                Rc::clone(&players),
                Rc::clone(&watching),
                Rc::clone(&sequence),
                media_widgets.clone(),
                Rc::clone(&artwork_generation),
            );
        }

        connect_action(
            &media_widgets.previous,
            MediaAction::Previous,
            connection.clone(),
            Rc::clone(&players),
            media_widgets.clone(),
        );
        connect_action(
            &media_widgets.play_pause,
            MediaAction::PlayPause,
            connection.clone(),
            Rc::clone(&players),
            media_widgets.clone(),
        );
        connect_action(
            &media_widgets.next,
            MediaAction::Next,
            connection.clone(),
            Rc::clone(&players),
            media_widgets.clone(),
        );

        while let Some(signal) = names_stream.next().await {
            let Ok(args) = signal.args() else { continue };
            let name = args.name().to_string();
            if !name.starts_with(MPRIS_PREFIX) {
                continue;
            }
            let has_owner = args.new_owner().is_some();
            if args.old_owner().is_some() {
                players.borrow_mut().remove(&name);
                if let Some(watcher) = watching.borrow_mut().remove(&name) {
                    watcher.abort();
                }
                render_media(&media_widgets, &players, &artwork_generation);
            }
            if !has_owner {
                continue;
            }
            start_player_watcher(
                connection.clone(),
                name,
                Rc::clone(&players),
                Rc::clone(&watching),
                Rc::clone(&sequence),
                media_widgets.clone(),
                Rc::clone(&artwork_generation),
            );
        }
    });
}

fn start_player_watcher(
    connection: zbus::Connection,
    bus_name: String,
    players: Players,
    watching: Rc<RefCell<HashMap<String, glib::JoinHandle<()>>>>,
    sequence: Rc<Cell<u64>>,
    widgets: MediaWidgets,
    artwork_generation: Rc<RefCell<Artwork>>,
) {
    if watching.borrow().contains_key(&bus_name) {
        return;
    }

    let watchers = Rc::downgrade(&watching);
    let name = bus_name.clone();
    let watcher = glib::spawn_future_local(async move {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(bus_name.as_str())
            .and_then(|rule| rule.interface("org.freedesktop.DBus.Properties"))
            .and_then(|rule| rule.member("PropertiesChanged"))
            .and_then(|rule| rule.path(MPRIS_PATH))
            .map(|rule| rule.build());
        if let Ok(rule) = rule
            && let Ok(stream) =
                zbus::MessageStream::for_match_rule(rule, &connection, Some(32)).await
        {
            use super::refresh_queue::{RefreshQueue, drain_signals};
            let queue = RefreshQueue::default();
            queue.request(());
            let signals = drain_signals(stream, |message| {
                if message.is_ok() {
                    queue.request(());
                }
            });
            let worker = queue.run(std::time::Duration::from_millis(100), |()| {
                refresh_player(
                    &connection,
                    &bus_name,
                    &players,
                    &sequence,
                    &widgets,
                    &artwork_generation,
                )
            });
            let _ = futures_util::future::select(Box::pin(signals), Box::pin(worker)).await;
        }

        if let Some(watchers) = watchers.upgrade() {
            watchers.borrow_mut().remove(&bus_name);
        }
        players.borrow_mut().remove(&bus_name);
        render_media(&widgets, &players, &artwork_generation);
    });
    watching.borrow_mut().insert(name, watcher);
}

async fn refresh_player(
    connection: &zbus::Connection,
    bus_name: &str,
    players: &Players,
    sequence: &Cell<u64>,
    widgets: &MediaWidgets,
    artwork_generation: &Rc<RefCell<Artwork>>,
) {
    let next_sequence = sequence.get().wrapping_add(1);
    sequence.set(next_sequence);
    match media::read_player(connection, bus_name, next_sequence).await {
        Ok(snapshot) => {
            players.borrow_mut().insert(bus_name.to_string(), snapshot);
        }
        Err(error) => {
            log::debug!("MPRIS player {bus_name} disappeared: {error}");
            players.borrow_mut().remove(bus_name);
        }
    }
    render_media(widgets, players, artwork_generation);
}

fn render_media(
    widgets: &MediaWidgets,
    players: &Players,
    artwork_generation: &Rc<RefCell<Artwork>>,
) {
    let selected = players.borrow().values().cloned().collect::<Vec<_>>();
    let selected = choose_player(&selected).cloned();
    widgets.render(selected.as_ref());
    let key = selected.and_then(|player| Some((player.bus_name, player.art_url?)));
    let generation = {
        let mut artwork = artwork_generation.borrow_mut();
        if artwork.key == key {
            return;
        }
        artwork.key = key.clone();
        artwork.generation = artwork.generation.wrapping_add(1);
        artwork.generation
    };
    widgets.clear_artwork();
    let Some((_, url)) = key else { return };
    let file = gio::File::for_uri(&url);
    let widgets = widgets.clone();
    let artwork_generation = Rc::clone(artwork_generation);
    glib::spawn_future_local(async move {
        let Ok((bytes, _etag)) = file.load_bytes_future().await else { return };
        let Ok(texture) = gdk::Texture::from_bytes(&bytes) else { return };
        if generation == artwork_generation.borrow().generation {
            widgets.set_artwork(&texture);
        }
    });
}

fn connect_action(
    button: &gtk4::Button,
    action: MediaAction,
    connection: zbus::Connection,
    players: Players,
    widgets: MediaWidgets,
) {
    button.connect_clicked(move |_| {
        let selected = players.borrow().values().cloned().collect::<Vec<_>>();
        let Some(player) = choose_player(&selected).cloned() else { return };
        let connection = connection.clone();
        let widgets = widgets.clone();
        glib::spawn_future_local(async move {
            if let Err(error) = media::send_action(&connection, &player.bus_name, action).await {
                widgets.set_feedback(&format!("Media action failed: {error}"));
            }
        });
    });
}
