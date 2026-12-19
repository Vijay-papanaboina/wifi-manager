//! Power and battery detail page widgets.
//!
//! UPower and power-profiles-daemon are optional.  The widgets therefore
//! start in explicit unavailable states and are updated by `app::system_power`
//! only when a real snapshot is available.

#![allow(deprecated)]

use crate::controls::charge_limit::CHARGE_LIMIT_PRESETS;
use gtk4::{Align, Box as GtkBox, ComboBoxText, Image, Label, Orientation, Separator, prelude::*};

#[derive(Clone)]
pub(crate) struct PowerWidgets {
    pub(crate) container: GtkBox,
    pub(crate) status: Label,
    pub(crate) battery_icon: Image,
    pub(crate) battery_summary: Label,
    pub(crate) battery_details: Label,
    pub(crate) profile_section: GtkBox,
    pub(crate) profile_combo: ComboBoxText,
    pub(crate) profile_status: Label,
    pub(crate) charge_limit_combo: ComboBoxText,
    pub(crate) charge_limit_status: Label,
}

impl PowerWidgets {
    pub(crate) fn new() -> Self {
        let container = GtkBox::new(Orientation::Vertical, 10);
        container.add_css_class("cc-page");
        container.add_css_class("cc-power-page");
        container.set_margin_top(4);
        container.set_margin_bottom(12);
        container.set_margin_start(16);
        container.set_margin_end(16);

        let status = Label::new(Some("Checking power services…"));
        status.set_halign(Align::Start);
        status.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        status.add_css_class("cc-detail-status");
        let battery_heading = heading("Battery");
        container.append(&battery_heading);

        let battery_row = GtkBox::new(Orientation::Horizontal, 10);
        battery_row.add_css_class("cc-battery-row");
        let battery_icon = Image::from_icon_name("wifi-manager-battery-missing-symbolic");
        battery_icon.set_pixel_size(28);
        battery_icon.set_valign(Align::Center);
        battery_icon.add_css_class("cc-battery-icon");

        let battery_text = GtkBox::new(Orientation::Vertical, 2);
        battery_text.set_hexpand(true);
        let battery_summary = Label::new(Some("No battery detected"));
        battery_summary.set_halign(Align::Start);
        battery_summary.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        battery_summary.add_css_class("cc-battery-summary");
        let battery_details = Label::new(Some("A desktop power supply may not expose a battery."));
        battery_details.set_halign(Align::Start);
        battery_details.set_wrap(true);
        battery_details.add_css_class("cc-battery-details");
        battery_text.append(&battery_summary);
        battery_text.append(&battery_details);
        battery_row.append(&battery_icon);
        battery_row.append(&battery_text);
        container.append(&battery_row);

        let separator = Separator::new(Orientation::Horizontal);
        separator.add_css_class("cc-section-separator");
        container.append(&separator);

        let profile_section = GtkBox::new(Orientation::Vertical, 6);
        profile_section.add_css_class("cc-profile-section");
        let profile_heading = heading("Power profile");
        profile_section.append(&profile_heading);
        let profile_row = GtkBox::new(Orientation::Horizontal, 8);
        let profile_label = Label::new(Some("Profile"));
        profile_label.set_halign(Align::Start);
        profile_label.set_hexpand(true);
        profile_label.add_css_class("cc-section-label");
        let profile_combo = ComboBoxText::new();
        profile_combo.set_hexpand(false);
        profile_combo.set_tooltip_text(Some("Select the active power profile"));
        profile_combo.set_sensitive(false);
        profile_row.append(&profile_label);
        profile_row.append(&profile_combo);
        profile_section.append(&profile_row);
        let profile_status = Label::new(Some("Power profiles unavailable"));
        profile_status.set_halign(Align::Start);
        profile_status.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        profile_status.add_css_class("cc-profile-status");
        profile_section.append(&profile_status);
        profile_section.set_visible(false);
        container.append(&profile_section);

        let charge_limit_section = GtkBox::new(Orientation::Vertical, 6);
        charge_limit_section.add_css_class("cc-charge-limit-section");
        charge_limit_section.append(&heading("Charge limit"));
        let charge_limit_row = GtkBox::new(Orientation::Horizontal, 8);
        charge_limit_row.add_css_class("cc-charge-limit-row");
        let charge_limit_label = Label::new(Some("Maximum charge"));
        charge_limit_label.set_halign(Align::Start);
        charge_limit_label.set_hexpand(true);
        charge_limit_label.add_css_class("cc-section-label");
        let charge_limit_combo = ComboBoxText::new();
        for preset in CHARGE_LIMIT_PRESETS {
            let id = preset.to_string();
            let label =
                if preset == 100 { "100% (no limit)".to_string() } else { format!("{preset}%") };
            charge_limit_combo.append(Some(&id), &label);
        }
        charge_limit_combo.set_sensitive(false);
        charge_limit_combo.set_tooltip_text(Some("Select a standard charge limit preset"));
        charge_limit_combo.add_css_class("cc-charge-limit-combo");
        charge_limit_row.append(&charge_limit_label);
        charge_limit_row.append(&charge_limit_combo);
        charge_limit_section.append(&charge_limit_row);
        let charge_limit_status = Label::new(Some("Checking charge-limit support…"));
        charge_limit_status.set_halign(Align::Start);
        charge_limit_status.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        charge_limit_status.set_wrap(true);
        charge_limit_status.add_css_class("cc-charge-limit-status");
        charge_limit_section.append(&charge_limit_status);
        container.append(&charge_limit_section);

        Self {
            container,
            status,
            battery_icon,
            battery_summary,
            battery_details,
            profile_section,
            profile_combo,
            profile_status,
            charge_limit_combo,
            charge_limit_status,
        }
    }
}

fn heading(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.set_halign(Align::Start);
    label.add_css_class("cc-section-heading");
    label
}
