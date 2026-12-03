# Screenshots

Desktop screenshots were taken in KVM virtual machines with a GPU-accelerated display, see [VERIFICATION.md](VERIFICATION.md).
Effect animations are in [EFFECTS.md](EFFECTS.md).

## Headless and desktop

| Headless (real boot, serial console) | Desktop (KDE Plasma 6, Cupertino layout) |
|---|---|
| <img src="img/headless.png" width="420" alt="headless"> | <img src="img/desktop.png" width="420" alt="desktop"> |

## Layouts on KDE Plasma

| Cupertino | Redmond | Helsinki |
|---|---|---|
| <img src="img/layout-macos.png" width="280" alt="Plasma Cupertino layout"> | <img src="img/layout-windows.png" width="280" alt="Plasma Redmond layout"> | <img src="img/layout-linux.png" width="280" alt="Plasma Helsinki layout"> |

## Layouts on GNOME

GNOME Text Editor open in each layout.

| Cupertino | Redmond | Helsinki |
|---|---|---|
| <img src="img/vm-gnome-macos.png" width="280" alt="GNOME Cupertino layout"> | <img src="img/vm-gnome-windows.png" width="280" alt="GNOME Redmond layout"> | <img src="img/vm-gnome-linux.png" width="280" alt="GNOME Helsinki layout"> |

## Layouts on Hyprland

A waybar per layout.

| Cupertino | Redmond | Helsinki |
|---|---|---|
| <img src="img/vm-tiling-macos.png" width="280" alt="Hyprland Cupertino layout"> | <img src="img/vm-tiling-windows.png" width="280" alt="Hyprland Redmond layout"> | <img src="img/vm-tiling-linux.png" width="280" alt="Hyprland Helsinki layout"> |

## Live ISO and desktop upgrade

| Desktop ISO, UEFI | Desktop ISO, BIOS (SeaBIOS) | After `apt install kwick-desktop` on a headless image |
|---|---|---|
| <img src="img/iso-uefi-desktop.png" width="280" alt="UEFI boot"> | <img src="img/iso-bios-desktop.png" width="280" alt="BIOS boot"> | <img src="img/vm-clean-install-desktop.png" width="280" alt="after apt install kwick-desktop"> |

## Installer

| Welcome | Select a disk | Installing |
|---|---|---|
| <img src="img/installer-welcome.png" width="280" alt="installer welcome"> | <img src="img/installer-disk.png" width="280" alt="installer disk"> | <img src="img/installer-progress.png" width="280" alt="installer progress"> |

Text installer:

| Welcome | Disk | Summary | Installing |
|---|---|---|---|
| <img src="img/installer-tui-welcome.png" width="210" alt="text installer welcome"> | <img src="img/installer-tui-disk.png" width="210" alt="text installer disk"> | <img src="img/installer-tui-summary.png" width="210" alt="text installer summary"> | <img src="img/installer-tui-progress.png" width="210" alt="text installer progress"> |

## KwickOS Settings

| Appearance | Dock | Effects |
|---|---|---|
| <img src="img/settings.png" width="280" alt="Settings appearance"> | <img src="img/settings-dock.png" width="280" alt="Settings dock"> | <img src="img/settings-effects.png" width="280" alt="Settings effects"> |

| Agents | Shells | Privacy & Security |
|---|---|---|
| <img src="img/settings-agents.png" width="280" alt="Settings agents"> | <img src="img/settings-shells.png" width="280" alt="Settings shells"> | <img src="img/settings-privacy.png" width="280" alt="Settings privacy and security"> |

| Appearance: accent, highlight, sidebar icons and tinting | Keyboard | Local Models |
|---|---|---|
| <img src="img/appearance.png" width="280" alt="Settings appearance options"> | <img src="img/settings-keyboard.png" width="280" alt="Settings keyboard"> | <img src="img/local-models.png" width="280" alt="Settings local models"> |

Sound, Network and Bluetooth (no adapter in this VM) are native pages; Battery shows a fixture laptop battery:

| Sound | Network | Bluetooth |
|---|---|---|
| <img src="img/settings-sound.png" width="280" alt="Settings sound"> | <img src="img/settings-network.png" width="280" alt="Settings network"> | <img src="img/settings-bluetooth.png" width="280" alt="Settings bluetooth without an adapter"> |

| Battery | Displays | Focus |
|---|---|---|
| <img src="img/settings-battery.png" width="280" alt="Settings battery with usage charts"> | <img src="img/settings-displays.png" width="280" alt="Settings displays with Night Light and Keep Awake"> | <img src="img/settings-focus.png" width="280" alt="Settings focus"> |

| Accessibility | Touch & Tablet |
|---|---|
| <img src="img/settings-accessibility.png" width="280" alt="Settings accessibility"> | <img src="img/touch-settings.png" width="280" alt="Settings touch and tablet"> |

KDE System Settings with the KwickOS object icons, and a KDE app's settings dialog with the KwickOS switches, radio buttons
and accent default button:

<img src="img/settings-kde.png" width="860" alt="KDE System Settings">

<img src="img/kde-settings-dialog.png" width="860" alt="Dolphin settings dialog with KwickOS controls">

## Agents

An agent typing in Kate through `kwick-mcp`, with the control capsule and its Stop button at the top, and the consent dialog it
has to pass first:

| An agent using the desktop | Consent |
|---|---|
| <img src="img/agent-control.png" width="420" alt="An AI agent using the desktop"> | <img src="img/agent-consent.png" width="420" alt="Consent dialog for an AI agent"> |

## Built-in apps

| Software | Software, light | Updates |
|---|---|---|
| <img src="img/app-store.png" width="280" alt="Software"> | <img src="img/app-store-light.png" width="280" alt="Software, light"> | <img src="img/software-update.png" width="280" alt="Updates"> |

Software (Discover, an app page, search with the Flathub, Debian and Nix filters, Installed and Updates):

| Discover | An app | Search |
|---|---|---|
| <img src="img/app-store.png" width="280" alt="Software, Discover"> | <img src="img/store-app.png" width="280" alt="Software, an app page"> | <img src="img/store-search.png" width="280" alt="Software, search results"> |

| Search, Nix filter | Installed | Updates |
|---|---|---|
| <img src="img/store-search-nix.png" width="280" alt="Software, search filtered to Nix"> | <img src="img/store-installed.png" width="280" alt="Software, Installed"> | <img src="img/store-updates.png" width="280" alt="Software, Updates"> |

Apps, as a glass window and full screen (Settings > Dock > Open Apps as):

| Window | Full screen |
|---|---|
| <img src="img/apps-window.png" width="420" alt="Apps as a window"> | <img src="img/apps-fullscreen.png" width="420" alt="Apps full screen"> |

Checksums (Files > right-click) and What's Using This?:

| Checksums | What's Using This? |
|---|---|
| <img src="img/checksums.png" width="420" alt="Checksums"> | <img src="img/whats-using.png" width="420" alt="What's Using This?"> |

| Glance | Capture | Send Nearby |
|---|---|---|
| <img src="img/quick-look.png" width="280" alt="Glance"> | <img src="img/capture.png" width="280" alt="Capture"> | <img src="img/nearby-share.png" width="280" alt="Send Nearby"> |

| Clipboard history (Meta+V) | Quick Settings | Quick Settings, light |
|---|---|---|
| <img src="img/clipboard.png" width="280" alt="Clipboard history"> | <img src="img/control-center.png" width="280" alt="Quick Settings"> | <img src="img/control-center-light.png" width="280" alt="Quick Settings, light"> |

Keyboard Shortcuts (Cmd+/ in the Cupertino layout, Meta+K elsewhere), searchable and grouped by category:

<img src="img/keyboard-shortcuts.png" width="860" alt="Keyboard shortcut cheat sheet over the desktop">

Snapshots: [SNAPSHOTS.md](SNAPSHOTS.md).

## Touch mode

Larger touch targets on (Settings > Touch & Tablet): finger-sized window buttons, sidebar rows, scroll bars and menu rows, and a
touch-and-hold context menu.

| Settings | Files | Software |
|---|---|---|
| <img src="img/touch-tablet-mode.png" width="280" alt="Touch & Tablet with touch sized targets"> | <img src="img/touch-files.png" width="280" alt="Files with touch targets"> | <img src="img/touch-store.png" width="280" alt="Software with touch targets"> |

<img src="img/touch-context-menu.png" width="860" alt="Context menu with taller rows">

## Icons and fonts

Icon themes, left to right: Cupertino, Redmond, Helsinki.

<img src="img/icons.png" width="860" alt="icons">

<img src="img/fonts.png" width="860" alt="fonts">

## Files and Terminal

| Cupertino | Redmond | Helsinki |
|---|---|---|
| <img src="img/files-macos.png" width="280" alt="Files Cupertino"> | <img src="img/files-windows.png" width="280" alt="Files Redmond"> | <img src="img/files-linux.png" width="280" alt="Files Helsinki"> |

<img src="img/terminal-tools.png" width="860" alt="Terminal tools">

## Apps

| Steam | Darling | kfetch |
|---|---|---|
| <img src="img/steam.png" width="280" alt="Steam"> | <img src="img/darling.png" width="280" alt="Darling"> | <img src="img/kfetch.png" width="280" alt="kfetch"> |
