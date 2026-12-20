# wifi-manager

A native control center for Wayland. Manage Wi-Fi, Bluetooth, VPNs, audio, display, and power from one GTK panel.

> **Status:** wifi-manager is under active development. Interfaces and configuration may change between releases.

<p align="center">
  <img src="examples/images/control-center.webp" width="400" alt="Home panel showing Wi-Fi, Bluetooth, audio, battery, system metrics, and quick controls" />
</p>

The Home panel above uses sample device names and readings. See the
[Wi-Fi](examples/images/wifi1.webp) and [Bluetooth](examples/images/bluetooth1.webp)
detail view examples.

## Table of Contents

- [Why](#why)
- [Features](#features)
- [Installation](#installation)
  - [Arch Linux (AUR)](#arch-linux-aur)
  - [Nix](#nix)
  - [Other Distributions (Build from Source)](#other-distributions-build-from-source)
- [Usage](#usage)
  - [Hyprland Integration](#hyprland-integration)
- [Configuration](#configuration)
- [Theming](#theming)
- [Architecture](#architecture)
- [Tech Stack](#tech-stack)
- [License](#license)

## Why

**wifi-manager** is a small floating panel for managing Wi‑Fi and Bluetooth on Wayland compositors.

It focuses on quick scanning, connect/disconnect, live state updates, and theming — without relying on a system tray.

## Features

### WiFi

- **Scan and list** available WiFi networks with signal strength, frequency band, and security info
- **Connect** to open, WPA2, and WPA3 networks with inline password entry
- **Saved network detection** — reconnects to known networks without re-entering passwords
- **Live updates** — UI reflects WiFi state changes in real time (D-Bus signal subscriptions)
- **Scan-on-show** — resumes scanning when the Networks view is shown
- **WiFi toggle** — enable/disable the wireless radio directly from the panel
- **Forget network** — remove saved connections via the ⋮ menu on each network

### Bluetooth

- **Device discovery** — scan for nearby Bluetooth devices
- **Connect/disconnect** — manage paired and new devices
- **Pairing** — "Just Works" pairing with auto-trust for new devices
- **Power toggle** — enable/disable the Bluetooth adapter
- **Live updates** — device list refreshes automatically via BlueZ D-Bus signals
- **Device categories** — icons for audio, phone, computer, input, and other device types
- **Remove device** — unpair devices via the ⋮ menu
- **Graceful fallback** — the Bluetooth detail page explains when no adapter or service is available
- **Battery reporting** — shows an optional BlueZ device battery percentage when available

### Audio

- **Output and input selection** — choose the active playback and microphone devices from the Audio detail page
- **Levels and mute** — adjust output/input levels and mute state with live PulseAudio/PipeWire-Pulse updates
- **Home summary** — the compact Audio tile shows the current output and input without inventing values when unavailable

### Power, profiles, and display

- **Battery reporting** — shows UPower battery percentage, state, estimates, and energy rate when available
- **Power profiles** — reads and changes profiles through current power-profiles-daemon endpoints, with legacy compatibility
- **Charge limit** — applies conservative 50%, 60%, 70%, 80%, 90%, or 100% presets through the standard Linux
  `charge_control_end_threshold` interface; unsupported or unauthorized systems remain explicit in the UI
- **Brightness and Night Mode**: quick controls on Home, with Night Mode support through wlr-gamma-control or KDE Plasma 6
- **Session actions** — Shutdown, Reboot, Suspend, and Logout use the existing compositor/session integrations

### Control Center

- **Home layout** — a compact two-column tile grid for Wi-Fi, Bluetooth, Audio, Power/Battery, and System, followed by the persistent quick controls
- **Media card** — a signal-driven MPRIS card for an eligible Playing or Paused player, with artwork when a supported URI is available and Previous/Play-Pause/Next actions
- **System dashboard** — generic CPU usage/temperature, RAM, optional swap, root filesystem, aggregate network throughput, uptime, and conditional DRM/GPU metrics

### Quick controls

- **Brightness and volume sliders** — permanently reachable on Home and synchronized with their services
- **Quick toggles** — the brightness, volume, and Night Mode buttons perform their existing direct actions
- **Session buttons** — the four power/session actions are evenly distributed below the sliders

### General

- **Stack navigation** — Home links to isolated Wi-Fi, Bluetooth, Audio, Power, and System detail pages; Wi-Fi also contains Networks/VPN views
- **Context-aware radio controls** — the existing switch and scan action target the active Wi-Fi or Bluetooth detail page
- **Daemon mode** — runs as a background process, toggled via CLI flag or D-Bus
- **Layer-shell overlay** — floating panel with no window decorations, positioned via config
- **Configurable position** — 9 anchor positions with per-edge margin offsets
- **Custom CSS theming** — override the default dark theme with your own styles
- **Configurable icons** — customize the primary Home tiles and brightness/volume/Night Mode controls via config
- **Forget network** — remove saved connections via the ⋮ menu on each network
- **Live reload** — reload config and CSS without restarting (`--reload`)
- **Escape to close** — press Escape to hide the panel

## Installation

### Arch Linux (AUR)

**Package:** `wifi-manager-git` — tracks the latest development version from the `main` branch.

```sh
yay -S wifi-manager-git
# or
paru -S wifi-manager-git
```

> **Note:** A stable release package (`wifi-manager`) will be available once v1.0.0 is tagged.

### Runtime Dependencies

The following must be installed and running on your system:

- **NetworkManager** — system network service
- **BlueZ** — Bluetooth protocol stack (optional — BT tab is hidden if unavailable)
- **PulseAudio / PipeWire-Pulse** — Audio server for volume control integration
- **systemd / systemctl** — Session manager and system power control
- **GTK4** — UI toolkit
- **gtk4-layer-shell** — Wayland layer-shell integration

The panel requires a Wayland compositor that supports layer shell. Wi-Fi and
VPN use NetworkManager, but VPN also works on Ethernet without a Wi-Fi adapter.
Bluetooth requires BlueZ and an adapter. Audio, battery, brightness, and power
profiles depend on their own services and hardware. Unavailable features are
reported independently in the panel.

The AUR package installs the core runtime dependencies.

#### Bluetooth Pairing Agent (Minimal Wayland Compositors)

`wifi-manager` does not implement its own BlueZ pairing agent (`org.bluez.Agent1`). On minimal Wayland compositors without GNOME or KDE, you need a pairing agent running to pair new devices that require confirmation, PIN entry, or service authorization:

- **`blueman`** (installed with the AUR package): provides `blueman-applet`. Start it in your compositor autostart via `systemctl --user start blueman-applet.service` if your session does not launch it automatically via XDG autostart or D-Bus activation.

Night Mode requires a compositor exposing `wlr-gamma-control`, or KDE Plasma 6
with `kwriteconfig6` and `kreadconfig6` from KConfig available in `PATH`.
The KDE backend reads its settings at startup. The toggle requests constant
warmth immediately, temporarily overriding KDE's schedule. Turning it off
restores the earlier Active/Mode settings if the override is still in place.
Temperature changes are saved in KDE's `kwinrc` and persist after the app exits.
The earlier schedule is remembered only until the app exits; restarting during
an override loses that restoration state. KDE changes are not mirrored live
into the panel.

### Nix

If you have Nix installed with flakes enabled, you can interact with `wifi-manager` without manually installing any system dependencies.

**Run immediately without installing:**

```bash
nix run github:Vijay-papanaboina/wifi-manager
```

**Install permanently:**

```bash
nix profile install github:Vijay-papanaboina/wifi-manager
```

**Clone and Build:**

```sh
git clone https://github.com/Vijay-papanaboina/wifi-manager.git
cd wifi-manager
nix build
./result/bin/wifi-manager
```

**Development Shell:**

```sh
nix develop
# This opens a shell with all required libs (GTK4, etc.) and Rust tools.
cargo run
```

### Other Distributions (Build from Source)

**Requirements:**

- Linux with a Wayland compositor that supports layer shell, such as Hyprland or Sway
- [NetworkManager](https://networkmanager.dev/) as the system network service
- [BlueZ](http://www.bluez.org/) for Bluetooth support (optional)
- GTK4 and gtk4-layer-shell libraries
- Rust toolchain (1.92+)

**System Dependencies:**

```sh
sudo pacman -S gtk4 gtk4-layer-shell networkmanager bluez blueman rust libpulse
```
<!--  -->
**Build:**

```sh
git clone https://github.com/Vijay-papanaboina/wifi-manager.git
cd wifi-manager
cargo build --release
sudo install -Dm755 target/release/wifi-manager /usr/local/bin/wifi-manager
```

Selecting a charge limit requests administrator authorization through Polkit.

## Usage

```sh
# Launch the daemon (panel starts hidden, then shown on first load)
wifi-manager

# Toggle panel visibility
wifi-manager --toggle

# Reload config and CSS without restarting
wifi-manager --reload
```

### Hyprland Integration

Add to your Hyprland config:

```ini
# Autostart and keybind
exec-once = wifi-manager
bind = $mainMod, W, exec, wifi-manager --toggle

# Optional: blur and styling for the panel
layerrule = blur on, match:namespace wifi-manager
layerrule = ignore_alpha 0.3, match:namespace wifi-manager
```

The layer namespace is `wifi-manager` (visible in `hyprctl layers`). You can target it with any Hyprland `layerrule` — blur, shadows, animations, etc.

## Configuration

Configuration is loaded from `~/.config/wifi-manager/config.toml`. All fields are optional and fall back to defaults.

> **Note:** Runtime state (e.g., Night Mode enabled + temperature) is stored in `~/.config/wifi-manager/state.toml` and is managed by the app.

> **Tip (advanced):** If your system UI feels slow to reflect Wi-Fi state changes, you may get faster updates by switching NetworkManager's Wi-Fi backend from `wpa_supplicant` to `iwd`. This is system-wide (not specific to wifi-manager). It can also break Wi‑Fi entirely if misconfigured (especially WPA‑Enterprise), so change it only if you're comfortable undoing it.
>
> **Enable iwd backend (NetworkManager):**
>
> ```sh
> # Arch example
> sudo pacman -S iwd
>
> sudo mkdir -p /etc/NetworkManager/conf.d
> sudo tee /etc/NetworkManager/conf.d/wifi_backend.conf >/dev/null <<'EOF'
> [device]
> wifi.backend=iwd
> EOF
>
> # Apply changes (a reboot is the most reliable option)
> sudo reboot
> ```
>
> If Wi‑Fi doesn't come back after switching:
>
> ```sh
> # Some setups require iwd to be running explicitly
> sudo systemctl enable --now iwd.service
>
> # If you still have issues, revert to wpa_supplicant backend:
> sudo rm -f /etc/NetworkManager/conf.d/wifi_backend.conf
>
> # If you enabled iwd manually, disable it on revert:
> sudo systemctl disable --now iwd.service
>
> # Reboot again to fully reset networking state:
> sudo reboot
> ```

```toml
# Window position on screen.
# Options: center, top-right, top-center, top-left,
#          bottom-right, bottom-center, bottom-left,
#          center-right, center-left
position = "center"

# Margin offsets in pixels (only effective on anchored edges).
margin_top = 10
margin_right = 10
margin_bottom = 10
margin_left = 10

# Custom signal strength icons [weak, fair, good, strong]
# Bundled SVG names; custom font glyphs also remain supported.
signal_icons = ["wifi-manager-wifi-weak-symbolic", "wifi-manager-wifi-fair-symbolic", "wifi-manager-wifi-good-symbolic", "wifi-manager-wifi-strong-symbolic"]

# Primary Control Center tile icons (GTK icon-theme names).
wifi_icon = "wifi-manager-wifi-strong-symbolic"
bluetooth_icon = "wifi-manager-bluetooth-symbolic"
audio_icon = "wifi-manager-volume-high-symbolic"
power_battery_icon = "wifi-manager-battery-full-symbolic"
media_icon = "wifi-manager-music-symbolic"
system_icon = "wifi-manager-cpu-symbolic"

# Primary quick-control icons.
brightness_icon = "wifi-manager-sun-symbolic"
volume_icon = "wifi-manager-volume-high-symbolic"
night_mode_off_icon = "wifi-manager-moon-off-symbolic"
night_mode_on_icon = "wifi-manager-moon-symbolic"

# Network row icons (bundled/theme names or font glyphs).
lock_icon = "wifi-manager-lock-symbolic"
saved_icon = "wifi-manager-check-circle-symbolic"

# Session power actions (bundled/theme names or font glyphs).
logout_icon = "wifi-manager-logout-symbolic"
reboot_icon = "wifi-manager-reboot-symbolic"
suspend_icon = "wifi-manager-sleep-symbolic"
poweroff_icon = "wifi-manager-power-symbolic"

# Whether to show the panel immediately when the daemon starts (default: false)
show_on_start = false

# Last successfully applied standard charge limit (50, 60, 70, 80, 90, or 100).
# This is written by the app after a verified change; it is not a live reading.
# charge_limit = 80

# Alternative examples:
# signal_icons = ["▂___", "▂▄__", "▂▄▆_", "▂▄▆█"]
```

> **Note:** Margins only apply to edges the window is anchored to. For example, with `top-left`, only `margin_top` and `margin_left` have an effect. With `center`, no margins apply.

Every field is optional; omitted icon fields use the defaults shown above. The SVG
icons are embedded in the executable, so no icon-pack installation is needed.
Existing theme icon names remain valid. Network rows and quick controls also
accept font glyphs; remove an override to use the new default. Wi-Fi strength,
battery state, and audio mute/level still select
the matching icon from live service data. `charge_limit` is
only a remembered, validated preset: live hardware state takes precedence, and an invalid or unsupported saved value
is ignored. Use `wifi-manager --reload` to reload configuration and the user CSS while the daemon is running.

**Signal Icon Ranges:**

- `signal_icons[0]` (weak): 0-24% signal strength
- `signal_icons[1]` (fair): 25-49% signal strength
- `signal_icons[2]` (good): 50-74% signal strength
- `signal_icons[3]` (strong): 75-100% signal strength

## Theming

wifi-manager ships with a dark default theme. To customize, create:

```
~/.config/wifi-manager/style.css
```

Your CSS overrides the default theme. Start with the [small override example](examples/style.css). The [built-in stylesheet](resources/style.css) shows the available classes.

## Architecture

```
src/
├── main.rs                  # Thin process entry point and CLI parsing
├── lib.rs                   # Crate boundary and public launcher API
├── bootstrap.rs             # GTK/D-Bus startup and graceful shutdown wiring
├── config.rs                # Configuration loader (TOML)
├── state.rs                 # Persisted runtime state (TOML)
├── daemon.rs                # Session D-Bus daemon service (Toggle/Show/Hide)
├── error.rs                 # Typed process/control errors
├── process.rs               # Asynchronous subprocess boundary
├── domain/                  # Pure models and deterministic classification rules
│   ├── network.rs           # Network, SecurityType, Band
│   ├── bluetooth.rs         # BluetoothDevice, DeviceCategory, optional battery
│   ├── media.rs             # MPRIS metadata, arbitration, capabilities
│   ├── power.rs             # Battery and power-profile snapshots
│   ├── system.rs            # Generic Linux metrics and counter math
│   └── vpn.rs               # VPN profile and active-state models
├── app/
│   ├── mod.rs               # Application composition and event dispatch
│   ├── state.rs              # GTK-thread mutable application state
│   ├── scanning.rs          # WiFi scan logic and polling
│   ├── connection.rs        # WiFi toggle, network click, password actions
│   ├── live_updates.rs      # WiFi D-Bus signal subscriptions
│   ├── bluetooth.rs         # Bluetooth controller (scan, connect, power)
│   ├── bt_live_updates.rs   # Bluetooth D-Bus signal subscriptions
│   ├── media.rs             # Signal-driven MPRIS controller
│   ├── system.rs            # Background /proc and sysfs metric collector
│   ├── system_power.rs      # Battery, charge-limit, and profile controller
│   ├── controls.rs          # Wires GTK controls UI to backend managers
│   └── shortcuts.rs         # Keyboard shortcuts and hot-reload
├── controls/
│   ├── mod.rs               # Entry point for backend controls
│   ├── brightness.rs        # BrightnessManager (systemd-logind + sysfs)
│   ├── charge_limit.rs      # Charge thresholds and the privileged helper
│   ├── audio.rs             # AudioManager (libpulse-binding)
│   ├── night_mode.rs        # NightModeManager (wlr-gamma-control or KDE Plasma 6)
│   └── power.rs             # PowerManager (systemctl + Compositor exit)
├── dbus/
│   ├── proxies.rs           # NetworkManager D-Bus proxy traits (zbus)
│   ├── network_manager.rs   # High-level WiFi operations
│   ├── connection.rs        # NM connection settings builders
│   ├── bluez_proxies.rs     # BlueZ D-Bus proxy traits (Adapter1, Device1)
│   ├── bluetooth_manager.rs # High-level Bluetooth operations
│   ├── media.rs             # MPRIS session-bus adapters
│   ├── power.rs              # UPower and power-profiles-daemon adapters
│   └── vpn_manager.rs       # NetworkManager VPN/WireGuard operations
└── ui/
    ├── window.rs            # Layer-shell window and root detail stack
    ├── header.rs            # Header bar with tab switcher
    ├── home.rs              # Compact tile grid and typed Home handles
    ├── controls_panel.rs    # Persistent Brightness/Volume/Night Mode/session controls
    ├── audio.rs             # Audio output/input detail widgets
    ├── media.rs             # Home MPRIS card widgets
    ├── power.rs             # Battery, charge-limit, and profile widgets
    ├── system.rs            # System metric detail widgets
    ├── network_list.rs      # WiFi network list
    ├── network_row.rs       # WiFi network row widget
    ├── device_list.rs       # Bluetooth device list
    ├── device_row.rs        # Bluetooth device row widget
    └── password_dialog.rs   # Inline password entry
```

The `domain` layer has no GTK, D-Bus, Wayland, or operating-system side
effects. Backend adapters live under `dbus/` and `controls/`; the application
controller owns asynchronous work and GTK-thread state; `ui/` is responsible
for widget composition and presentation. This separation allows pure rules to
be tested without NetworkManager, BlueZ, or a running Wayland session.

### Development checks

Building requires `glib-compile-resources` from GLib's development tools. Tests
also require `dbus-daemon` in `PATH` for the isolated NetworkManager test bus.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
```

## Tech Stack

| Component           | Library                                 |
| ------------------- | --------------------------------------- |
| Language            | Rust                                    |
| UI framework        | GTK4                                    |
| Wayland integration | gtk4-layer-shell / wayland-client       |
| D-Bus client        | zbus (pure Rust, async-io backend)      |
| WiFi backend        | NetworkManager (D-Bus)                  |
| Bluetooth backend   | BlueZ (D-Bus)                           |
| Audio backend       | libpulse (PulseAudio or PipeWire-Pulse) |
| Power & Brightness  | systemd (systemctl + logind)            |
| Night Mode backend  | wlr-gamma-control or KDE Plasma 6 KConfig tools |
| Configuration       | serde + toml                            |
| CLI                 | clap                                    |

## License

MIT
