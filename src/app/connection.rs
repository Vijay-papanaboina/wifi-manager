//! Connection — WiFi toggle, network click, and password dialog handlers.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;

use crate::domain::network::SecurityType;
use crate::ui::network_list;
use crate::ui::window::PanelWidgets;

use super::{AppState, get_wifi, refresh_list, set_wifi_status};

fn reset_password(
    state: &Rc<RefCell<AppState>>,
    revealer: &gtk4::Revealer,
    entry: &gtk4::Entry,
    error: &gtk4::Label,
    button: &gtk4::Button,
) {
    let mut st = state.borrow_mut();
    st.password_generation = st.password_generation.wrapping_add(1);
    if let Some(ssid) = st.selected_ssid.take() {
        st.wifi_pending.remove(&ssid);
    }
    drop(st);
    revealer.set_reveal_child(false);
    entry.set_text("");
    entry.set_visibility(false);
    entry.set_secondary_icon_name(Some("wifi-manager-eye-symbolic"));
    entry.set_secondary_icon_tooltip_text(Some("Show password"));
    error.set_visible(false);
    button.set_sensitive(true);
}

/// Wire the WiFi toggle switch (only when WiFi tab is active).
pub(super) fn setup_wifi_toggle(widgets: &PanelWidgets, state: Rc<RefCell<AppState>>) {
    let list_box = widgets.network_list_box.clone();
    let status = widgets.wifi_status_label.clone();
    let wifi_tab = widgets.wifi_tab.clone();
    let revealer = widgets.password_revealer.clone();
    let entry = widgets.password_entry.clone();
    let error = widgets.error_label.clone();
    let button = widgets.connect_button.clone();

    widgets.wifi_switch.connect_state_set(move |switch, enabled| {
        // Only handle WiFi toggle when WiFi tab is active
        if !wifi_tab.is_active() || switch.state() == enabled {
            return glib::Propagation::Proceed;
        }

        let Some(wifi) = get_wifi(&state) else { return glib::Propagation::Stop };
        if !enabled {
            reset_password(&state, &revealer, &entry, &error, &button);
        }
        switch.set_sensitive(false);
        let state = Rc::clone(&state);
        let list_box = list_box.clone();
        let status = status.clone();
        let switch = switch.clone();

        glib::spawn_future_local(async move {
            let result = wifi.set_wifi_enabled(enabled).await;
            switch.set_sensitive(true);

            match result {
                Ok(_) => {
                    switch.set_state(enabled);
                    if enabled {
                        set_wifi_status(&state, &status, "WiFi enabled");
                        glib::timeout_future(std::time::Duration::from_millis(2000)).await;
                        let _ = wifi.request_scan().await;
                        glib::timeout_future(std::time::Duration::from_millis(1500)).await;
                        refresh_list(&state, &list_box, &status).await;
                    } else {
                        set_wifi_status(&state, &status, "WiFi disabled");
                        let config = state.borrow().config.clone();
                        let empty_pending = std::collections::HashMap::new();
                        let on_forget = std::rc::Rc::new(|_ssid: String| {});
                        let row_ssids = network_list::populate_network_list(
                            &list_box,
                            &[],
                            &config,
                            &empty_pending,
                            on_forget,
                        );
                        state.borrow_mut().wifi_row_ssids = row_ssids;
                    }
                }
                Err(e) => {
                    switch.set_active(switch.state());
                    log::error!("WiFi toggle failed: {e}");
                    set_wifi_status(&state, &status, "Toggle failed");
                }
            }
        });

        glib::Propagation::Stop
    });
}

/// Wire network row clicks to connect or show password dialog.
pub(super) fn setup_network_click(widgets: &PanelWidgets, state: Rc<RefCell<AppState>>) {
    let revealer = widgets.password_revealer.clone();
    let entry = widgets.password_entry.clone();
    let error_label = widgets.error_label.clone();
    let list_box = widgets.network_list_box.clone();
    let status = widgets.wifi_status_label.clone();
    let button = widgets.connect_button.clone();

    widgets.network_list_box.connect_row_activated(move |_list, row| {
        let network = {
            let st = state.borrow();
            let ssid = st.wifi_row_ssids.get(row.index() as usize).and_then(|v| v.clone());
            ssid.and_then(|ssid| st.networks.iter().find(|n| n.ssid == ssid).cloned())
        };
        let Some(network) = network else { return };
        reset_password(&state, &revealer, &entry, &error_label, &button);
        if !network.is_connected && !network.is_saved && network.security != SecurityType::Open {
            if network.security == SecurityType::Enterprise {
                set_wifi_status(
                    &state,
                    &status,
                    "Enterprise networks must be configured in system settings",
                );
            } else {
                state.borrow_mut().selected_ssid = Some(network.ssid.clone());
                revealer.set_reveal_child(true);
                entry.grab_focus();
            }
            return;
        }
        let state = Rc::clone(&state);
        let list_box = list_box.clone();
        let status = status.clone();

        glib::spawn_future_local(async move {
            let Some(wifi) = get_wifi(&state) else { return };

            let set_pending = |state: &Rc<RefCell<AppState>>,
                               status: &gtk4::Label,
                               list_box: &gtk4::ListBox,
                               ssid: &str,
                               pending_label: &str,
                               status_prefix: &str| {
                {
                    let mut st = state.borrow_mut();
                    st.wifi_pending.insert(ssid.to_string(), pending_label.to_string());
                }
                set_wifi_status(state, status, &format!("{} {}...", status_prefix, ssid));
                glib::spawn_future_local({
                    let state = Rc::clone(state);
                    let list_box = list_box.clone();
                    let status = status.clone();
                    async move {
                        refresh_list(&state, &list_box, &status).await;
                    }
                });
            };

            let clear_pending = |state: &Rc<RefCell<AppState>>, ssid: &str| {
                state.borrow_mut().wifi_pending.remove(ssid);
            };

            if network.is_connected {
                // Disconnect
                set_pending(
                    &state,
                    &status,
                    &list_box,
                    &network.ssid,
                    "Disconnecting",
                    "Disconnecting from",
                );
                match wifi.disconnect().await {
                    Ok(_) => {
                        glib::timeout_future(std::time::Duration::from_millis(500)).await;
                        clear_pending(&state, &network.ssid);
                        refresh_list(&state, &list_box, &status).await;
                    }
                    Err(e) => {
                        log::error!("Disconnect failed: {e}");
                        clear_pending(&state, &network.ssid);
                        refresh_list(&state, &list_box, &status).await;
                        set_wifi_status(&state, &status, "Disconnect failed");
                    }
                }
            } else if network.is_saved || network.security == SecurityType::Open {
                // Connect directly (no password needed)
                set_pending(
                    &state,
                    &status,
                    &list_box,
                    &network.ssid,
                    "Connecting",
                    "Connecting to",
                );
                match wifi.connect_to_network(&network, None).await {
                    Ok(_) => {
                        glib::timeout_future(std::time::Duration::from_millis(2000)).await;
                        clear_pending(&state, &network.ssid);
                        refresh_list(&state, &list_box, &status).await;
                    }
                    Err(e) => {
                        log::error!("Connect failed: {e}");
                        clear_pending(&state, &network.ssid);
                        refresh_list(&state, &list_box, &status).await;
                        set_wifi_status(&state, &status, &format!("Failed: {}", e));
                    }
                }
            }
        });
    });
}

/// Wire password dialog connect/cancel buttons and Enter key.
pub(super) fn setup_password_actions(widgets: &PanelWidgets, state: Rc<RefCell<AppState>>) {
    let revealer = widgets.password_revealer.clone();
    let entry = widgets.password_entry.clone();
    let error_label = widgets.error_label.clone();
    let list_box = widgets.network_list_box.clone();
    let status_label = widgets.wifi_status_label.clone();

    // Cancel button — hide the password section
    {
        let revealer = revealer.clone();
        let state = Rc::clone(&state);
        let entry = entry.clone();
        let error = error_label.clone();
        let button = widgets.connect_button.clone();
        widgets.cancel_button.connect_clicked(move |_| {
            reset_password(&state, &revealer, &entry, &error, &button);
        });
    }

    // Connect button
    {
        let state = Rc::clone(&state);
        let revealer = revealer.clone();
        let entry = entry.clone();
        let error_label = error_label.clone();
        let list_box = list_box.clone();
        let status = status_label.clone();

        widgets.connect_button.connect_clicked(move |btn| {
            if !btn.is_sensitive() {
                return;
            }
            let password = entry.text().to_string();
            if password.is_empty() {
                error_label.set_text("Password cannot be empty");
                error_label.set_visible(true);
                return;
            }

            let (network, wifi, generation) = {
                let st = state.borrow();
                let net = st
                    .selected_ssid
                    .as_ref()
                    .and_then(|ssid| st.networks.iter().find(|n| n.ssid == *ssid).cloned());
                (net, st.wifi.clone(), st.password_generation)
            };
            let (Some(network), Some(wifi)) = (network, wifi) else { return };
            btn.set_sensitive(false);
            let state = Rc::clone(&state);
            let revealer = revealer.clone();
            let entry = entry.clone();
            let error_label = error_label.clone();
            let list_box = list_box.clone();
            let status = status.clone();
            let btn = btn.clone();

            glib::spawn_future_local(async move {
                if state.borrow().password_generation != generation {
                    return;
                }
                {
                    let mut st = state.borrow_mut();
                    st.wifi_pending.insert(network.ssid.clone(), "Connecting".to_string());
                }
                set_wifi_status(&state, &status, &format!("Connecting to {}...", network.ssid));
                refresh_list(&state, &list_box, &status).await;

                if state.borrow().password_generation != generation {
                    return;
                }
                let result = wifi.connect_to_network(&network, Some(&password)).await;
                if state.borrow().password_generation != generation {
                    return;
                }
                match result {
                    Ok(_) => {
                        reset_password(&state, &revealer, &entry, &error_label, &btn);
                        glib::timeout_future(std::time::Duration::from_millis(2000)).await;
                        refresh_list(&state, &list_box, &status).await;
                    }
                    Err(e) => {
                        log::error!("Connect with password failed: {e}");
                        error_label.set_text("Connection failed — check password");
                        error_label.set_visible(true);
                        state.borrow_mut().wifi_pending.remove(&network.ssid);
                        refresh_list(&state, &list_box, &status).await;
                    }
                }
                if state.borrow().password_generation == generation {
                    btn.set_sensitive(true);
                }
            });
        });
    }

    // Enter key in password entry triggers connect
    {
        let connect_btn = widgets.connect_button.clone();
        widgets.password_entry.connect_activate(move |_| {
            connect_btn.emit_clicked();
        });
    }
}
