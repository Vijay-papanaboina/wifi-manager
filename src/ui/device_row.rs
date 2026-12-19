//! Single Bluetooth device row widget — shows device icon, name, status, and actions.

use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label, ListBoxRow, Orientation};

use crate::domain::bluetooth::BluetoothDevice;

/// Build a `ListBoxRow` for a single Bluetooth device.
///
/// Layout: [device_icon] [Name / Subtitle] [menu_btn]
pub(crate) fn build_device_row(
    device: &BluetoothDevice,
    pending_label: Option<String>,
    on_remove: impl Fn(String) + 'static,
    on_menu_active: impl Fn(bool) + 'static,
) -> ListBoxRow {
    let row = ListBoxRow::new();
    row.add_css_class("device-row");

    if device.connected {
        row.add_css_class("connected");
    } else if device.paired {
        row.add_css_class("paired");
    }
    if pending_label.is_some() {
        row.add_css_class("pending");
    }

    if let Some(cursor) = gtk4::gdk::Cursor::from_name("pointer", None) {
        row.set_cursor(Some(&cursor));
    }

    let hbox = GtkBox::new(Orientation::Horizontal, 12);
    hbox.add_css_class("device-row-content");
    hbox.set_margin_top(4);
    hbox.set_margin_bottom(4);

    // Device category icon
    let icon_text = device.category.default_icon();
    let icon_label = super::icons::widget(icon_text, 24);
    icon_label.add_css_class("device-icon");
    icon_label.set_valign(gtk4::Align::Center);

    // Info VBox (Name + Subtitle)
    let info_vbox = GtkBox::new(Orientation::Vertical, 2);
    info_vbox.add_css_class("device-row-info");
    info_vbox.set_hexpand(true);
    info_vbox.set_valign(gtk4::Align::Center);

    // Device name row (name + nearby indicator)
    let name_row = GtkBox::new(Orientation::Horizontal, 6);
    name_row.set_halign(gtk4::Align::Start);
    name_row.set_hexpand(true);

    let name_label = Label::new(Some(&device.display_name));
    name_label.add_css_class("device-name");
    name_label.set_tooltip_text(Some(&device.display_name));
    name_label.set_halign(gtk4::Align::Start);
    name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    name_row.append(&name_label);

    if device.is_in_range() && !device.connected {
        let nearby = super::icons::widget("wifi-manager-nearby-symbolic", 12);
        nearby.add_css_class("device-nearby");
        nearby.set_valign(gtk4::Align::Center);
        nearby.set_tooltip_text(Some("Nearby"));
        name_row.append(&nearby);
    }

    // Subtitle line (status)
    let subtitle_text = device_subtitle(device, pending_label.as_deref());
    let subtitle_label = Label::new(Some(&subtitle_text));
    subtitle_label.add_css_class("device-subtitle");
    if pending_label.is_some() {
        subtitle_label.add_css_class("device-pending");
    }
    subtitle_label.set_halign(gtk4::Align::Start);
    subtitle_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    info_vbox.append(&name_row);
    info_vbox.append(&subtitle_label);

    hbox.append(&icon_label);
    hbox.append(&info_vbox);

    // Trusted icon (if trusted but not connected)
    if device.trusted && !device.connected {
        let trusted_label = super::icons::widget("wifi-manager-check-symbolic", 16);
        trusted_label.add_css_class("trusted-icon");
        trusted_label.set_valign(gtk4::Align::Center);
        trusted_label.set_tooltip_text(Some("Trusted"));
        hbox.append(&trusted_label);
    }

    // Menu button (for paired or connected devices)
    if device.paired || device.connected {
        use gtk4::{MenuButton, PopoverMenu, gio};

        let menu = gio::Menu::new();
        menu.append(Some("Unpair"), Some("row.remove"));

        let popover = PopoverMenu::from_model(Some(&menu));
        popover.add_css_class("device-popover");

        let menu_btn = MenuButton::new();
        menu_btn.set_icon_name("wifi-manager-more-symbolic");
        menu_btn.add_css_class("device-menu-btn");
        menu_btn.add_css_class("flat");
        menu_btn.set_has_frame(false);
        menu_btn.set_direction(gtk4::ArrowType::None);
        menu_btn.set_popover(Some(&popover));
        menu_btn.set_halign(gtk4::Align::End);
        menu_btn.set_valign(gtk4::Align::Center);
        if let Some(cursor) = gtk4::gdk::Cursor::from_name("pointer", None) {
            menu_btn.set_cursor(Some(&cursor));
        }
        menu_btn.connect_active_notify(move |btn| {
            on_menu_active(btn.is_active());
        });

        let action = gio::SimpleAction::new("remove", None);
        let device_path = device.device_path.clone();
        action.connect_activate(move |_, _| {
            on_remove(device_path.clone());
        });

        let action_group = gio::SimpleActionGroup::new();
        action_group.add_action(&action);
        row.insert_action_group("row", Some(&action_group));

        hbox.append(&menu_btn);
    }

    row.set_child(Some(&hbox));
    row
}

/// Build the subtitle text for a Bluetooth device.
pub(crate) fn device_subtitle(device: &BluetoothDevice, pending: Option<&str>) -> String {
    let mut parts = Vec::new();

    parts.push(device.category.to_string());

    if device.connected {
        parts.push("Connected".to_string());
    } else if device.paired {
        parts.push("Paired".to_string());
    }

    if let Some(pending) = pending {
        parts.push(pending.to_string());
    }

    if let Some(percentage) = device.battery_percentage {
        parts.push(format!("Battery {percentage}%"));
    }

    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::bluetooth::DeviceCategory;

    fn device(battery_percentage: Option<u8>) -> BluetoothDevice {
        BluetoothDevice {
            address: "AA:BB:CC:DD:EE:FF".to_string(),
            display_name: "Headphones".to_string(),
            category: DeviceCategory::Audio,
            paired: true,
            connected: true,
            trusted: false,
            rssi: -30,
            battery_percentage,
            device_path: "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF".to_string(),
        }
    }

    #[test]
    fn battery_subtitle_is_optional_and_preserves_boundaries() {
        assert!(!device_subtitle(&device(None), None).contains("Battery"));
        assert!(device_subtitle(&device(Some(0)), None).contains("Battery 0%"));
        assert!(device_subtitle(&device(Some(100)), None).contains("Battery 100%"));
    }
}
