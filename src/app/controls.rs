use gtk4::prelude::*;
use gtk4::{Scale, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::config::Config;
use crate::controls::brightness::BrightnessManager;
use crate::controls::night_mode::NightModeManager;
use crate::state::AppStateStore;
use crate::ui::{controls_panel, window::PanelWidgets};

const NEUTRAL_TEMP_KELVIN: f64 = 6500.0;
const MIN_TEMP_KELVIN: f64 = 3000.0;

fn warm_temperature(temperature: f64) -> f64 {
    if temperature.is_finite() {
        temperature.clamp(MIN_TEMP_KELVIN, NEUTRAL_TEMP_KELVIN - 1.0)
    } else {
        4500.0
    }
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn inverse_smoothstep(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    let mut lo = 0.0;
    let mut hi = 1.0;
    for _ in 0..20 {
        let mid = (lo + hi) * 0.5;
        let y = smoothstep(mid);
        if y < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) * 0.5
}

fn slider_to_kelvin(val: f64, max: f64) -> f64 {
    let t = (val / max).clamp(0.0, 1.0);
    let t_smooth = smoothstep(t);
    let range = NEUTRAL_TEMP_KELVIN - MIN_TEMP_KELVIN;
    warm_temperature(NEUTRAL_TEMP_KELVIN - (t_smooth * range))
}

fn kelvin_to_slider(kelvin: f64, max: f64) -> f64 {
    let kelvin = kelvin.clamp(MIN_TEMP_KELVIN, NEUTRAL_TEMP_KELVIN);
    if kelvin == NEUTRAL_TEMP_KELVIN {
        return 0.0;
    }
    if kelvin == MIN_TEMP_KELVIN {
        return max;
    }
    let range = NEUTRAL_TEMP_KELVIN - MIN_TEMP_KELVIN;
    let t_smooth = (NEUTRAL_TEMP_KELVIN - kelvin) / range;
    let t = inverse_smoothstep(t_smooth);
    t * max
}

pub(crate) fn setup_controls(widgets: &PanelWidgets) {
    widgets.controls.bind_power_actions(controls_panel::PowerActions {
        poweroff: crate::controls::power::poweroff,
        reboot: crate::controls::power::reboot,
        suspend: crate::controls::power::suspend,
        logout: crate::controls::power::logout,
    });
    setup_brightness(widgets);
    setup_night_mode(widgets);
}

fn setup_brightness(widgets: &PanelWidgets) {
    let scale = widgets.controls.brightness_scale().clone();
    let button = widgets.controls.brightness_btn().clone();
    let window = widgets.window.downgrade();
    scale.set_sensitive(false);
    button.set_sensitive(false);
    scale.set_format_value_func(|_, value| format!("{value:.0}%"));
    scale.set_tooltip_text(Some("Checking display backlight…"));

    glib::spawn_future_local(async move {
        let manager = BrightnessManager::new().await;
        let Ok(manager) = manager else {
            button.set_tooltip_text(Some("Brightness control unavailable"));
            scale.set_tooltip_text(Some("Brightness control unavailable"));
            return;
        };
        let Some(initial) = manager.get_brightness_percent() else {
            button.set_tooltip_text(Some("No readable display backlight"));
            scale.set_tooltip_text(Some("No readable display backlight"));
            return;
        };
        let Some(window) = window.upgrade() else { return };
        let manager = Rc::new(manager);
        let updating = Rc::new(Cell::new(false));
        let pending = Rc::new(RefCell::new(None::<glib::SourceId>));
        scale.set_value(initial);
        scale.set_sensitive(true);
        button.set_sensitive(true);

        let synchronize = {
            let updating = Rc::clone(&updating);
            let manager = Rc::clone(&manager);
            let scale = scale.downgrade();
            let pending = Rc::clone(&pending);
            move || {
                if pending.borrow().is_none()
                    && let Some(scale) = scale.upgrade()
                    && scale.is_sensitive()
                    && let Some(actual) = manager.get_brightness_percent()
                    && (scale.value() - actual).abs() > 0.5
                {
                    updating.set(true);
                    scale.set_value(actual);
                    updating.set(false);
                }
            }
        };
        super::poll_while_visible(&window, std::time::Duration::from_millis(250), synchronize);

        scale.connect_value_changed(move |scale| {
            if updating.get() || !scale.is_sensitive() {
                return;
            }
            if let Some(source) = pending.borrow_mut().take() {
                source.remove();
            }
            let target = scale.value();
            let manager = Rc::clone(&manager);
            let pending_for_timer = Rc::clone(&pending);
            let updating = Rc::clone(&updating);
            let scale = scale.downgrade();
            let source =
                glib::timeout_add_local_once(std::time::Duration::from_millis(100), move || {
                    pending_for_timer.borrow_mut().take();
                    let Some(scale) = scale.upgrade() else { return };
                    scale.set_sensitive(false);
                    glib::spawn_future_local(async move {
                        if let Err(error) = manager.set_brightness_percent(target).await {
                            log::warn!("Could not set brightness: {error}");
                            scale.set_tooltip_text(Some(&format!(
                                "Could not set brightness: {error}"
                            )));
                            if let Some(actual) = manager.get_brightness_percent() {
                                updating.set(true);
                                scale.set_value(actual);
                                updating.set(false);
                            }
                        } else {
                            scale.set_tooltip_text(Some("Display brightness"));
                        }
                        scale.set_sensitive(true);
                    });
                });
            *pending.borrow_mut() = Some(source);
        });
        button.connect_clicked(move |_| {
            if scale.is_sensitive() {
                scale.set_value(BrightnessManager::MIN_BRIGHTNESS_PERCENT);
            }
        });
    });
}

fn setup_night_mode(widgets: &PanelWidgets) {
    let scale = widgets.controls.night_mode_scale().clone();
    let button = widgets.controls.night_mode_btn().clone();
    let store = Rc::new(RefCell::new(AppStateStore::load()));
    button.set_sensitive(false);
    scale.set_format_value_func(|scale, value| {
        format!("{:.0}K", slider_to_kelvin(value, scale.adjustment().upper()))
    });

    glib::spawn_future_local(async move {
        let result =
            gtk4::gio::spawn_blocking(|| NightModeManager::new().map_err(|e| e.to_string()))
                .await
                .unwrap_or_else(|_| Err("Night Mode initialization failed".to_owned()));
        let manager = match result {
            Ok(manager) => Rc::new(manager),
            Err(error) => {
                log::warn!("Night Mode unavailable: {error}");
                button.set_tooltip_text(Some(&error));
                scale.set_tooltip_text(Some(&error));
                return;
            }
        };
        if let Some(external) = manager.external_state() {
            let mut store = store.borrow_mut();
            store.night_mode.enabled = external.enabled;
            store.night_mode.temperature = warm_temperature(external.temperature);
        } else {
            let initial = {
                let store = store.borrow();
                store.night_mode.enabled.then(|| warm_temperature(store.night_mode.temperature))
            };
            if let Some(initial) = initial
                && let Err(error) = manager.apply(Some(initial)).await
            {
                store.borrow_mut().night_mode.enabled = false;
                log::warn!("Could not restore Night Mode: {error}");
            }
        }
        render_night_mode(&button, &scale, &store.borrow());

        // Debounce the slider and persist only temperatures accepted by the backend.
        let pending = Rc::new(RefCell::new(None::<glib::SourceId>));
        let apply = Rc::new({
            let manager = Rc::clone(&manager);
            let store = Rc::clone(&store);
            let button = button.downgrade();
            let scale = scale.downgrade();
            move |warmth| {
                let (Some(button), Some(scale)) = (button.upgrade(), scale.upgrade()) else {
                    return;
                };
                button.set_sensitive(false);
                scale.set_sensitive(false);
                let manager = Rc::clone(&manager);
                let store = Rc::clone(&store);
                glib::spawn_future_local(async move {
                    let result = manager.apply(warmth).await;
                    if result.is_ok() {
                        let mut store = store.borrow_mut();
                        store.night_mode.enabled = warmth.is_some();
                        if let Some(temperature) = warmth {
                            store.night_mode.temperature = temperature;
                        }
                        store.save();
                    }
                    render_night_mode(&button, &scale, &store.borrow());
                    if let Err(error) = result {
                        log::warn!("Could not apply Night Mode: {error}");
                        button.set_tooltip_text(Some(&error));
                        scale.set_tooltip_text(Some(&error));
                    }
                });
            }
        });

        let apply_toggle = Rc::clone(&apply);
        let pending_toggle = Rc::clone(&pending);
        button.connect_clicked(move |_| {
            if let Some(source) = pending_toggle.borrow_mut().take() {
                source.remove();
            }
            let warmth = {
                let store = store.borrow();
                (!store.night_mode.enabled).then(|| warm_temperature(store.night_mode.temperature))
            };
            apply_toggle(warmth);
        });
        scale.connect_value_changed(move |scale| {
            if !scale.is_sensitive() {
                return;
            }
            if let Some(source) = pending.borrow_mut().take() {
                source.remove();
            }
            let warmth = slider_to_kelvin(scale.value(), scale.adjustment().upper());
            let pending_for_timer = Rc::clone(&pending);
            let apply = Rc::clone(&apply);
            let source =
                glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
                    pending_for_timer.borrow_mut().take();
                    apply(Some(warmth));
                });
            *pending.borrow_mut() = Some(source);
        });
    });
}

fn render_night_mode(button: &gtk4::Button, scale: &Scale, store: &AppStateStore) {
    let enabled = store.night_mode.enabled;
    scale.set_sensitive(false);
    scale.set_value(kelvin_to_slider(
        warm_temperature(store.night_mode.temperature),
        scale.adjustment().upper(),
    ));
    let config = Config::load();
    let icon = if enabled { &config.night_mode_on_icon } else { &config.night_mode_off_icon };
    controls_panel::set_button_glyph(button, icon);
    button.set_tooltip_text(Some(if enabled {
        "Turn Night Mode off"
    } else {
        "Turn Night Mode on"
    }));
    scale.set_tooltip_text(Some("Night Mode color temperature"));
    scale.set_sensitive(enabled);
    button.set_sensitive(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_temperature_stays_within_the_selectable_warm_range() {
        for (input, expected) in [(1000.0, 3000.0), (4500.0, 4500.0), (6500.0, 6499.0)] {
            let temperature = warm_temperature(input);
            assert_eq!(temperature, expected);
            assert!(temperature.round() < NEUTRAL_TEMP_KELVIN);
            let displayed = slider_to_kelvin(kelvin_to_slider(temperature, 3500.0), 3500.0);
            assert!((displayed - temperature).abs() < 0.01);
        }
        assert_eq!(warm_temperature(f64::NAN), 4500.0);
    }

    #[test]
    fn temperature_mapping_has_expected_endpoints() {
        assert!((slider_to_kelvin(0.0, 3500.0) - (NEUTRAL_TEMP_KELVIN - 1.0)).abs() < f64::EPSILON);
        assert!((slider_to_kelvin(3500.0, 3500.0) - MIN_TEMP_KELVIN).abs() < f64::EPSILON);
        assert!((kelvin_to_slider(NEUTRAL_TEMP_KELVIN, 3500.0)).abs() < 1e-6);
        assert!((kelvin_to_slider(MIN_TEMP_KELVIN, 3500.0) - 3500.0).abs() < 1e-6);
    }

    #[test]
    fn temperature_mapping_is_monotonic_and_clamped() {
        let warm = slider_to_kelvin(2500.0, 3500.0);
        let warmer = slider_to_kelvin(3000.0, 3500.0);
        assert!(warmer < warm);
        assert_eq!(slider_to_kelvin(-1.0, 3500.0), NEUTRAL_TEMP_KELVIN - 1.0);
        assert_eq!(slider_to_kelvin(4000.0, 3500.0), MIN_TEMP_KELVIN);
    }
}
