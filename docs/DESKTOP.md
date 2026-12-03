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
BorderActivateClass` and `BorderActivateAll`), Desktop and Lock Screen (`[ElectricBorders]` `ShowDesktop`,
`LockScreen`), and Apps (Launchpad) and Search (the `kwick_hotcorners` KWin script, which toggles [Apps](#apps) over D-Bus or
`kwick-spotlight`; in the Windows layout Launchpad opens Start); a corner holds one action at a time. GNOME has only its top-left Activities corner (`enable-hot-corners`); sway and Hyprland have none, and the
button is hidden there. Window decorations (KwickGlass, KwickFluent), three color schemes, the Plasma panel themes (kwick-glass, kwick-fluent),
the Terminal profiles are generated by `desktop/gen-theme.py`, the wallpapers by `desktop/gen-wallpapers.py`. Live wallpapers drawn on the GPU,
and how to submit one, are in [wallpapers.md](wallpapers.md). The macOS layout uses Apple's dark-mode colours and
Terminal.app's Basic palette, the Windows layout uses the WinUI dark theme resources and Windows Terminal's Campbell palette; every
value and its source is in [PALETTE.md](PALETTE.md).

Other desktops install with `kwick-desktop install xfce|cinnamon|mate|lxqt` and are chosen with `kwick-desktop switch`.

Desktop shells (Plasma, GNOME Shell, Hyprland with Waybar, Sway, and Dux Shell or Noctalia on Hyprland) are switched under Settings,
Shells, or with `kwick-desktop shell NAME`; terminal shells and prompt presets with `kwick-shell`. See [SHELLS](SHELLS.md).

## Settings

Settings is the only settings app: KwickOS Settings and KDE's System Settings are one app called Settings, with one desktop
entry (`kwick-settings.desktop`) and one icon (a graphite and silver gear, `kwick-settings`; the Fluent and Linux icon themes
have their own versions and `preferences-system`, `systemsettings` and `org.kde.systemsettings` point at it too). KDE's
`systemsettings.desktop`, `kdesystemsettings.desktop` and the `kcm_*` entries are hidden from the launcher, Apps and Spotlight,
and `/usr/local/bin/systemsettings` sends every `systemsettings MODULE` call (Plasma's "Configure…" links, the systemsettings
runner, `plasma-open-settings`) to Settings on that page; `KWICK_REAL_SYSTEMSETTINGS=1 systemsettings` still starts KDE's app,
and `kcmshell6 MODULE` still opens a module in its own window. Settings runs once: starting it again (`kwick-settings sound`,
`kwick-settings kcm_mouse`) switches the open window to that page and brings it forward. Docks that pinned System Settings
switch to Settings at the next login.

Below the KwickOS pages a second group hosts KDE's settings modules inside the window: Network, Bluetooth, Notifications,
Wallpaper, Mouse, Trackpad, Keyboard Layouts, Printers, Users, Date & Time, Language & Region, Default Apps, Login Items and
Energy (on computers without a battery; laptops use Battery), each shown when the module is installed, and More KDE Settings,
which lists every other module by topic. QML modules load in the Settings window, only when you open them, with Defaults,
Reset and Apply at the bottom; the few that are still widget-based (Network, Date & Time and some window-management pages) open
in a `kcmshell6` window. Search in the sidebar also finds KDE modules by name and keyword.

`kwick-settings` is a QML app with pages for Appearance (layout and accent color), Dock, Effects, Fonts, Desktop Session, Displays
(Night Shift and Keep Awake), Focus, Accessibility, Shells,
Keyboard (every shortcut, recorded with a click; `kwick-settings keyboard`, see [KEYS](KEYS.md)), GPU,
Gaming, VPN, Storage and About (name, processor, graphics, memory, startup disk, display, kernel; `kwick-settings about`) and Updates (updates, automatic updates and kernels; `kwick-settings software-update`, see [UPDATES](UPDATES.md)). It runs in `/usr/lib/kwick/kwick-settings-app` (built from `src/kwick-settings`), which sets the Wayland app id to `kwick-settings`, so KWin (Alt+Tab, Overview, window icons), the dock and the taskbar match `kwick-settings.desktop`; without that binary it falls back to `qml6` with the app id `org.kwickos.settings.qml`, which `kwick-settings.desktop` names in `StartupWMClass`. It tells you when no GPU compositor is running and offers to install `kwick-gpu`. While the window
is in front it checks every 6 seconds whether anything it shows changed (one `stat` of the KwickOS, KWin and KDE config files)
and only then reads the full state again.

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

## Apps

<img src="img/apps-window.png" width="420" alt="Apps as a glass window"> <img src="img/apps-fullscreen.png" width="420" alt="Apps full screen">


Apps is the macOS layout's Launchpad, drawn like the Apps view of macOS 26: a grid of large icons with names, a search field at
the top and category chips under it (All, Creativity, Productivity, Utilities, Games,
Development, Internet, Education, System and Other, each shown only when it has apps; they come from the freedesktop
`Categories`, so Terminal and System Monitor land in Utilities as on a Mac). It opens from the Apps icon next to Files in the
dock, **F4**, the Launchpad hot corner or `kwick-apps`, and closes with Esc, a click or tap on empty space, or the same key again.
In the Linux layout the same grid is the dock's Show Apps button at the bottom of the left dock and **Meta+A**, as on Ubuntu; the
Windows layout keeps Start, and `kwick-apps` or the hot corner opens Start there.

Apps opens in one of two styles, chosen under Settings > Dock (Open Apps as), with `kwick-apps style window|fullscreen|default`
or the agents setting `apps.style`; the choice is `~/.config/kwick/apps-style` and applies the next time Apps opens, without
restarting anything. **Window** (the macOS default, like macOS 26 and 27) is a centered rounded glass panel about three quarters
of the screen (KWin blurs what is behind it), and the menu bar and dock stay visible and usable around it; clicking outside it,
or switching to another window, closes it. **Full screen** (the Linux default, like the classic Launchpad) covers the screen,
panels included, over the blurred wallpaper.

* Typing searches at once (no click needed): names first, then words inside names, generic names ("Web Browser"), keywords,
  desktop file ids ("dolphin" finds Files), categories and descriptions, then letters in order ("sysmon"), accents and case
  ignored. Enter opens the highlighted result, Esc clears the search and a second Esc closes.
* 7 x 5 icons per page on a typical screen (fewer columns and rows on small or portrait screens), sorted by name. Page dots at the
  bottom; swipe or drag sideways, scroll the wheel or touchpad, Ctrl+Left/Right or Page Up/Down to change pages. Arrow keys move
  the highlight across pages, Tab and Shift+Tab step through the categories, the Menu key opens the highlighted app's menu.
* Right-click or long-press an icon: Open, Keep in Dock (checked when the app is already in the dock or the Linux dock), Show in
  Files (the `.desktop` file, through `org.freedesktop.FileManager1`) and Uninstall…, which opens the app's page in Software
  (`kwick-store app flathub:ID` for Flatpaks, `apt:PACKAGE` for Debian packages found with `dpkg-query -S`) or Software's
  Installed list for Nix and other apps.
* Opening zooms the icons in from 108% while the blurred wallpaper fades in; closing and launching zoom out and fade (about 0.3 s).
  With Reduce motion (`kwick-a11y motion reduced`, or KDE's animation speed at instant) it only cross-fades and pages switch
  without sliding. Light and dark follow `kwick-layout appearance`; the highlight and menus use the accent colour.

`kwick-apps-view` (built from `src/kwick-spotlight/apps` next to Spotlight) is a small resident process started at login
(`/etc/xdg/autostart/kwick-apps.desktop`, also D-Bus activated through `org.kwickos.Apps.service`). A few seconds after login it
reads the app list and builds the grid on a hidden 1 px layer-shell surface, so opening only maps a surface that is already
rendered (the window style is a top-layer surface that keeps clear of the panels and takes the keyboard on demand, full screen an
overlay with exclusive keyboard); `KWICK_APPS_TRACE=1` prints the timings. The keyboard shortcut is registered by the process
itself (KGlobalAccel component `kwick-apps`, action `toggle`: F4 in the macOS layout, Meta+A in Linux, none in Windows, set again
on a layout switch unless you changed it in Settings > Keyboard or `kwick-keys`), so the key reaches the running grid without
starting a program, and the Dock icon calls `org.kwickos.Apps` over D-Bus directly; `kwick-apps.desktop` is the fallback. Apps come from KSycoca, which is what Plasma's menus, Kickoff and the dock use, so every
directory in `XDG_DATA_DIRS` counts (Flatpak exports, `~/.local/share/applications`, Nix profiles once the session has them); the
Nix and Flatpak export folders are also read directly when the session started without them. It reloads when KSycoca reports a
change and, each time it opens, asks KSycoca to check its folders (which rebuilds Plasma's cache too if an install or removal
was missed) and compares those export folders, so installed and removed apps show up without logging out. `NoDisplay`, `Hidden`
and `OnlyShowIn`/`NotShowIn` entries are left out. The view is `/usr/share/kwick/apps/Apps.qml`; the blurred backdrop is the
Plasma wallpaper scaled down and box-blurred off the main thread.

| Command | What it does |
|---|---|
| `kwick-apps` / `show` / `hide` | toggle, open or close Apps (`org.kwickos.Apps` `/Apps` `Toggle`, `Show`, `Hide`) |
| `kwick-apps pin ID` / `unpin ID` | keep a `.desktop` id in the dock or take it out, live (and in `dock.conf` in the macOS layout) |
| `kwick-apps uninstall PATH\|ID` | open the app's Software page to remove it |
| `kwick-apps style [window\|fullscreen\|default]` | print or set how Apps opens |

Existing macOS docks get the Apps icon once after Files (`appsPinned=1` in `~/.config/kwick/dock.conf` remembers it, so
unpinning it sticks); it appears the next time the layout is applied.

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

## Machine Monitor

**Machine Monitor** (`kwick-machine-monitor`, `/usr/share/kwick/machine-monitor/`) is the native Activity Monitor and Task Manager.
Search finds it as Machine Monitor, Task Manager or Activity Monitor, and **Ctrl+Shift+Esc** opens it in the Windows layout. It
follows the layout: in macOS it is Activity Monitor's window, a toolbar with CPU, Memory, Energy, Disk, Network and GPU tabs over a
sortable process table with the tab's columns (% CPU, CPU time, threads and PID; memory; energy impact and its average; bytes
written and read; % GPU and GPU memory) and a resizable summary panel at the bottom (System, User and Idle with the CPU load graph
and one small graph per core; memory pressure with app, wired and compressed memory; energy impact and battery; data read and
written with every volume's free space; packets and data in and out; each GPU's usage, memory, clock and temperature). In Windows
it is Task Manager: a rail with Processes (Apps, Background processes and System processes, each app grouped with its processes and
expandable, with CPU, Memory, Disk, GPU and Power usage columns shaded by load and totals in the headers), Performance (CPU, Memory,
each disk, each network adapter, each GPU and the battery with live thumbnails; the CPU page can show one graph per logical
processor) and Details. In Linux it is GNOME System Monitor's Processes, Resources (per-core CPU history, memory and swap,
network, disks and GPUs) and File Systems. Search matches the name, PID, user or command line. **End** (SIGTERM) and **Force End**
(SIGKILL) always ask first and warn before ending part of the desktop session; another user's or a system process is ended through
`pkexec kwick-machine-stats signal` (`org.kwickos.machinemonitor`). Processes are named by PID and start time, so a reused PID is
never hit.

The numbers come from one long-lived `kwick-machine-stats serve` process that reads `/proc` and `/sys` directly and speaks JSON lines
to the window (no `ps` or `top`); it samples every second by default (0.5, 1, 2 or 5 seconds from the toolbar menu, kept in
`~/.config/kwick/machine-monitor.conf`) and keeps 120 samples of history. Only what the visible tab needs is read: the process
table only while one is shown, per-process disk I/O on the Disk tab, and GPU clients (`/proc/PID/fdinfo` `drm-engine-*`, refreshed
every 5 seconds) on the GPU tab. GPUs: AMD reports `gpu_busy_percent`, VRAM and GTT, clock, temperature and power from sysfs; Intel
(i915 and xe) reports its clock from sysfs and its usage from the per-client engine counters; NVIDIA uses one `nvidia-smi -lms`
process while the GPU tab is open; other GPUs show "Not available". CPU temperature comes from hwmon (coretemp, k10temp, zenpower,
cpu_thermal) or a CPU thermal zone, memory pressure from `/proc/pressure/memory`, compressed memory from zram, the battery from
`/sys/class/power_supply` (with `kwick-power history` for the last 24 hours). `kwick-machine-stats snapshot [--json]` prints the
same numbers in a terminal.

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

<img src="img/checksums.png" width="420" alt="The Checksums window verifying an ISO against its .sha256 file">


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

<img src="img/whats-using.png" width="420" alt="What's Using This? listing the app that holds a folder">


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

## Night Shift

<img src="img/settings-displays.png" width="420" alt="Settings, Displays: Night Shift, Keep Awake and Arrangement">


Settings > Displays (`kwick-settings displays`) and `kwick-night` give every session the same Night Shift: **Off**, **Sunset to
Sunrise**, **Custom** hours (default 10:00 PM to 7:00 AM) or **Always On**, and a Less Warm / More Warm slider (0 to 100, 6000 K
to 2500 K, default 4250 K). Sunset and sunrise come from the coordinates of the system time zone in `zone1970.tab`/`zone.tab`
(tzdata), so no location service or network lookup is involved; the page shows today's times ("Turns on at sunset (4:20 PM) and
off at sunrise (6:59 AM)") and handles polar day and night. Where the time zone has no coordinates, sunset mode uses 7 PM to 7 AM.

| Session | Backend |
| --- | --- |
| Plasma | KWin Night Light: `[NightColor]` in `kwinrc` with `Mode=Location` and the time zone's `LatitudeFixed`/`LongitudeFixed`, `Timings` for custom hours, `Constant` for always; `NightTemperature` |
| GNOME | `org.gnome.settings-daemon.plugins.color`: `night-light-last-coordinates` with `night-light-schedule-automatic`, or `schedule-from`/`schedule-to` (always is from 0 to 0); `night-light-temperature` |
| Hyprland, sway | `wlsunset` (new in the package list, 45 KB, no new dependencies), started at login by `/usr/lib/kwick/session-settings` and restarted on every change |

```
kwick-night [status] [--json]
kwick-night schedule off|sunset|custom|always
kwick-night from HH:MM | to HH:MM | warmth 0-100
kwick-night on|off|toggle
kwick-night location                   coordinates of the time zone
```

Settings are in `~/.config/kwick/night`. Night Light in Quick Settings keeps working as before; Night Shift is also in the
Keyboard Shortcuts cheat sheet (unbound by default).

## Keep Awake

The **Keep Awake** row in Settings > Displays keeps the computer awake for 30 minutes, 1, 2 or 5 hours, or until turned off,
like Amphetamine or caffeinate on a Mac. **Keep the display on** (default) also stops the screen from dimming, turning off and
locking; turned off, only idle sleep is held off. Closing the lid and choosing Sleep still sleep.

```
kwick-awake [status] [--json]
kwick-awake on [30m|1h|2h30m|90|HH:MM] [--system]
kwick-awake off | toggle
kwick-awake [-d|-i] [-t SECONDS] [-w PID] [COMMAND ...]    caffeinate-style: while COMMAND runs or PID lives
```

`/usr/lib/kwick/awake-hold` (a small Rust program, `src/rust/awake-hold`) holds the inhibitors for as long as Keep Awake is on and
exits at the end time, when the watched process exits, or on `off`: `org.freedesktop.ScreenSaver.Inhibit` (with the display
kept on) and `org.freedesktop.PowerManagement.Inhibit` on Plasma, `org.gnome.SessionManager.Inhibit` (suspend, plus idle with
the display) on GNOME, and an `idle` logind inhibitor everywhere. On Hyprland and sway the swayidle actions that
`kwick-power session` sets up run as `kwick-awake held || …`, so locking, turning the screen off and idle sleep are skipped
while it is on, and swayidle is restarted when Keep Awake ends so the idle timers start over. State is in
`$XDG_RUNTIME_DIR/kwick/awake`, so it never survives a logout.

## Focus

<img src="img/settings-focus.png" width="420" alt="Settings, Focus: Do Not Disturb and the schedule">


Settings > Focus (`kwick-settings focus`) and `kwick-focus` add what Quick Settings' Focus switch lacked: **Do Not Disturb** for
1 hour, until this evening (7 PM) or until tomorrow (7 AM), and a **schedule** (from, to and days; default 10:00 PM to 7:00 AM
every day; an end earlier than the start means the next morning). The schedule turns Do Not Disturb on at the start and, if it
turned it on, off at the end; if Do Not Disturb was already on it is left alone. Turning it off by hand during the window keeps
it off until the next one.

| Session | Backend |
| --- | --- |
| Plasma | `plasmanotifyrc [DoNotDisturb] Until`, the same setting as Focus in Quick Settings and the notification center; the schedule sets it to the end of the window, so Plasma ends it on time by itself |
| GNOME | `org.gnome.desktop.notifications show-banners` |
| Hyprland, sway | mako's `do-not-disturb` mode (`[mode=do-not-disturb] invisible=1` in every layout's `mako.conf`); turned back on at login and after a layout switch restarts mako |

The schedule runs as `kwick-focus session`, a shell loop that sleeps until the next start or end (at most 5 minutes) and only
exists while a schedule or a timed Do Not Disturb is set. It is started at login by `/usr/lib/kwick/session-settings`
(`/etc/xdg/autostart/kwick-session-settings.desktop` on Plasma and GNOME, `exec-once`/`exec` on Hyprland and sway), which
reads the config files with shell builtins and starts nothing when none of these features is in use.

```
kwick-focus [status] [--json]
kwick-focus on [MINUTES|HH:MM|evening|tomorrow] | off | toggle
kwick-focus schedule on|off | from HH:MM | to HH:MM
kwick-focus days mon,tue,…|every-day|weekdays|weekends
```

## Accessibility

<img src="img/settings-accessibility.png" width="420" alt="Settings, Accessibility">


Settings > Accessibility (`kwick-settings accessibility`) and `kwick-a11y` bring the settings people look for first on a Mac,
an iPad or Windows into all four sessions. Each row is disabled, with a reason, where the session cannot do it.

| Setting | Plasma | GNOME | Hyprland | sway |
| --- | --- | --- | --- | --- |
| Zoom with keyboard shortcuts | KWin zoom effect (`zoomEnabled`), Meta+= / Meta+− / Meta+0 | the magnifier shortcuts Alt+Super+8, Alt+Super+= / − (cleared when off) | `cursor:zoom_factor` through Super+Alt+= / − / 8 | no |
| Color filter | Invert (KWin `invert`, toggled with its `Invert` shortcut, re-applied at login) and the protanopia, deuteranopia and tritanopia corrections (`colorblindnesscorrection`, `Mode` 0 to 2) | Grayscale and Invert through the magnifier at 1x (`color-saturation`, `invert-lightness`) | all five, as `decoration:screen_shader` from `/usr/share/kwick/a11y/*.frag` | no |
| Reduce motion | `AnimationDurationFactor=0`; the effects preset's speed is restored when it is turned off | `enable-animations false` | `animations { enabled = false }` | sway has no animations |
| Pointer size (24/28, 36, 48, 64 px) | `kcminputrc [Mouse] cursorSize` | `cursor-size` | `XCURSOR_SIZE`, `HYPRCURSOR_SIZE` and `hyprctl setcursor` | `seat * xcursor_theme` |
| Text size (100, 115, 130, 150%) | the `kdeglobals` UI fonts scaled from the layout's sizes | `text-scaling-factor` | both | both |
| Sticky keys | `kaccessrc [Keyboard] StickyKeys` | `stickykeys-enable` | no | no |

Plasma 6.3 has no grayscale filter, so the KDE list leaves it out. The color-blindness shaders for Hyprland use the usual
daltonize matrices (RGB to LMS, simulate the missing cone, shift the error into the visible channels); the tests check that the
matrices invert each other and leave greys unchanged. Hyprland and sway read `~/.config/hypr/kwick-a11y.conf` and
`~/.config/sway/kwick-a11y.conf`, which `kwick-a11y` writes (`kwick-layout` creates them empty). Text sizes are tracked against
the layout's own fonts, so switching layouts keeps the chosen size (`kwick-layout` runs `kwick-a11y apply` at the end), and
`kwick-effects` keeps animations off while Reduce motion is on. Settings are in `~/.config/kwick/a11y`.

```
kwick-a11y [status] [--json]
kwick-a11y zoom on|off|in|out|reset
kwick-a11y filter none|grayscale|invert|protanopia|deuteranopia|tritanopia
kwick-a11y motion full|reduced
kwick-a11y pointer default|large|larger|largest
kwick-a11y text default|large|larger|largest
kwick-a11y sticky on|off
```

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

## Sound

<img src="img/settings-sound.png" width="420" alt="Settings, Sound">


Settings > Sound is a native page on top of PipeWire, WirePlumber and pipewire-pulse (KDE's Audio module moved to More KDE
Settings and stays one click away under Advanced). It follows the layout: macOS gets Sound Effects first and an Output & Input
table with Name and Type columns, Output volume with Mute and Balance; Windows gets "Choose where to play sound" with device
glyphs and radio buttons, a numbered volume slider and Volume mixer; Linux gets the GNOME-style list with check marks. Dark,
light and the larger touch sizes work in all three.

| section | what it does |
|---|---|
| Output | speakers, headphones, headsets, HDMI/DisplayPort, Bluetooth, USB, network and virtual outputs with their type; pick the default, volume and mute, balance, and per device: rename, profile (analog, HDMI, surround, off; A2DP codec or headset mode on Bluetooth), connector (speakers, headphones, line out), format (rate, bits, channel layout, codec), a test that speaks from each speaker in turn, and hide |
| Input | microphones with volume, mute, a live input level meter, noise suppression, a five-second record-and-play-back test, profile, connector and format |
| Sound effects | alert sound (Boop, Chime, Click, Glass, Hum, Ping, Pop, Question, String, Swing, Tink, Warning, Classic Bell, Message or the theme's own) with preview, alert volume, sound at login, user interface sounds, feedback when the volume changes |
| Apps | every app playing sound with its icon, volume, mute and output (Default follows the default output); apps using the microphone with mute and input |
| Advanced | mono audio, volume above 100% (up to 150%), lower other sounds during calls, stereo over all speakers on surround outputs, sample rate (automatic or 44.1 to 192 kHz), hidden devices, restart sound |

`kwick-sound` does the work and is usable from a terminal: `kwick-sound status`, `devices`, `get KEY`, `set KEY VALUE`
(`output`, `input`, `volume`, `mute`, `balance`, `input-volume`, `alert`, `alert-volume`, `ui-sounds`, `feedback`, `startup`,
`boost`, `mono`, `noise`, `ducking`, `upmix`, `rate`), `volume`/`mute`/`balance`/`default`/`profile`/`port DEVICE ...`,
`app-volume`/`app-mute`/`app-move STREAM ...`, `rename`, `hide`/`unhide`, `test`, `record`/`playback` and `restart`. Devices
are named by id, PipeWire node name, the name shown in Settings, or a unique part of it.

How it is done:
* `kwick-sound` is a Rust program built from `src/rust/kwick-sound`. It still drives PipeWire through `pw-dump`, `wpctl`,
  `pw-cli`, `pw-metadata`, `pw-play` and `pw-record`, and a command starts in a few milliseconds.
* The input meter (`kwick-sound meter DEVICE`) reads 16 kHz mono samples from `pw-record`, writes the peak level to
  `$XDG_RUNTIME_DIR/kwick-sound-level` at most 15 times a second (only when it changes), and stops as soon as Settings goes away,
  `kwick-sound stop-meter` runs or another meter starts; `pw-record` is stopped with it.
* The page reads one JSON snapshot built from `pw-dump` and then waits in `kwick-sound wait HASH`, which follows `pw-dump
  --monitor` and only prints when the snapshot changes (debounced, no polling). Volume keys, the Plasma applet, Bluetooth
  devices coming and going and apps starting to play update the page live; the idle wait uses no measurable CPU.
* Volumes use the same cubic scale as `wpctl` and pavucontrol. Balance and volume changes on ALSA cards go to the card's active
  route (saved by WirePlumber), elsewhere to the node.
* Mono audio and noise suppression are WirePlumber smart filters in a separate `pipewire -c ~/.config/kwick/sound-filters.conf`
  process: a filter-chain mixer that plays left and right as one channel, and the WebRTC echo canceller in monitor mode with noise
  suppression. Both follow whatever device is the default, so choosing another output or microphone keeps them on.
* Lower other sounds during calls loads WirePlumber's role-based policy (`~/.config/wireplumber/wireplumber.conf.d/60-kwick-ducking.conf`):
  apps without a role go to a Multimedia loopback, calls (media role Communication or Phone) to a Communication loopback,
  and while a call plays the rest is ducked to 20%. Turning it on or off restarts WirePlumber once.
* Rename and hide write WirePlumber rules (`60-kwick-devices.conf`, `node.description` and `node.disabled`) so every app sees
  the new name; Settings shows the name right away.
* The alert sound is a small sound theme (`~/.local/share/sounds/kwick-alert`) that inherits the current one and replaces the
  bell sounds; Plasma (`kdeglobals [Sounds] Theme`) and GNOME (`theme-name`) both use it. Alert volume is PipeWire's notification
  stream volume (`route-settings` `restore.stream.Output/Audio.media.role:Notification`), the same one Plasma's and GNOME's
  "Notification sounds" sliders change. UI sounds, feedback and above-100% also set `kdeglobals`, `plasmaparc` and
  `org.gnome.desktop.sound`.
* `/usr/lib/kwick/pipewire-session` runs `kwick-sound session` at login: it applies the sample rate, starts the filters and plays
  the login sound once per login when turned on. Restart sound stops PipeWire, WirePlumber and pipewire-pulse and starts them
  again through the same script.
* Without PipeWire the page says so and offers Restart Sound; with no devices it shows empty states. WirePlumber's Dummy Output
  is not listed as a device.

For agents: `sound.output_device`, `sound.input_device`, `sound.input_volume`, `sound.balance`, `sound.alert_sound`,
`sound.alert_volume`, `sound.ui_sounds`, `sound.volume_feedback`, `sound.startup_sound`, `sound.mono`, `sound.noise_suppression`,
`sound.allow_above_100`, `sound.lower_during_calls` and `sound.sample_rate`, next to `sound.volume` and `sound.mute`.

## Network and Bluetooth settings

<img src="img/settings-network.png" width="420" alt="Settings, Network"> <img src="img/settings-bluetooth.png" width="420" alt="Settings, Bluetooth with no adapter">


Settings > Network and Settings > Bluetooth are native pages in place of KDE's Network and Bluetooth modules (both are still
under More KDE Settings). They use the app's own look in dark and light mode, take the labels of the layout (Low Data Mode,
Private Wi-Fi address and Internet Sharing on macOS; Metered connection, Random hardware addresses and Mobile hotspot on
Windows) and grow their rows, buttons and fields in touch mode.

Network:
* A header with the connection in use, whether it reaches the internet (NetworkManager's connectivity check) and the data sent
  and received since startup.
* Wi-Fi: on/off, the current network with signal, security, band and channel, the networks in range with lock icons and signal
  bars (one row per name, the strongest access point wins, hidden names are left out), and Other… for hidden networks. Joining
  asks for a password (WPA2/WPA3 Personal, WPA3, WEP) or, for WPA2/WPA3 Enterprise, the method (PEAP, TTLS, PWD), inner
  sign-in, user name, password, anonymous identity and an optional CA certificate. A wrong password leaves nothing behind.
* Known networks in priority order with arrows to reorder them. Details… on a network has tabs: Wi-Fi (IP address, router,
  DNS, access point, Auto-Join, Low Data Mode / metered, private address Off / Fixed / Rotating, show the password, Share… with
  a QR code phones can scan, Forget This Network…), TCP/IP (IPv4 by DHCP, manual or off, IPv6 automatic, manual, link-local
  or off, Renew DHCP Lease for wired), DNS (automatic or your own servers, with Cloudflare, Quad9, Google and Mullvad presets)
  and Hardware (interface, MAC, link speed, MTU, driver, data used). Changes apply with OK, in one step and one reconnect.
* Hotspot / Internet Sharing: share the connection over Wi-Fi with a name, password (generated the first time) and band
  (automatic, 2.4 or 5 GHz), with a QR code while it is on. With one Wi-Fi radio the page says Wi-Fi disconnects while sharing.
* Other connections: Ethernet (cable unplugged, address, link speed), USB Ethernet, iPhone and Android USB tethering,
  Thunderbolt Bridge, Bluetooth PAN and mobile broadband when present, each with the same Details…; a VPN row opens the VPN
  page. Wired links that NetworkManager does not manage still show their address.
* DNS servers in use, a system proxy (off, automatic/WPAD, setup script URL, or manual host:port with a bypass list, written to
  KDE's `kioslaverc` and GNOME's `org.gnome.system.proxy`) and the firewall: KwickOS installs none and opens no ports itself;
  when firewalld, UFW or OpenSnitch is installed the page shows whether it is on and opens its app.
* Encrypted DNS (DNS over TLS) needs systemd-resolved. KwickOS runs NetworkManager without it, so the DNS tab explains that
  lookups go to the listed servers unencrypted; on a system with systemd-resolved the tab offers System default, When
  available, Always and Off.

Bluetooth:
* On/off (with rfkill unblocking), Discoverable, and this computer's Bluetooth name.
* My Devices with type icons, connected state and battery level, Connect/Disconnect and Details… (rename, audio profile High
  Quality A2DP with its codec or Headset with microphone, Connect automatically, Send Files… for phones and computers, Forget
  This Device…).
* Nearby Devices, found while the page is open, with Connect. Pairing confirms a passkey on both screens, asks for a PIN or
  passkey, or shows the code to type on a keyboard; then the device is trusted and connected.
* A File Transfer row opens Send Nearby. Without an adapter or without the bluetooth service the page says so and updates by
  itself when one appears.

How it is done:
* `kwick-network` is the backend, a Rust program built from `src/rust/kwick-network`: it reads NetworkManager with `nmcli -t`
  (escaped fields, multi-value lines, several profiles in one call, the independent queries run in parallel) and writes with
  `nmcli connection modify` and `up`. New Wi-Fi profiles with a password are added over NetworkManager's D-Bus `AddConnection`
  (native D-Bus, falling back to `nmcli connection add` when the system bus is unreachable), so the password never appears on a
  command line; Settings hands it over in a file in
  `$XDG_RUNTIME_DIR` that `kwick-network` deletes when it reads it. NetworkManager's polkit rules let users in the active
  session (and the netdev group) do all of this without a password.
* `kwick-bluetooth` keeps its commands and hands the new ones (`state`, `watch`, `scan`, `pair`, `prompt`, `reply`, `cancel`,
  `remove`, `rename`, `name`, `discoverable`, `trust`, `profile`) to `/usr/lib/kwick/bluez`, which talks to BlueZ over D-Bus:
  `GetManagedObjects` for adapters, devices and batteries, a `KeyboardDisplay` pairing agent while pairing, and `pw-dump` /
  `pw-cli` for the Bluetooth audio profile. `kwick-bluetooth settings` now opens Settings > Bluetooth.
* Both pages update from events: `kwick-network watch` and `kwick-bluetooth watch` wait on NetworkManager's and BlueZ's D-Bus
  signals (falling back to `nmcli monitor`), ignore signal-strength and traffic counters, and return after a short debounce; the
  page then reloads once and waits again. Wi-Fi scans are requested every 30 s and Bluetooth discovery runs only while the page
  is open and the window active.
* `KWICK_NETWORK_FIXTURE` and `KWICK_BLUEZ_FIXTURE` point both backends at a JSON file instead of the system, for screenshots
  and tests.

For agents: `wifi.join` (join a saved or open network by name; reads the current one), `wifi.hotspot`, `bluetooth.connect`,
`bluetooth.disconnect` (paired devices by name or address; read the connected ones), `bluetooth.discoverable` and
`bluetooth.name`, next to `network.wifi` and `bluetooth.enabled`. Agents cannot type Wi-Fi passwords or pair new devices.
