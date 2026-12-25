//! Application controller — bridges the GTK4 UI and the D-Bus backend.
//!
//! Split into sub-modules:
//! - `scanning` — scan-on-show, initial scan, scan button
//! - `connection` — WiFi toggle, network click, password dialog
//! - `live_updates` — D-Bus signal subscriptions for real-time changes
//! - `shortcuts` — Escape key, reload polling

mod audio;
mod bluetooth;
mod bt_helpers;
mod bt_live_updates;
mod bt_scanning;
mod commands;
mod connection;
mod controls;
mod live_updates;
mod media;
mod refresh_queue;
mod scanning;
mod shortcuts;
mod state;
mod system;
mod system_power;
mod vpn;
mod vpn_import;
mod vpn_utils;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;

use crate::dbus::network_manager::WifiManager;
use crate::dbus::vpn_manager::VpnManager;
use crate::ui::network_list;
use crate::ui::window::PanelWidgets;

use self::commands::ScanTarget;
use self::state::AppState;
pub(super) use self::state::PendingVpnAction;
use crate::ui::window::PanelPage;

/// Wire the shell immediately, then discover each service independently.
pub(crate) fn setup(widgets: &PanelWidgets, panel_state: crate::daemon::PanelState) {
    let state = Rc::new(RefCell::new(AppState {
        wifi: None,
        vpn: None,
        page: PanelPage::Home,
        config: crate::config::Config::load(),
        networks: Vec::new(),
        selected_ssid: None,
        password_generation: 0,
        bluetooth: None,
        bt_devices: Vec::new(),
        bt_row_paths: Vec::new(),
        bt_pending: HashMap::new(),
        bt_error: None,
        bt_scan_in_progress: false,
        bt_auto_scan_source: None,
        bt_live_refresh_source: None,
        bt_auto_scan_active: false,
        bt_task_generation: 0,
        bt_power_transition_in_progress: false,
        bt_menu_open: false,
        wifi_scan_in_progress: false,
        wifi_auto_scan_source: None,
        wifi_bg_reconnect_task: None,
        panel_visible: panel_state.visible.clone(),
        wifi_row_ssids: Vec::new(),
        wifi_pending: HashMap::new(),
        vpn_pending: HashMap::new(),
        vpn_active_by_conn: HashMap::new(),
        vpn_refresh_source: None,
        vpn_view_active: false,
        vpn_view_generation: 0,
        vpn_busy_count: 0,
    }));

    widgets.content_stack.connect_visible_child_name_notify({
        let state = Rc::clone(&state);
        move |stack| {
            let page = match stack.visible_child_name().as_deref() {
                Some("wifi") => PanelPage::Wifi,
                Some("bluetooth") => PanelPage::Bluetooth,
                _ => PanelPage::Home,
            };
            state.borrow_mut().page = page;
        }
    });

    connection::setup_wifi_toggle(widgets, Rc::clone(&state));
    connection::setup_network_click(widgets, Rc::clone(&state));
    connection::setup_password_actions(widgets, Rc::clone(&state));
    bluetooth::setup_bluetooth(widgets, Rc::clone(&state), panel_state.visible.clone());
    setup_scan_button_dispatch(widgets, Rc::clone(&state));
    widgets.bt_tab.connect_toggled({
        let state = Rc::clone(&state);
        let switch = widgets.bluetooth_switch.clone();
        let scan = widgets.scan_button.clone();
        move |tab| {
            if tab.is_active() {
                let available = state.borrow().bluetooth.is_some();
                switch.set_sensitive(available);
                scan.set_sensitive(available);
            }
        }
    });
    setup_wifi_tab_sync(widgets, Rc::clone(&state));
    shortcuts::setup_escape_key(widgets, panel_state.clone());
    shortcuts::setup_reload(widgets, Rc::clone(&state));
    setup_visibility_pause(widgets, Rc::clone(&state));

    let wifi_widgets = widgets.clone();
    let wifi_state = Rc::clone(&state);
    glib::spawn_future_local(async move {
        match WifiManager::new().await {
            Ok(wifi) => {
                wifi_state.borrow_mut().wifi = Some(wifi);
                live_updates::setup_live_updates(&wifi_widgets, Rc::clone(&wifi_state));
                scanning::setup_initial_state(&wifi_widgets, Rc::clone(&wifi_state));
                if wifi_widgets.wifi_tab.is_active() {
                    wifi_widgets.wifi_switch.set_sensitive(true);
                    wifi_widgets
                        .scan_button
                        .set_sensitive(wifi_widgets.wifi_networks_tab.is_active());
                    if wifi_widgets.window.is_visible()
                        && wifi_widgets.wifi_networks_tab.is_active()
                    {
                        scanning::start_wifi_auto_scan(
                            Rc::clone(&wifi_state),
                            wifi_widgets.wifi_tab.clone(),
                            wifi_widgets.network_list_box.clone(),
                            wifi_widgets.wifi_status_label.clone(),
                        );
                    }
                }
            }
            Err(error) => {
                log::warn!("Wi-Fi unavailable: {error}");
                wifi_widgets.home.set_wifi_status(Some("Wi-Fi unavailable"));
                wifi_widgets.wifi_status_label.set_text("Wi-Fi unavailable");
                wifi_widgets.spinner.set_spinning(false);
                wifi_widgets.spinner.set_visible(false);
            }
        }
    });

    widgets.vpn_import_button.set_sensitive(false);
    widgets.vpn_open_button.set_sensitive(false);
    vpn::setup_vpn(widgets, Rc::clone(&state), panel_state);
    let widgets = widgets.clone();
    glib::spawn_future_local(async move {
        let result = async {
            let connection = zbus::Connection::system().await?;
            let nm = crate::dbus::proxies::NetworkManagerProxy::new(&connection).await?;
            nm.active_connections().await?;
            Ok::<_, zbus::Error>(VpnManager::new(&connection))
        }
        .await;
        match result {
            Ok(vpn) => {
                state.borrow_mut().vpn = Some(vpn);
                widgets.vpn_import_button.set_sensitive(true);
                widgets.vpn_open_button.set_sensitive(true);
                widgets.vpn_status_label.set_text("Select a VPN profile");
                if widgets.wifi_tab.is_active() && widgets.wifi_vpn_tab.is_active() {
                    start_current_vpn(&widgets, state);
                }
            }
            Err(error) => {
                log::warn!("VPN unavailable: {error}");
                widgets.vpn_status_label.set_text("NetworkManager unavailable");
                widgets.vpn_spinner.set_spinning(false);
                widgets.vpn_spinner.set_visible(false);
            }
        }
    });
}

/// Start display, audio, power, system and media controllers.
pub(crate) fn setup_system_controls(widgets: &PanelWidgets) {
    controls::setup_controls(widgets);
    audio::setup(widgets);
    system_power::setup(widgets);
    system::setup(widgets);
    media::setup(widgets);
}

/// Clone the WifiManager out of the RefCell (avoids holding borrow across await).
fn get_wifi(state: &Rc<RefCell<AppState>>) -> Option<WifiManager> {
    state.borrow().wifi.clone()
}

fn wifi_owns_status(state: &Rc<RefCell<AppState>>) -> bool {
    state.borrow().page == PanelPage::Wifi
}

pub(super) fn set_wifi_status(state: &Rc<RefCell<AppState>>, status: &gtk4::Label, text: &str) {
    if wifi_owns_status(state) {
        status.set_text(text);
    }
}

pub(super) fn bluetooth_owns_status(state: &Rc<RefCell<AppState>>) -> bool {
    state.borrow().page == PanelPage::Bluetooth
}

pub(super) fn set_bluetooth_status(
    state: &Rc<RefCell<AppState>>,
    status: &gtk4::Label,
    text: &str,
) {
    if bluetooth_owns_status(state) {
        let state = state.borrow();
        let error = state.bt_error.as_deref();
        status.set_wrap(error.is_some());
        status.set_ellipsize(if error.is_some() {
            gtk4::pango::EllipsizeMode::None
        } else {
            gtk4::pango::EllipsizeMode::End
        });
        status.set_text(error.unwrap_or(text));
    }
}

pub(super) fn set_bluetooth_error(state: &Rc<RefCell<AppState>>, status: &gtk4::Label, text: &str) {
    state.borrow_mut().bt_error = Some(text.to_owned());
    set_bluetooth_status(state, status, text);
}

/// Refresh the network list from D-Bus and update the UI.
async fn refresh_list(
    state: &Rc<RefCell<AppState>>,
    list_box: &gtk4::ListBox,
    status: &gtk4::Label,
) {
    if !state.borrow().can_refresh_wifi_list() {
        return;
    }
    let Some(wifi) = get_wifi(state) else { return };
    let networks = wifi.get_networks().await;

    if !state.borrow().can_refresh_wifi_list() {
        return;
    }

    match networks {
        Ok(nets) => {
            // Update status with connected network
            let connected = nets.iter().find(|n| n.is_connected);
            match connected {
                Some(n) => set_wifi_status(state, status, &format!("Connected to {}", n.ssid)),
                None => set_wifi_status(state, status, "Not connected"),
            }

            let config = state.borrow().config.clone();
            let on_forget = {
                let state = Rc::clone(state);
                let list_box = list_box.clone();
                let status = status.clone();
                std::rc::Rc::new(move |ssid: String| {
                    let state = Rc::clone(&state);
                    let list_box = list_box.clone();
                    let status = status.clone();
                    glib::spawn_future_local(async move {
                        let Some(wifi) = get_wifi(&state) else { return };
                        set_wifi_status(&state, &status, &format!("Forgetting {}...", ssid));
                        match wifi.forget_network(&ssid).await {
                            Ok(_) => {
                                set_wifi_status(&state, &status, &format!("Forgot {}", ssid));
                                refresh_list(&state, &list_box, &status).await;
                            }
                            Err(e) => {
                                log::error!("Forget failed: {e}");
                                set_wifi_status(
                                    &state,
                                    &status,
                                    &format!("Failed to forget: {}", e),
                                );
                            }
                        }
                    });
                })
            };
            let row_ssids = network_list::populate_network_list(
                list_box,
                &nets,
                &config,
                &state.borrow().wifi_pending,
                on_forget,
            );
            log::info!("Network list refreshed: {} networks", nets.len());
            let mut st = state.borrow_mut();
            st.networks = nets;
            st.wifi_row_ssids = row_ssids;
        }
        Err(e) => {
            log::error!("Failed to get networks: {e}");
            set_wifi_status(state, status, "Failed to load networks");
        }
    }
}

/// Dispatch scan button clicks to Wi-Fi or Bluetooth based on active tab.
fn setup_scan_button_dispatch(widgets: &PanelWidgets, state: Rc<RefCell<AppState>>) {
    let scan_btn = widgets.scan_button.clone();
    let bt_tab = widgets.bt_tab.clone();
    let vpn_tab = widgets.wifi_vpn_tab.clone();
    let bt_list_box = widgets.bt_list_box.clone();
    let bt_spinner = widgets.bt_spinner.clone();
    let bt_scroll = widgets.bt_scroll.clone();
    let wifi_list_box = widgets.network_list_box.clone();
    let wifi_spinner = widgets.spinner.clone();
    let wifi_scroll = widgets.network_scroll.clone();
    let status = widgets.wifi_status_label.clone();

    let bt_status = widgets.bluetooth_status_label.clone();
    let scan_btn_cb = scan_btn.clone();
    scan_btn.connect_clicked(move |_btn| {
        match ScanTarget::from_tabs(bt_tab.is_active(), vpn_tab.is_active()) {
            ScanTarget::Bluetooth => bluetooth::run_manual_scan(
                Rc::clone(&state),
                bt_tab.clone(),
                bt_list_box.clone(),
                bt_status.clone(),
                scan_btn_cb.clone(),
                bt_spinner.clone(),
                bt_scroll.clone(),
            ),
            ScanTarget::Vpn => {
                set_wifi_status(&state, &status, "VPN view updates automatically");
            }
            ScanTarget::Wifi => scanning::run_manual_scan(
                Rc::clone(&state),
                wifi_list_box.clone(),
                status.clone(),
                scan_btn_cb.clone(),
                wifi_spinner.clone(),
                wifi_scroll.clone(),
            ),
        }
    });
}

fn start_current_vpn(widgets: &PanelWidgets, state: Rc<RefCell<AppState>>) {
    vpn::start_vpn_refresh(
        state,
        widgets.wifi_tab.clone(),
        widgets.wifi_vpn_tab.clone(),
        vpn::VpnView {
            window: widgets.window.clone(),
            list_box: widgets.vpn_list_box.clone(),
            status: widgets.vpn_status_label.clone(),
            spinner: widgets.vpn_spinner.clone(),
            scrolled: widgets.vpn_scroll.clone(),
            import_btn: widgets.vpn_import_button.clone(),
            open_btn: widgets.vpn_open_button.clone(),
        },
    );
}

fn setup_wifi_tab_sync(widgets: &PanelWidgets, state: Rc<RefCell<AppState>>) {
    let view = widgets.clone();
    widgets.wifi_tab.connect_toggled(move |tab| {
        if !tab.is_active() {
            scanning::stop_wifi_auto_scan(&state);
            vpn::deactivate_vpn_view(&state);
            vpn::stop_vpn_refresh(&state);
            return;
        }
        let wifi = get_wifi(&state);
        view.wifi_switch.set_tooltip_text(Some("Enable or disable Wi-Fi"));
        view.wifi_switch.set_sensitive(wifi.is_some());
        view.scan_button.set_sensitive(wifi.is_some() && view.wifi_networks_tab.is_active());
        if view.wifi_vpn_tab.is_active() {
            start_current_vpn(&view, Rc::clone(&state));
        }
        if let Some(wifi) = wifi {
            let switch = view.wifi_switch.clone();
            let tab = tab.clone();
            glib::spawn_future_local(async move {
                if let Ok(enabled) = wifi.is_wifi_enabled().await
                    && tab.is_active()
                {
                    switch.set_state(enabled);
                    switch.set_active(enabled);
                }
            });
        }
        if view.wifi_networks_tab.is_active() {
            scanning::start_wifi_auto_scan(
                Rc::clone(&state),
                tab.clone(),
                view.network_list_box.clone(),
                view.wifi_status_label.clone(),
            );
        }
    });
}

fn setup_visibility_pause(widgets: &PanelWidgets, state: Rc<RefCell<AppState>>) {
    let view = widgets.clone();
    widgets.window.connect_visible_notify(move |window| {
        if window.is_visible() {
            scanning::stop_wifi_bg_reconnect(&state);
            if view.wifi_tab.is_active() {
                if view.wifi_vpn_tab.is_active() {
                    start_current_vpn(&view, Rc::clone(&state));
                } else {
                    scanning::start_wifi_auto_scan(
                        Rc::clone(&state),
                        view.wifi_tab.clone(),
                        view.network_list_box.clone(),
                        view.wifi_status_label.clone(),
                    );
                }
            }
            if view.bt_tab.is_active() {
                glib::spawn_future_local(bluetooth::resume_bt_background_tasks(
                    Rc::clone(&state),
                    view.bt_tab.clone(),
                    view.bt_list_box.clone(),
                    view.bluetooth_status_label.clone(),
                ));
            }
        } else {
            scanning::stop_wifi_auto_scan(&state);
            vpn::deactivate_vpn_view(&state);
            vpn::stop_vpn_refresh(&state);
            bluetooth::stop_bt_background_tasks(&state);
            glib::spawn_future_local(bluetooth::stop_bt_discovery(Rc::clone(&state)));
            scanning::start_wifi_bg_reconnect(Rc::clone(&state));
        }
    });
}

/// Start immediately on show and remove the timer on hide.
fn poll_while_visible(
    window: &gtk4::ApplicationWindow,
    interval: std::time::Duration,
    tick: impl Fn() + 'static,
) {
    let source = RefCell::new(None::<glib::SourceId>);
    let tick = Rc::new(tick);
    let update = move |window: &gtk4::ApplicationWindow| {
        if window.is_visible() {
            if source.borrow().is_some() {
                return;
            }
            tick();
            let tick = Rc::clone(&tick);
            let id = glib::timeout_add_local(interval, move || {
                tick();
                glib::ControlFlow::Continue
            });
            *source.borrow_mut() = Some(id);
        } else if let Some(id) = source.borrow_mut().take() {
            id.remove();
        }
    };
    update(window);
    window.connect_visible_notify(update);
}
