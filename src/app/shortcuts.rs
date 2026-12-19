//! Shortcuts — keyboard and D-Bus triggered actions (Escape, reload).

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::glib;

use crate::config::Config;
use crate::ui::window::PanelWidgets;

use super::{AppState, refresh_list};

/// Set up Escape key handler to hide panel (with proper state tracking).
pub(super) fn setup_escape_key(widgets: &PanelWidgets, panel_state: crate::daemon::PanelState) {
    use gtk4::{EventControllerKey, gdk, glib, prelude::*};

    let key_controller = EventControllerKey::new();
    key_controller.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            panel_state.hide();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    widgets.window.add_controller(key_controller);
}

/// Reload application preferences and refresh the current network list.
pub(super) fn setup_reload(widgets: &PanelWidgets, state: Rc<RefCell<AppState>>) {
    use gtk4::{gio, prelude::*};

    let action = gio::SimpleAction::new("reload", None);
    let list_box = widgets.network_list_box.clone();
    let status = widgets.wifi_status_label.clone();
    let window = widgets.window.downgrade();
    let controls = widgets.controls.clone();
    let home = widgets.home.clone();
    let media = widgets.media.clone();
    action.connect_activate(move |_, _| {
        let Some(window) = window.upgrade() else { return };
        let config = Config::load();
        crate::ui::window::reload_css();
        crate::ui::window::apply_runtime_config(&window, &controls, &home, &media, &config);
        state.borrow_mut().config = config;
        let state = Rc::clone(&state);
        let list_box = list_box.clone();
        let status = status.clone();
        glib::spawn_future_local(async move {
            refresh_list(&state, &list_box, &status).await;
        });
    });
    widgets.window.add_action(&action);
}
