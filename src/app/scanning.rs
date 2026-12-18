//! Scanning — initial state, scan-on-show polling, and manual scan button.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;

use crate::ui::window::PanelWidgets;

use super::{AppState, get_wifi, refresh_list, set_wifi_status};

const WIFI_SCAN_RESULT_WAIT_MS: u64 = 2500;
const WIFI_AUTO_SCAN_INTERVAL_MS: u64 = 15000;
/// Interval for the background reconnect scan when panel is hidden and disconnected.
const WIFI_BG_RECONNECT_INTERVAL_MS: u64 = 60_000;

/// Poll the scan_requested flag and trigger scan+refresh when set.
/// This runs on the GTK main thread via glib::timeout_add_local.
pub(super) fn setup_scan_on_show(
    widgets: &PanelWidgets,
    state: Rc<RefCell<AppState>>,
    scan_requested: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    let list_box = widgets.network_list_box.clone();
    let status = widgets.status_label.clone();
    let switch = widgets.wifi_switch.clone();
    let wifi_tab = widgets.wifi_tab.clone();
    let bt_tab = widgets.bt_tab.clone();

    glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
        if scan_requested.swap(false, std::sync::atomic::Ordering::Relaxed) {
            let state = Rc::clone(&state);
            let list_box = list_box.clone();
            let status = status.clone();
            let switch = switch.clone();
            let wifi_tab = wifi_tab.clone();
            let bt_tab = bt_tab.clone();

            glib::spawn_future_local(async move {
                let wifi = get_wifi(&state);

                // The switch is shared by Wi-Fi and Bluetooth. Sync it from
                // whichever top-level tab is currently active.
                if bt_tab.is_active() {
                    if let Some(bt) = super::bt_helpers::get_bt(&state) {
                        match bt.is_powered().await {
                            Ok(powered) if bt_tab.is_active() => switch.set_active(powered),
                            Err(e) => log::error!("Failed to get Bluetooth state: {e}"),
                            _ => {}
                        }
                    }
                } else if wifi_tab.is_active() {
                    match wifi.is_wifi_enabled().await {
                        Ok(enabled) if wifi_tab.is_active() => switch.set_active(enabled),
                        Err(e) => log::error!("Failed to get WiFi state: {e}"),
                        _ => {}
                    }
                }

                // The show request may have been followed by a tab switch
                // while the D-Bus query was in flight. Do not run Wi-Fi UI
                // work or overwrite the Bluetooth status in that case.
                if !wifi_tab.is_active() {
                    return;
                }

                // Scan and refresh
                if let Err(e) = wifi.request_scan().await {
                    log::warn!("Scan-on-show scan failed: {e}");
                }
                glib::timeout_future(std::time::Duration::from_millis(WIFI_SCAN_RESULT_WAIT_MS))
                    .await;
                if wifi_tab.is_active() {
                    refresh_list(&state, &list_box, &status).await;
                }
            });
        }
        glib::ControlFlow::Continue
    });
}

/// Initial state: check WiFi status and trigger first scan.
pub(super) fn setup_initial_state(widgets: &PanelWidgets, state: Rc<RefCell<AppState>>) {
    let switch = widgets.wifi_switch.clone();
    let status = widgets.status_label.clone();
    let list_box = widgets.network_list_box.clone();
    let spinner = widgets.spinner.clone();
    let scrolled = widgets.network_scroll.clone();
    let wifi_tab = widgets.wifi_tab.clone();
    let home = widgets.home.clone();

    glib::spawn_future_local(async move {
        let wifi = get_wifi(&state);

        // Fetch the Home snapshot immediately instead of waiting for the
        // Wi-Fi detail page to become active.
        let enabled = match wifi.is_wifi_enabled().await {
            Ok(enabled) => {
                home.set_wifi_enabled(enabled);
                if wifi_tab.is_active() {
                    switch.set_active(enabled);
                }
                enabled
            }
            Err(e) => {
                log::error!("Failed to get WiFi state: {e}");
                home.set_wifi_enabled(false);
                home.wifi.set_state(crate::ui::home::TileState::Unavailable);
                false
            }
        };

        if enabled {
            match wifi.get_networks().await {
                Ok(networks) => match networks.iter().find(|network| network.is_connected) {
                    Some(network) => {
                        home.set_wifi_status(Some(&format!("Connected to {}", network.ssid)));
                    }
                    None => home.set_wifi_status(Some("Wi-Fi enabled")),
                },
                Err(e) => {
                    log::warn!("Failed to get initial Wi-Fi snapshot: {e}");
                    home.set_wifi_status(Some("Wi-Fi enabled"));
                }
            }
        } else {
            home.set_wifi_status(Some("Wi-Fi disabled"));
        }

        // Trigger initial scan
        if enabled && let Err(e) = wifi.request_scan().await {
            log::warn!("Initial scan failed: {e}");
        }

        // Brief delay to let NM populate APs after scan
        glib::timeout_future(std::time::Duration::from_millis(WIFI_SCAN_RESULT_WAIT_MS)).await;
        if wifi_tab.is_active() {
            refresh_list(&state, &list_box, &status).await;
        }

        // Hide spinner, show network list
        spinner.set_spinning(false);
        spinner.set_visible(false);
        scrolled.set_visible(true);
    });
}

/// Run a manual Wi-Fi scan (spinner visible, list hidden).
pub(super) fn run_manual_scan(
    state: Rc<RefCell<AppState>>,
    list_box: gtk4::ListBox,
    status: gtk4::Label,
    scan_btn: gtk4::Button,
    spinner: gtk4::Spinner,
    scrolled: gtk4::ScrolledWindow,
) {
    // Set scan button as default focus to avoid accidental WiFi toggle
    scan_btn.grab_focus();
    scan_btn.set_sensitive(false);

    glib::spawn_future_local(async move {
        run_wifi_scan(
            state,
            list_box,
            status,
            Some(ManualWifiScanUi { scan_btn, spinner, scrolled }),
        )
        .await;
    });
}

pub(super) fn start_wifi_auto_scan(
    state: Rc<RefCell<AppState>>,
    wifi_tab: gtk4::ToggleButton,
    list_box: gtk4::ListBox,
    status: gtk4::Label,
) {
    if state.borrow().wifi_auto_scan_source.is_some() {
        return;
    }

    // Immediate background scan when tab activates
    glib::spawn_future_local({
        let state = Rc::clone(&state);
        let list_box = list_box.clone();
        let status = status.clone();
        async move {
            run_wifi_scan(state, list_box, status, None).await;
        }
    });

    let scan_id =
        glib::timeout_add_local(std::time::Duration::from_millis(WIFI_AUTO_SCAN_INTERVAL_MS), {
            let state = Rc::clone(&state);
            let list_box = list_box.clone();
            let status = status.clone();
            let wifi_tab = wifi_tab.clone();
            move || {
                if !wifi_tab.is_active() {
                    state.borrow_mut().wifi_auto_scan_source = None;
                    return glib::ControlFlow::Break;
                }
                glib::spawn_future_local({
                    let state = Rc::clone(&state);
                    let list_box = list_box.clone();
                    let status = status.clone();
                    async move {
                        run_wifi_scan(state, list_box, status, None).await;
                    }
                });
                glib::ControlFlow::Continue
            }
        });

    state.borrow_mut().wifi_auto_scan_source = Some(scan_id);
    log::info!("Fast UI Wi-Fi scan loop started (interval: 15 s)");
}

pub(super) fn stop_wifi_auto_scan(state: &Rc<RefCell<AppState>>) {
    let mut st = state.borrow_mut();
    if let Some(id) = st.wifi_auto_scan_source.take() {
        id.remove();
        log::info!("Fast UI Wi-Fi scan loop stopped");
    }
}

/// Start a slow background scan loop (every 60 s) to help NetworkManager
/// find and autoconnect to saved networks while the panel is hidden.
///
/// Fires an immediate scan first so the first reconnect attempt is instant,
/// not delayed by the full interval. No UI updates are performed — NM's own
/// autoconnect logic handles the actual connection once it sees the network.
pub(super) fn start_wifi_bg_reconnect(state: Rc<RefCell<AppState>>) {
    // Guard: only one background loop at a time.
    if state.borrow().wifi_bg_reconnect_source.is_some() {
        return;
    }

    // Fire an immediate scan right now — don't wait 60 s for the first one.
    glib::spawn_future_local(run_wifi_bg_reconnect_scan(Rc::clone(&state)));

    // Then repeat every 60 s until the timer is removed.
    let scan_id =
        glib::timeout_add_local(std::time::Duration::from_millis(WIFI_BG_RECONNECT_INTERVAL_MS), {
            let state = Rc::clone(&state);
            move || {
                // If the source was cleared externally, stop the timer.
                if state.borrow().wifi_bg_reconnect_source.is_none() {
                    return glib::ControlFlow::Break;
                }
                glib::spawn_future_local(run_wifi_bg_reconnect_scan(Rc::clone(&state)));
                glib::ControlFlow::Continue
            }
        });

    state.borrow_mut().wifi_bg_reconnect_source = Some(scan_id);
    log::info!("BG reconnect loop started (interval: 60 s)");
}

/// Recheck the device state before each scan in case a state change or panel
/// visibility change occurred after the scan was scheduled.
async fn run_wifi_bg_reconnect_scan(state: Rc<RefCell<AppState>>) {
    if state.borrow().wifi_bg_reconnect_source.is_none() {
        return;
    }

    let wifi = get_wifi(&state);
    match wifi.is_disconnected().await {
        Ok(true) => {}
        Ok(false) => return,
        Err(error) => {
            log::debug!("BG reconnect: failed to read Wi-Fi device state: {error}");
            return;
        }
    }
    if state.borrow().wifi_bg_reconnect_source.is_none() {
        return;
    }
    if let Err(error) = wifi.request_scan().await {
        log::debug!("BG reconnect: scan failed: {error}");
    } else {
        log::info!("BG reconnect: scan triggered");
    }
}

/// Stop the background reconnect scan loop.
pub(super) fn stop_wifi_bg_reconnect(state: &Rc<RefCell<AppState>>) {
    let mut st = state.borrow_mut();
    if let Some(id) = st.wifi_bg_reconnect_source.take() {
        id.remove();
        log::info!("BG reconnect loop stopped");
    }
}

struct ManualWifiScanUi {
    scan_btn: gtk4::Button,
    spinner: gtk4::Spinner,
    scrolled: gtk4::ScrolledWindow,
}

async fn run_wifi_scan(
    state: Rc<RefCell<AppState>>,
    list_box: gtk4::ListBox,
    status: gtk4::Label,
    manual_ui: Option<ManualWifiScanUi>,
) {
    struct ScanGuard(Rc<RefCell<AppState>>);
    impl Drop for ScanGuard {
        fn drop(&mut self) {
            self.0.borrow_mut().wifi_scan_in_progress = false;
        }
    }

    {
        let mut st = state.borrow_mut();
        if st.wifi_scan_in_progress {
            if let Some(ui) = manual_ui {
                ui.scan_btn.set_sensitive(true);
            }
            return;
        }
        st.wifi_scan_in_progress = true;
    }
    let _guard = ScanGuard(Rc::clone(&state));

    let wifi = get_wifi(&state);
    match wifi.is_wifi_enabled().await {
        Ok(false) => {
            if let Some(ui) = manual_ui {
                ui.spinner.set_spinning(false);
                ui.spinner.set_visible(false);
                ui.scrolled.set_visible(true);
                ui.scan_btn.set_sensitive(true);
            }
            set_wifi_status(&state, &status, "Wi-Fi is disabled");
            return;
        }
        Err(e) => {
            log::error!("Failed to get WiFi state: {e}");
        }
        _ => {}
    }

    if let Some(ref ui) = manual_ui {
        ui.spinner.set_visible(true);
        ui.spinner.set_spinning(true);
        ui.scrolled.set_visible(false);
    }

    if let Err(e) = wifi.request_scan().await {
        log::error!("Scan failed: {e}");
        set_wifi_status(&state, &status, "Scan failed");
        if let Some(ui) = manual_ui {
            ui.spinner.set_spinning(false);
            ui.spinner.set_visible(false);
            ui.scrolled.set_visible(true);
            ui.scan_btn.set_sensitive(true);
        }
        return;
    }

    glib::timeout_future(std::time::Duration::from_millis(WIFI_SCAN_RESULT_WAIT_MS)).await;
    refresh_list(&state, &list_box, &status).await;

    if let Some(ui) = manual_ui {
        ui.spinner.set_spinning(false);
        ui.spinner.set_visible(false);
        ui.scrolled.set_visible(true);
        ui.scan_btn.set_sensitive(true);
    }
}
