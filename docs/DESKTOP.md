# The KwickOS desktop

`apt install kwick-desktop` turns any KwickOS system into a desktop: KDE Plasma 6 with three layouts, [Kwick Effects](EFFECTS.md),
a settings app, an icon theme per layout, per-layout fonts, native Steam and automatic GPU driver setup. The desktop live ISO boots
straight into it. Installation is covered in [INSTALL.md](INSTALL.md), and all screenshots are in [SCREENSHOTS.md](SCREENSHOTS.md).

## Layouts

`kwick-layout macos|windows|linux` switches the whole look at once: window buttons, panel or dock position, fonts, icons, wallpaper
and Files sidebar. It applies to **KDE Plasma** (default), **GNOME** and **Hyprland** (the `kwick-hyprland` package). Every layout
is dark by default; `kwick-layout appearance light|dark` (or Settings, Appearance) switches all of them, the desktop, Qt and GTK
apps and the KwickOS apps between light and dark. The choice is kept in `~/.config/kwick/appearance`. The wallpapers are dark in
both modes (KwickGlass, KwickFluent, KwickOS), so the transparent macOS menu bar keeps white text, icons and clock in light mode
too, as macOS does over a dark wallpaper, while its menus, popups, windows and the dock turn light. On Plasma the menu bar is the
`org.kwickos.menubar` panel containment (the stock panel drawn with the Complementary colors), on GNOME the `kwick-menubar`
extension keeps white panel text in `stylesheet-light.css`, and on Hyprland the macOS waybar keeps its white glyphs.

* **macOS** (default): a full-width menu bar flush to the screen edges with a white KwickOS mark and a one-line clock
  ("Sun Nov 15  9:41 AM", the `org.kwickos.clock` applet with a calendar popup), a floating dock with 48 px icons, and
  traffic-light buttons at the top left of windows with 10 px corners, a hairline edge and a large soft shadow, and
  macOS menus from the `KwickMac` widget style. The KwickOS mark opens the KwickOS menu (`org.kwickos.applemenu`: About This
  Computer, System Settings, Software, Force Quit, Sleep, Restart, Shut Down, Lock Screen, Log Out). Next to the clock sits
  Quick Settings (`org.kwickos.controlcenter`): Wi-Fi, Bluetooth with a device list, network, Focus (Do Not Disturb), Night
  Light, display brightness, sound and now playing; volume and brightness leave the menu bar for it. On laptops the menu bar
  shows the battery like macOS (`org.kwickos.battery`: "87%" then the battery, a bolt while charging, a plug when the adapter
  holds it, yellow in Low Power Mode, red at 10%); it takes no space without a battery and replaces Plasma's tray battery. Every Qt menu (app menus
  in the menu bar, context menus, dock and tray menus) is drawn like macOS 27: 12 px rounded translucent panels with a soft
  shadow, 24 px rows with an inset accent highlight, glyph shortcuts (⌃⌥⇧⌘) and icons only in menus where every item has
  one. Menu bar titles and open menu bar items get the same inset rounded highlight. GTK 3 menus and GTK 4 popover menus
  follow the same metrics. Firefox ESR ships with `browser.tabs.inTitlebar` off
  (`/usr/lib/firefox-esr/defaults/pref/kwick.js`), so it gets the same title bar, corners and shadow as every other window
  instead of drawing its own tab strip in the title bar. The dock is the `org.kwickos.dock`
  applet: pinned and running apps with a white dot under running ones, no hover or active boxes, a name label in a glass capsule
  above the hovered icon, a gentle magnification (`kwick-dock magnify on|off`, also in Settings), a bounce while an app launches or
  asks for attention, a darker icon while pressed, a thin separator and the Trash (drop files on it, right-click to empty).
* **Windows 11**: a 48 px centered taskbar (24 px icons in 44 px buttons, accent pill under the focused app, grey pill under
  running ones) with Start, Search and Task View. Start (`org.kwickos.start`) has the search box, Pinned (8 columns, Show all),
  Recommended, All apps as Category, Grid or List, and the account and power menus; Meta opens it. Quick Settings
  (`org.kwickos.quicksettings`) groups the network, volume and battery icons and opens Wi-Fi, Bluetooth, VPN, Airplane mode,
  Energy saver and Night light tiles, brightness and volume sliders, media controls and sound output, Wi-Fi, Bluetooth and VPN
  pages. The clock (`org.kwickos.notificationcenter`) opens notifications with the calendar and a Focus session, and
  its right edge peeks at the desktop. Alt+Tab uses a Windows 11 style card switcher (`kwick_fluent`), flyouts have 8 px corners
  and a soft shadow, and windows have 32 px title bars with 46x32 caption buttons and a red close hover. The shared Fluent QML
  controls live in `/usr/share/kwick/qml/fluent`. Light and dark follow `kwick-layout appearance` (KwickFluent / KwickFluentLight;
  the blue bloom wallpaper stays the same in both). Start shows the AccountsService face (`/var/lib/AccountsService/icons/<user>`, falling
  back to the KwickOS face) and the account's full name. Qt menus come from the `KwickFluent` widget style: 8 px rounded acrylic panels
  with a 1 px border, 32 px rows with a subtle rounded hover (no accent fill), icons on the left, Windows shortcut text
  (Ctrl+Shift+N, Alt+Enter) on the right and thin chevrons; GTK 3 menus and GTK 4 popover menus get the same metrics. Snap layouts
  (`kwick_snaplayouts`, a KWin script): hovering a window's maximize button or pressing Meta+Z opens the flyout with halves,
  two-thirds, thirds, half plus quarters, quarters and a wide center layout (arrows and Enter work after Meta+Z). Meta+Left and
  Meta+Right snap halves, Meta+Up maximizes or turns a half into its top quarter, and Meta+Down restores a maximized window,
  turns a half into its bottom quarter or minimizes.
* **Linux**: a thin top bar (launcher, centered clock, tray) with a floating dock on the left.

GNOME and Hyprland follow the Plasma layouts. In macOS the 28 px menu bar shows the focused app's name in bold (GNOME adds App,
Window and Help menus; Hyprland has no global menu), and the dock has the same pinned apps in the same order (Files, Firefox,
Terminal, Text Editor, Software, Settings), running dots, a separator and Trash. In Windows the 48 px taskbar has Start, Search,
the same pinned apps plus Steam, an underline under running apps and a two-line clock. The macOS launcher on Hyprland (fuzzel) opens
near the top like the macOS search bar and the Windows one opens above the taskbar like Start. Running GTK 4 apps pick up the window buttons of
a new layout when they are restarted.

On Hyprland the macOS menu bar is a fully transparent 32 px waybar: the KwickOS logo, the focused app in bold, the workspaces, then
the status icons drawn with the same 22 px white KwickOS tray glyphs as Plasma (network, volume, Bluetooth, VPN, the battery
percentage then its level with charging; waybar hides it without a battery), spaced evenly, and the date and time as "Wed Nov 18  1:37 AM". The dock floats centred at the bottom and is always shown.
hyprbars draws a 28 px #323232 title bar with the traffic lights on the left, vertically centred; windows have a 10 px radius, a
1 px light rim and a soft shadow, and stay opaque unless the transparency effect is on. swaylock uses the KwickOS dark palette with
an accent-coloured ring (swaylock shows no user picture; SDDM shows the KwickOS avatar).

On GNOME the macOS layout is applied at the first GNOME login (`/usr/lib/kwick/gnome-session-init`), so the session never starts in
the overview. The `kwick-menubar` extension makes the top bar a fully transparent 32 px bar: the KwickOS logo, the focused app in
bold with App, Window and Help menus, then white 22 px KwickOS tray glyphs (GNOME's own battery-level, power-profile, VPN and
power names included), evenly spaced, and "Wed Nov 18  1:37 AM". Dash to Dock sits centred at the bottom, always shown, with
Blur my Shell glass (`pipeline_kwick_dock`, 18 px corners matching the dock). GTK windows get traffic lights on the left, vertically
centred, a #323232 title bar, #1e1e1e content and 10 px corners. GTK 3 windows keep square bottom corners. The live user and new
users get the KwickOS avatar through AccountsService, and `/usr/share/gdm/dconf/90-kwickos-settings` removes the Debian logo if
GDM is installed.

The dock is configured with `kwick-dock` (position, icon size, autohide, floating, magnification, pinned apps). The same options are in the Settings
app. Hot corners are set with `kwick-hotcorners set top-left|top-right|bottom-left|bottom-right ACTION` or the "Hot Corners…" sheet on
the Dock page, and all four start as none (macOS's bottom-right Quick Note has no KwickOS counterpart). On KDE the actions are
Mission Control (`[Effect-overview] BorderActivate`), Application Windows and All Windows (`[Effect-windowview]
BorderActivateClass` and `BorderActivateAll`), Desktop, Launchpad and Lock Screen (`[ElectricBorders]` `ShowDesktop`,
`ApplicationLauncher`, `LockScreen`) and Search (the `kwick_hotcorners` KWin script, which toggles `kwick-spotlight`); a corner holds
one action at a time. GNOME has only its top-left Activities corner (`enable-hot-corners`); sway and Hyprland have none, and the
button is hidden there. Window decorations (KwickGlass, KwickFluent), three color schemes, the Plasma panel themes (kwick-glass, kwick-fluent),
the Terminal profiles are generated by `desktop/gen-theme.py`, the wallpapers by `desktop/gen-wallpapers.py`. The macOS layout uses Apple's dark-mode colours and
Terminal.app's Basic palette, the Windows layout uses the WinUI dark theme resources and Windows Terminal's Campbell palette; every
value and its source is in [PALETTE.md](PALETTE.md).

Other desktops install with `kwick-desktop install xfce|cinnamon|mate|lxqt` and are chosen with `kwick-desktop switch`.

Desktop shells (Plasma, GNOME Shell, Hyprland with Waybar, Sway, and Dux Shell or Noctalia on Hyprland) are switched under Settings,
Shells, or with `kwick-desktop shell NAME`; terminal shells and prompt presets with `kwick-shell`. See [SHELLS](SHELLS.md).

## KwickOS Settings

`kwick-settings` is a QML app with pages for Appearance (layout and accent color), Dock, Effects, Fonts, Desktop Session, Shells,
Keyboard (every shortcut, recorded with a click; `kwick-settings keyboard`, see [KEYS](KEYS.md)), GPU,
Gaming, VPN, Storage and About (name, processor, graphics, memory, startup disk, display, kernel; `kwick-settings about`) and Updates (updates, automatic updates and kernels; `kwick-settings software-update`, see [UPDATES](UPDATES.md)). It runs in `/usr/lib/kwick/kwick-settings-app` (built from `src/kwick-settings`), which sets the Wayland app id to `kwick-settings`, so KWin (Alt+Tab, Overview, window icons), the dock and the taskbar match `kwick-settings.desktop`; without that binary it falls back to `qml6` with the app id `org.kwickos.settings.qml`, which `kwick-settings.desktop` names in `StartupWMClass`. It tells you when no GPU compositor is running and offers to install `kwick-gpu`. KDE System Settings uses
the same KwickOS object icons.

The accent color defaults to Apple's orange in the macOS layout (`#FF9F0A` dark, `#FF9500` light; links stay blue) and to each
layout's own accent elsewhere. Appearance shows macOS-style swatch rows: Apple's eight accents, nine deeper ones (deep blue,
indigo, teal, forest, crimson, burnt orange, plum, brown, slate) and a custom colour picker. Picking one runs
`kwick-layout accent NAME` (or `'#RRGGBB'`), which stores it in `~/.config/kwick/accent`, derives the fill, hover, pressed,
text and selection shades with contrast checks and applies them live to KDE, GTK, GNOME Shell and the Hyprland and sway
configs in every layout; `kwick-layout accent default` goes back to the layout's accent. Below the swatches are macOS-style
popup buttons for the Highlight color (list and text selection: the accent, graphite or any colour; `kwick-layout highlight`)
and the Sidebar icon color (neutral or accent; `kwick-layout sidebar`), and the "Allow wallpaper tinting in windows" switch
(`kwick-layout tint`). In the macOS layout sidebars use a subtle grey rounded selection and neutral icons by default, and
wallpaper tinting is on while KWin's blur is on. `kwick-layout` writes the derived colours to `~/.config/kwick/colors.json`
(`kwick-layout colors --json`), which Settings and Software read. When upgrading from a release with the blue default, the first
`kwick-layout` run records an earlier choice: an `AccentColor` in `kdeglobals` that is one of the Settings colours other than
blue, or blue when GNOME's `accent-color` was also set to blue in the user's dconf (only Settings writes it on Plasma), is kept.
Everyone else follows the new default, and the next login applies orange once. See [PALETTE](PALETTE.md#accent).

## Keyboard shortcuts

One keymap drives the shortcuts of Plasma, GNOME, Hyprland and sway. Meta+K (Cmd+/ in the macOS layout, both in the tiling
sessions) opens a searchable cheat sheet that can also run any action; Settings > Keyboard records new shortcuts with a click,
warns about conflicts with KwickOS and with the desktop's own shortcuts, and resets, imports and exports them; `kwick-keys` does
the same from a terminal. Hyprland and sway read their keyboard bindings from the generated `kwick-keys.conf` include. The default
shortcuts per layout, the chord rules and how each session is written are in [KEYS](KEYS.md).

## Search

<img src="img/spotlight.png" width="420" alt="Search, dark"> <img src="img/spotlight-light.png" width="420" alt="Search, light">

On Plasma, Cmd+Space (Meta+Space) opens Search in every layout, and Win+S does too in the Windows layout (it takes
Win+S from "Stop Current Activity"). Meta on its own keeps its layout's meaning (nothing on macOS, Start on Windows, the launcher
on Linux), and Alt+Space stays KRunner. The Search button on the Windows taskbar and `kwick-search` open it as well. On GNOME
Super+Space opens it through the `kwick-spotlight` Shell extension (Super+S keeps the overview), and the Search button of the
Windows taskbar opens it too; on Hyprland and sway Super+Space opens it (Super+D stays fuzzel), and so does the Search button
of the Windows waybar. `kwick-search` asks the running instance over D-Bus with `gdbus`, so a key press costs no Qt start-up.

It is a centered 680 px Liquid Glass bar at a fifth of the screen height that grows into one panel with the results: a Top Hit,
then groups (Applications, System Settings, Actions, Documents, PDF Documents, Images, Folders, Calculator, Windows and more), up
to five per group, with the top hit's name completed in grey as you type. It searches:

* apps, System Settings pages and the KwickOS Settings pages (read from the Settings app, so new pages show up by themselves),
* files and folders in your home folder,
* actions: Lock Screen, Sleep, Restart, Shut Down, Log Out, Light or Dark Mode (`kwick-layout appearance`), Wi-Fi on or off,
  connect or disconnect each VPN profile (`kwick-vpn`) and switching the layout,
* calculations and unit conversions, open windows, paths and shell commands.

There are no web results or suggestions. The four buttons at the right of the bar (Cmd+1 to Cmd+4) browse Applications, Recent
Files, Actions and the clipboard history (when the clipboard applet runs). Up and Down move, Cmd+Up and Cmd+Down jump between
groups, Return opens, Cmd+Return shows a file in Files, Tab or Right takes the completion, Esc clears the text and closes on the
second press, and a click outside closes it. It follows the appearance (`~/.config/kwick/appearance`, dark by default), the accent
color (`AccentColor` in `kdeglobals`, macOS orange when unset) and the window corner radius, and keeps the last search for the next
time.

Every key typed after the shortcut lands in the field, even when typed at once. On Plasma, Hyprland and sway Search is a
layer-shell surface that stays mapped as a 1x1 transparent surface below the desktop while closed; opening it moves it to the
overlay layer with exclusive keyboard focus in one commit, so the compositor routes the next key to it before the first frame is
drawn. The QML is loaded at start and the runners are loaded one at a time between events, so the shortcut is never stuck behind
them, and the UI is drawn by Qt Quick's software renderer, which keeps the main thread free (with GL on a slow GPU, resizing the
surface and syncing frames stalled it for 100 to 700 ms, long enough for client-side key repeat to double letters). GNOME has no
layer shell, so there it is a frameless maximized window that closes when it loses focus; the extension grabs the keyboard when
Super+Space is pressed, keeps the typed text (and Return or Esc) until the Search window is shown, hands it over with
`kwick-spotlight --append=TEXT [--submit]` and only then gives the window the keyboard, so nothing is lost or reordered.

Where it runs decides the material: Liquid Glass or KWin blur on Plasma, Hyprland's blur (`layerrule = blur, kwick-spotlight`) on
Hyprland, and a solid panel on GNOME and sway. Actions use the session's own commands: the logout prompt on Plasma, the GNOME
session manager on GNOME, `swaylock` and logind elsewhere (without "…", as nothing asks first). On GNOME the GNOME Settings panels
are results too.

`kwick-spotlight` is a small Qt Quick program (`src/kwick-spotlight`) that runs from login and uses KRunner's runner plugins as its
backend, so it needs no extra service. Its own runner, `krunner_kwick` (also used by KRunner), adds the KwickOS Settings pages,
the actions and the files. The file index is the names and dates of everything in your home folder except hidden folders,
`node_modules` and `__pycache__`, kept in memory (a few MB for 100,000 files), built in the background the first time you search
and refreshed when it is older than 90 seconds as Search opens; there is no indexing daemon and nothing is written to disk.
Baloo and plocate are not used. The runners run inside `kwick-spotlight`, so KRunner and Plasma need not be running. The runners can
be changed with `Runners=` in the `[General]` group of `~/.config/kwickspotlightrc` (the default on Plasma is `krunner_kwick,
krunner_services, krunner_systemsettings, calculator, windows, locations, krunner_shell`; elsewhere `krunner_kwick, calculator,
locations, krunner_shell`, with apps matched by `krunner_kwick` so no KDE activity service is started);
`kwick-spotlight --list-runners` lists the installed ones, `--query TEXT` and `--mode apps|files|actions|clipboard` open it with
text or a browse mode, and `KWICK_SPOTLIGHT_TRACE=1` logs open and keystroke timings.

## Glance

Press Space on a file in Files and a preview window opens at once; Space or Esc closes it, the arrow keys move to the next file,
Return opens it in its default app ("Open with …" in the toolbar), F goes full screen, Ctrl+C copies the file. Cmd+Y (Ctrl+Y)
previews the selected file in Search, and the Files context menu has "Glance" too.

It previews images (animated GIF and WebP play, Ctrl+scroll or double-click zooms), PDF (every page, rendered with Poppler),
video and audio (Qt Multimedia with FFmpeg, with a scrubber), text and source code with syntax highlighting (KSyntaxHighlighting,
the same themes as Kate), Markdown rendered as a document, archives (zip, tar, 7z, rar, deb, iso and more, listed with libarchive
without unpacking), folders, fonts (a type specimen) and, when LibreOffice is installed, office documents (converted to PDF once
and cached in `~/.cache/kwick/quicklook`). Anything else gets a large icon with kind, size and dates. The window follows the
appearance, accent color and corner radius, and sizes itself to the content.

`kwick-quicklook` (`src/kwick-quicklook`) is one Qt Quick binary that stays running for three minutes after the last preview so
the next Space is instant. It owns `org.kwickos.QuickLook` and also implements GNOME's `org.gnome.NautilusPreviewer2`, so
Nautilus's own Space key opens it, and arrow keys move Nautilus's selection. In Dolphin a small plugin
(`kf6/overlayicon/kwick_quicklook_dolphin.so`, loaded by Dolphin itself) catches Space only in the file view, never while you
rename or type in a field or type-ahead, reads the selection, and lets the arrow keys move Dolphin's own selection while the
preview follows. `KWICK_QUICKLOOK_NO_SPACE=1` turns the Dolphin key off; `KWICK_QUICKLOOK_TRACE=1` logs it.

## Capture

Cmd+Shift+S on Plasma, Super+Shift+S on GNOME, Hyprland and sway (and Print / Shift+Print on Hyprland and sway) open the Capture
bar: Entire Screen, Window, Selection, Record Screen, Record Selection, Copy Text and Pick Color, with Options for the save folder
(Desktop, Pictures or only the clipboard), a 5 or 10 second timer, the microphone and the pointer. Every capture is copied to the
clipboard and saved as "Screenshot 2026-11-21 at 14.03.22.png"; a thumbnail in the corner opens Markup (pen, highlighter,
line, arrow, rectangle, oval, text, redact, crop, undo) or can be dragged into another app. Copy Text recognizes the text in a
selection with Tesseract on the device (installed the first time you use it, about 10 MB) and puts it on the clipboard; Pick
Color shows HEX, RGB and HSL with copy buttons and keeps recent colors. The Screenshot app and Search's Capture actions open
the same tool. Backends: KWin's ScreenShot2 or Spectacle on Plasma, the screenshot and screencast portals with GStreamer on
GNOME, grim, slurp and wf-recorder on Hyprland and sway.

## Clipboard history

Super+V opens Search's clipboard view on every desktop: search everything you copied, Return copies it back, Cmd+Return pins
or unpins it (pinned items stay on top). On Plasma the history is Klipper's; on GNOME the `kwick-clipboard` Shell extension keeps
it and on Hyprland and sway `kwick-clipboard watch` (wl-paste) does, in `~/.local/share/kwick/clipboard` (200 text items,
1 MB each, nothing marked as a password by a password manager). Pins live there on every desktop. `kwick-clipboard clear` empties
the history.

## Privacy & Security

The Privacy & Security page in Settings shows which apps use the camera, microphone or screen right now (from PipeWire and
open `/dev/video*` devices, refreshed every 2.5 seconds), lists what sandboxed apps were allowed through the desktop portal
(camera, location, screenshots, background activity, notifications) with a switch and Reset for each, and the Secure Boot,
disk encryption and Host Security ID state. Firmware updates for UEFI, SSDs, docks and other devices come from the LVFS through
fwupd, installed from the page on first use. Waybar shows screen-sharing and microphone indicators on Hyprland and sway; Plasma
and GNOME show their own.

## Icons

Each layout has its own icon theme. All of them are generated as SVG by `tools/icons/gen-icons.py` and set by `kwick-layout` for
Plasma, GNOME and Hyprland:

| layout | theme | style |
|---|---|---|
| macOS | `KwickOS` | squircle apps with layered gradients, light-blue folders with embossed glyphs, neutral or accent sidebar glyphs (`kwick-layout sidebar`) |
| Windows | `KwickOS-Fluent` | white line icons for places, folders, actions, status and file types, flat Fluent app tiles |
| Linux | `KwickOS-Linux` | Tokyo Night squircles |

Menubar status glyphs (volume, network, VPN, battery, brightness, devices, notifications, bluetooth, updates) come from
`tools/icons/gen-tray.py <icon-theme-dir>`, run by `gen-icons.py macos` on `desktop/rootfs/usr/share/icons/KwickOS`. They
are white 22x22 glyphs in one 14 px optical box (battery, hard disk and the expander arrow are optical exceptions). Plasma 6
no longer reads `icons/*.svg` from a Plasma style, so these live in the icon theme.

<img src="img/icons.png" width="860" alt="The three icon themes: macOS, Windows, Linux">

## Fonts

Each layout has its own UI and monospace fonts, applied by `kwick-layout`:

| layout | UI | monospace |
|---|---|---|
| macOS | Inter / Inter Display | JetBrains Mono |
| Windows | Selawik | Cascadia Code |
| Linux | Ubuntu Sans | Ubuntu Sans Mono |

Fontconfig aliases map the familiar names (Segoe UI, Calibri, Consolas, SF Pro, Helvetica Neue, Ubuntu) to these.
`kwick-fonts msfonts` fetches the real Microsoft core fonts after you accept the EULA.

## Force Quit Applications

**Cmd+Option+Esc** in the macOS layout, **Force Quit…** in the KwickOS menu, or "Force Quit" in Search opens a small window like
macOS's (`kwick-force-quit`, `/usr/share/kwick/force-quit/ForceQuit.qml`): one row per running app with its icon and name, red
"(Not Responding)" when KWin reports the app as unresponsive (its `unresponsive` flag or the caption suffix) or the process is
stopped or stuck in the kernel, and a Force Quit button with a confirmation sheet ("Do you want to force “Kate” to quit? You will
lose any unsaved changes."). Ctrl- or Cmd-click and Shift-click select several apps, the arrows and type-ahead move, Return asks,
Esc closes. Files (Dolphin or Nautilus) gets **Relaunch** instead, like Finder, and on Plasma a "Desktop & Dock" row (Taskbar,
Panel in the other layouts) relaunches plasmashell. Quitting sends SIGTERM, waits three seconds and sends SIGKILL, only to your
own processes, and never to the compositor, the session or the window itself; each process is named by PID and start time, so a
reused PID is never hit. The list comes from KWin (a short script over D-Bus) on Plasma, `hyprctl clients` and `swaymsg -t get_tree`
on the tiling sessions, and running processes with a Wayland or X11 connection that match an app on GNOME. It follows the layout,
light or dark and the accent colour. While an AI agent controls the computer the same keys stop the agent instead ([KEYS](KEYS.md)).

## Quick Actions

Right-click images, PDFs, videos or audio in Files (Dolphin) and open **Quick Actions**, like Finder. Images: Rotate Left and Rotate
Right (edit in place), Convert Image (JPEG, PNG, HEIF, WebP; Small 640, Medium 1280, Large 2560 px or Actual Size; keep or remove
metadata) and Remove Location & Metadata (keeps the colour profile). Create PDF joins the selected images and PDFs into one PDF in
name order. Videos: Encode for Sharing (H.264 and AAC MP4, 720p or 1080p, never upscaled) and Make GIF. Audio: Convert Audio to M4A
(AAC) or MP3, keeping tags and cover art. New files are saved next to the original ("name copy.png", "name copy 2.png") and never
overwrite anything. Choices use kdialog on Plasma and zenity elsewhere; results and errors appear as notifications. The menus are
`/usr/share/kio/servicemenus/kwick-quick-actions-*.desktop`, all backed by `kwick-quick-action`, which also works from a terminal
(`kwick-quick-action convert --format png --size medium -- *.heic`). In GNOME Files the same actions are under Scripts > Quick
Actions for accounts created after install (`/etc/skel/.local/share/nautilus/scripts`).

## Checksums

Right-click one or more files in Files (Dolphin) and choose **Checksums…**, or Scripts > Checksums in GNOME Files (a long press
opens the same menu on touch screens). A small window (`kwick-checksums`, `/usr/share/kwick/checksums/Checksums.qml`) shows the
MD5, SHA-1, SHA-256, SHA-512, SHA3-256, SHA3-512 and BLAKE2b of each file in monospace with a copy button per value and Copy All.
The file is read once, feeding all seven hashes in parallel threads, with a progress bar for large files; closing the window
stops the work. Paste the checksum from a download page into "Compare with a Checksum" and the window says which algorithm (and
which file, with several selected) it matches, ignoring case, spaces, colons, an `sha256:` prefix, a whole `sha256sum` or BSD
`SHA256 (file) = …` line and SRI `sha256-…` values. Checksum files next to the file are checked automatically: `file.sha256`,
`file.sha256sum`, `file.md5` and the other algorithms, `SHA256SUMS`, `SHA512SUMS`, `MD5SUMS`, `B2SUMS`, `*-CHECKSUM` (Fedora),
`checksums.txt`, clear-signed `SHA256SUMS.asc` and any `*.sha256`/`*.md5` that lists the file; each gives a green "Verified" or a
red "Doesn’t match" line (the signature itself is not checked). Folders and files on remote locations are listed with a note
instead of a checksum. From a terminal: `kwick-checksums print [--json] FILE…` and `kwick-checksums compare EXPECTED FILE…`;
without a display `kwick-checksums FILE…` prints the same table. The menu entry is
`/usr/share/kio/servicemenus/kwick-checksums.desktop`; the GNOME Files script is in `/etc/skel/.local/share/nautilus/scripts`
for accounts created after install.

## What's Using This?

Right-click a file, folder or drive in Files (Dolphin) and choose **What’s Using This?**, or Scripts > Whats Using This in GNOME
Files, when a USB drive says "target is busy" or a file can't be deleted. A small window (`kwick-whats-using`,
`/usr/share/kwick/whats-using/WhatsUsing.qml`) lists every app that holds it, grouped by app with the name and icon Force Quit uses
(a shell or script is shown under the terminal or app that started it), with the PID, the user and what it holds: an open file,
an open folder, the working folder, a running program or a file loaded into memory, as "USB Stick/Movies/movie.mkv". For a folder
or drive everything inside it counts, plus drives mounted inside it and disk images attached from it. It reads `/proc` directly
(file descriptors, cwd, root, exe and maps) and refreshes every 2 seconds. **End** sends SIGTERM; if the app is still running 3
seconds later the button turns into **Force End** (SIGKILL). **End All** ends everything that can be ended; desktop components
(plasmashell, KWin and the like) are listed as "Part of the desktop" and never ended. Only your own processes can be seen without
privileges, so **Check as Administrator…** starts a root helper through `pkexec` (`org.kwickos.whatsusing`, one password prompt
per window) that adds other users' and system processes and can end them. When nothing is left the window says "Nothing is using
this." with "You can move or delete it now." (or "You can eject it now." for a drive), and for a removable drive, offers **Eject** (`udisksctl unmount`, then `power-off`).
From a terminal: `kwick-whats-using PATH…` prints a table and `kwick-whats-using --json PATH…` the same as JSON; both exit 1 when
something uses PATH and 0 when nothing does (run with sudo to include other users). The menu entry is
`/usr/share/kio/servicemenus/kwick-whats-using.desktop`; Dolphin's Places panel has no service menus, so for a drive right-click it
in the folder that contains it (`/media/USER`).

## Emoji & Symbols

**Ctrl+Cmd+Space** in the macOS layout and **Win+.** in the Windows layout (Super+. on Linux) open the emoji and symbol picker:
Plasma's Emoji Selector, GNOME Characters on GNOME, and the Emoji Selector window on Hyprland and sway. Pick a character and it is
copied, ready to paste.

## Files and Terminal

Apps show neutral names: **Files** (Dolphin), **Terminal** (Konsole), **Text Editor** and **Software** (Discover). This is done with
a private `en_KW` message catalog generated by `desktop/gen-files-l10n.py`. The Files sidebar is titled per layout ("Favorites" on
macOS, "Quick access" on Windows).

## Gaming

`steam` enables the i386 architecture through kpkg multiarch, installs Debian's `steam-installer`, downloads the client and runs it
(the kernel has IA32 emulation). If the native install fails, `steam` falls back to the Flathub build.

`kwick-gaming` is a modular, Bazzite-style setup, also in Settings, Gaming (status plus Install and Remove per module):

```sh
kwick-gaming list | status | install <module...> | remove <module...> | all
```

Modules: `steam`, `gamescope-session` (Gaming Mode: Steam in Gamescope like SteamOS, on the login screen, as a boot target and with
passwordless Switch to Desktop and Return to Gaming Mode; see [GAMING.md](GAMING.md#gaming-mode)),
`proton` (ProtonUp-Qt and pinned GE-Proton), `launchers` (Lutris, Heroic, Bottles), `overlay` (MangoHud, GameMode, vkBasalt),
`controllers`, `handheld` (HHD), `waydroid`, `decky`, `streaming` (Sunshine and Moonlight), `rgb` (OpenRGB) and `tweaks` (zram,
sysctl, ntsync, I/O schedulers). x86-only modules say so on arm64 and riscv64. Details and the comparison with Bazzite:
[GAMING.md](GAMING.md).

## VPN

WireGuard is built into every kernel flavor. The desktop ships NetworkManager plugins for OpenVPN, OpenConnect (AnyConnect,
GlobalProtect, Fortinet, Pulse), vpnc, L2TP/IPsec, strongSwan and SSTP, so VPNs show up in the Plasma network applet, the GNOME
quick settings and the Hyprland bar. Plasma gets its own VPN menu bar item (`org.kwickos.vpn`): a VPN badge in the macOS menu
bar next to the network icon, and a tray icon on Windows and Linux, shown while at least one VPN profile exists, with a switch per
profile, connect time and tunnel address. `kwick-vpn` works on both editions; see [VPN.md](VPN.md).

## Bluetooth

`kwick-bluetooth` is the shared Bluetooth backend on top of `bluetoothctl`, independent of the layout and the desktop:
`status`, `list` (address, name, connected, battery, icon), `json`, `power on|off|toggle`, `connect|disconnect|toggle
<address>`, `menu` (a fuzzel menu with the paired devices) and `settings` (the Bluetooth settings of the running desktop).
Plasma gets the Bluetooth agent, pairing and settings from `bluedevil` and the device list in Quick Settings; the Hyprland and
sway bars open `kwick-bluetooth menu` on click and the settings on right-click; GNOME uses its own Quick Settings.

## GPUs

`apt install kwick-gpu` (or `kwick-gpu install`) detects the GPUs and installs the matching drivers and firmware. It also runs after
`apt install kwick-desktop`. `kwick-gpu` alone shows the plan.

| hardware | driver path |
|---|---|
| AMD, Intel | in-kernel amdgpu / i915 / xe with Mesa (RADV, radeonsi, iris, ANV) and firmware |
| NVIDIA Turing and newer | NVIDIA open kernel modules (pinned release) plus userspace from NVIDIA's Debian 13 repository |
| NVIDIA older | nouveau with Mesa NVK |
| Apple Silicon | Asahi kernel variant (`kwick-kernel-asahi`), Mesa asahi and honeykrisp |
| NVIDIA DGX Spark (GB10) | `gb10` kernel flavor with NVIDIA open modules for arm64 |
| virtio, QXL, Bochs, VMware, Hyper-V | in-tree DRM drivers with Mesa virgl or llvmpipe |

What was run on real or virtual hardware and what was only built is listed per entry in [HARDWARE.md](HARDWARE.md). Every kernel
flavor ships a matching headers package for DKMS.

## Darling: macOS command-line binaries

`apt install kwick-darling` adds [Darling](https://github.com/darlinghq/darling), which runs macOS command-line programs on Linux.
It is optional, amd64 only, aimed at CLI tools (GUI support is limited), and does not run arm64 Mach-O binaries. Usage, limits and
what was verified: [DARLING.md](DARLING.md).
