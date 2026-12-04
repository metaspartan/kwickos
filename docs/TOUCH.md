# Touch, tablet and pen

KwickOS works on touchscreens, 2-in-1s and tablets in all three sessions. An on-screen keyboard slides up when you tap a text
field, touchpad and touchscreen gestures follow the active layout, tablet mode switches itself on when the keyboard goes away,
and Settings has a **Touch & Tablet** page. Light and dark both work: the keyboard and the page follow the system palette.

## What you get per session

| | KDE Plasma (default) | GNOME | Hyprland |
| --- | --- | --- | --- |
| On-screen keyboard | `plasma-keyboard`, appears when a text field is focused by touch or pen, hides while a hardware keyboard is used | GNOME Shell's keyboard (built in) | `wvkbd`, toggled with the keyboard button in the bar |
| Login screen and lock screen | the same keyboard; tap the password field or the Virtual Keyboard button | GDM's keyboard | n/a |
| Installer | the same keyboard (the installer runs in the live Plasma session) | n/a | n/a |
| Tablet mode | KWin `TabletMode` = auto, on or off | automatic | n/a |
| Rotation | KWin auto-rotation through `iio-sensor-proxy` (in tablet mode), lock in Settings | GNOME auto-rotation, lock in Settings | `kwick-touch` follows the accelerometer, lock in Settings |
| Gestures | per layout, below | GNOME's own | workspace swipe, 3 fingers (4 in the Redmond layout), touchscreen edge swipe |

## On-screen keyboard

Debian 13 does not package `plasma-keyboard` (it ships with Plasma 6.6, Debian 13 has 6.3), and `maliit-keyboard` in Debian 13 is
a Qt 5 build that drags in Qt 5, `fonts-noto` and the Chinese input engines (about 105 MB for the keyboard alone). KwickOS therefore
builds `plasma-keyboard` 6.6.0 itself: `scripts/mkkeyboardpkg.sh` downloads the KDE release tarball, checks its sha256, lowers the
minimum Qt and Frameworks versions to Debian 13's (6.8 and 6.13, nothing else needed changing), drops the KCM and translations, and
restyles the keys, and makes every key commit at once (no word prediction, so search and filter fields update while you type). It is built like the KWin plugins: as its own stage in `desktop/Dockerfile` and through `kwin_plugin keyboard` in
`scripts/mkdesktoppkg.sh`. Installed size is 1.6 MB; Qt Virtual Keyboard itself was already on the desktop image.

The look is the iPad keyboard: letter keys in a lighter tone, the shift, delete, return and mode keys a step darker, 7 px gaps,
rounded keys with a one-pixel shadow and the system font. In dark mode the panel is `#232325` with
`#5d5d61` letter keys; in light mode it is `#d1d3d9` with white letter keys. The palette switches on the brightness of the current
Plasma color scheme. The shift, caps lock, delete, return, hide and globe glyphs are drawn by the build script
(`/usr/share/plasma/keyboard/icons`) and tinted with the key text color, so they do not depend on the icon theme.

KWin starts the keyboard from `/etc/xdg/kwinrc` (`[Wayland] InputMethod`, `VirtualKeyboardEnabled`), which also covers SDDM's
KWin; `/etc/sddm.conf.d/10-kwickos.conf` passes `--inputmethod plasma-keyboard` to the greeter's KWin and empties SDDM's
`InputMethod` so the greeter talks Wayland text-input instead of loading Qt's in-process keyboard. `QT_QPA_PLATFORMTHEME=kde` in the greeter environment makes the greeter and its keyboard read the system color scheme from `/etc/xdg/kdeglobals` (without it they fall back to light Breeze). KWin only shows it when the
text field was focused by touch or pen, so mouse and keyboard users never see it. Vibration and key clicks are off
(`/etc/xdg/plasmakeyboardrc`).

## Tablet mode

KDE: `kwick-touch tablet auto|on|off` writes `[Input] TabletMode` in `kwinrc` (the system default in `/etc/xdg/kwinrc` is `auto`).
Automatic follows the hardware tablet-mode switch of 2-in-1s and turns tablet mode off when a touchpad or keyboard is attached. In
tablet mode Plasma and Kirigami apps use larger controls and spacing and KWin rotates the screen.

## Tablet apps

In tablet mode (KDE Plasma) apps behave like on a tablet. It is one native KWin effect, `kwick_tablet` (source in `src/kwin-tablet`,
C++ with a QML scene, built like the other KWin plugins by `scripts/mktabletpkg.sh`), enabled by default and idle outside tablet
mode. It follows KWin's tablet mode, so Settings > Touch & Tablet > Tablet mode Automatic and On both work, and it switches live.

* **Home screen** (`kwick-touch homescreen on|off`, Settings > Home screen in tablet mode). In tablet mode non-top Plasma panels
  (the desktop dock or taskbar) are removed completely so apps use the full height of the screen and bottom-edge swipes never reveal
  an empty panel bar. The desktop itself becomes a persistent swipeable Home Screen of all installed apps (`kwick-apps-view` on
  `LayerBottom` directly over the wallpaper). Swipe left and right across arbitrarily many app pages, scrub along the sliding
  page-indicator pill to jump quickly through large app libraries, pull down anywhere to search, or launch pinned favorites from the
  home screen tray. Touch and hold an app icon to enter Edit Home Screen mode, where icons can be dragged to reorder across pages or
  dropped onto one another to organize into app folders. Leaving tablet mode (or turning Home screen off) cleanly restores the
  desktop dock or taskbar and returns Apps to its desktop overlay.
* **Full-screen apps** (`kwick-touch apps on|off`, Settings > Full-screen apps in tablet mode). Resizable normal windows are maximized
  to the work area and lose their title bar, even on narrow portrait phone screens. Fixed-size windows, dialogs, keep-above windows
  and picture-in-picture windows stay floating with their frame. A window that opens in tablet mode is held back until it has drawn
  at full size, so it does not jump. Native KwickOS apps (Settings, Software, Notes, Machine Monitor, Math, Search and utilities)
  adapt to phone and tablet widths with mobile navigation stacks, bottom tab bars, swipe-back gestures and home-bar clearance.
  The window corners stay rounded: before a full-screen app is drawn the effect copies the four small corner squares of what is
  behind it and draws them back through a rounded mask afterwards (4 blits of 16x16 pixels and one draw call per window, no
  offscreen window copy, so it costs the same with Efficient effects and works whether Round Corners or Clear Glass is on). The
  radius is the layout's window radius, 1.6 times larger in the Cupertino layout. Leaving tablet mode puts back each window's title
  bar, maximize state and size.
* **Home bar.** A slim bar sits at the bottom of the active full-screen app (above the dock when the dock is shown). It is white in
  dark mode and near-black in light mode, with a thin contrasting outline so it reads on any app.
* **Swipes** (`kwick-touch swipes on|off`, Settings > Tablet swipes, also off when edge swipes are off). Start on the home bar or at
  the bottom edge of the screen, or use multi-finger gestures anywhere on the touchscreen:
  * swipe up from the bottom edge: the app shrinks into a card that follows the finger; let go to go home (all apps on the desktop
    are minimized and Apps opens),
  * swipe up from the bottom edge and hold, or let go slowly half way up: the app switcher,
  * swipe left or right along the bottom edge, or swipe up and curve left or right from the bottom edge: the previous or next app
    slides in. Swipes in a row walk through the apps in order; the order settles 2.5 s after the last switch,
  * swipe up with four fingers anywhere: home or app switcher,
  * swipe left or right with four fingers anywhere: previous or next app,
  * pinch with four or five fingers anywhere: home,
  * swipe down from the top edge: notifications (the clock or notification center of the layout), from the right third: quick
    settings (the layout's quick settings panel or the system tray),
  * three fingers up on a touchpad: the same as a swipe up from the bottom.

  While tablet swipes are on and tablet mode is active `kwick-touch` takes the top and bottom edge away from Overview, Search and the
  launcher (the left edge keeps its action) and gives them back when tablet mode ends (`tabletd` watches the KWin signal).
* **App switcher.** The apps of the current desktop as cards, most recent first, each with a live window thumbnail, its icon and
  name. Swipe the row sideways, it keeps its momentum. Tap a card or swipe down on a card to return to that app, flick a card up to
  close the app (a normal close request, so apps can still ask to save), Close All closes every app and goes home, tap the empty area
  or swipe up from the bottom again to go home, Escape goes back to the app. A dialog that an app opens while it closes (unsaved
  changes) comes to the front.

Thumbnails are KWin's own window textures, nothing is copied per frame and there is no blur: the background is the wallpaper dimmed.
Card corners are a single mask pass, the card glow is dropped with Efficient effects. Tuning lives in `kwinrc` `[Effect-kwick_tablet]`:
`FullScreen`, `Gestures`, `HomeApps` (open Apps when going home, on), `Radius`, `Duration` (280 ms, scaled by the animation speed).
`qdbus6 org.kde.KWin /Effects org.kde.kwin.Effects.debug kwick_tablet x` prints the managed windows and the switcher order.

| | |
| --- | --- |
| ![Full-screen app with rounded corners and the home bar](img/tablet-apps.png) | ![App switcher](img/tablet-switcher.png) |
| ![Swiping up from the home bar](img/tablet-drag.png) | ![After tablet mode, title bars are back](img/tablet-desktop.png) |

## Larger touch targets

One setting decides whether KwickOS is sized for a finger or for a pointer: `targets` in `~/.config/kwick/touch`
(`kwick-touch targets auto|on|off`, Settings > Touch & Tablet > Larger touch targets). Automatic follows KWin's tablet mode, so a
2-in-1 grows when the keyboard folds away; Always suits touchscreen laptops and all-in-ones; Off keeps pointer sizes. `size` picks
44 px (Standard, the iPadOS minimum) or 52 px (Large). Everything reads the same file and KWin's `tabletModeChanged` signal and
switches live, without restarting apps. With touch targets off every surface stays pixel-identical to the pointer layout.

| Reader | How it follows the setting | What grows |
| --- | --- | --- |
| KwickOS QML apps and panels | the `Touch` singleton in `/usr/share/kwick/qml/touch` (`import "file:///usr/share/kwick/qml/touch"`): `Kirigami.Settings.tabletMode` for Automatic, the file through `QtCore.Settings` and a `FolderListModel` watch (no polling) | rows, buttons, fields, switches, sliders, segmented controls, sidebar items, menu rows and popups reach 44 px (52 px); small glyph buttons keep their look and get a 44 px tap area; anything that only appeared on hover is shown |
| Qt Widgets apps with the `KwickCupertino` and `KwickRedmond` styles (Cupertino and Redmond layouts) | `QFileSystemWatcher` on the file and the KWin D-Bus signal inside the style plugin | menu and context menu rows 44 px, push buttons, combo boxes, fields, spin boxes (wider steppers), check boxes, radio buttons, tabs, tool buttons and item view rows at least 44 px, switches 46x26, slider knobs 28 px (32 px), scroll bars 20 px (24 px) with a wider thumb and a 48 px minimum, wider splitter handles |
| Window title bars | `kwick-touch` (and a `dbus-monitor` watcher on touchscreen devices in Automatic) | the Cupertino traffic lights (`auroraerc` `ButtonSize`) and Breeze title bar buttons (`breezerc` `[Windeco] ButtonSize`) get larger |

`Touch` API for QML: `Touch.active`, `Touch.target` (0, 44 or 52), `Touch.hit(n)` (at least the target when active),
`Touch.pick(pointer, touch)`, `Touch.grow(n, extra)`, `Touch.gap`, `Touch.knob`, `Touch.hold`. `Hold { }` is a `TapHandler` for
touchscreens and pens only that fires after half a second; KwickOS components use it next to their right-click handler.
`KWICK_TOUCH=on|large|off` in the environment forces the Qt style for testing.

In touch mode lists in Qt Widgets apps (item views, scroll areas, text views) follow the finger with kinetic scrolling through
`QScroller`; item views switch to per-pixel scrolling while it is active. Apps that bring their own touch handling (Dolphin,
Okular, Konsole) keep it.

## Gestures

KWin already handles: 3- and 4-finger left/right on the touchpad (switch desktop), 4-finger up (Overview) and down (desktop grid),
and on the touchscreen 3-finger up/down and left/right. KwickOS adds the rest per layout:

| Layout | Touchpad (added by `kwick-touch`) | Touchscreen edge swipes (KWin `TouchEdges`) |
| --- | --- | --- |
| Cupertino | 3 fingers up: Overview; 3 down: App windows; 4-finger pinch: Search; 4-finger spread: show desktop | up from the bottom: Overview; down from the top: Search |
| Redmond | 3 fingers up: Overview; 3 down: show desktop | in from the left: Overview; up from the bottom: Start |
| Helsinki | KWin defaults only | down from the top: Overview; in from the left: launcher |

The extra touchpad gestures come from a small watcher, `kwick-touch gestured`: `libinput debug-events` filtered by `grep` and read by
one `awk`, started at login by `/etc/xdg/autostart/kwick-touch.desktop` when the layout needs it and `/dev/input` is readable (the
desktop user is in the `input` group). It keeps running so touchpads plugged in later work too, and exits when the compositor's
Wayland socket goes away. It fires the KWin shortcuts `Overview`, `ExposeClass` and `Show Desktop` through `kglobalaccel`, or
Search, 0.3 s after the gesture ends (KWin's own 3-finger release would otherwise close the Overview again). Unlike KWin's
4-finger gestures these do not follow the fingers.

GNOME keeps its own gestures (3 fingers up for Activities, left/right for workspaces, swipe up from the bottom edge of a
touchscreen). Hyprland gets `gestures:workspace_swipe_fingers` 3 (4 in the Redmond layout) and `workspace_swipe_touch` for edge
swipes in `~/.config/hypr/kwick-touch.conf`, sourced by the Hyprland config. The bar's keyboard button (shown when a
touchscreen is present or tablet mode is on) toggles `wvkbd`, which starts hidden with the same key colors as the Plasma keyboard
and picks light or dark from `org.gnome.desktop.interface color-scheme`.

Touch and hold opens context menus in Qt Quick, Kirigami and GTK apps; a pen's lower barrel button right-clicks. In Qt Widgets
apps with the `KwickCupertino` or `KwickRedmond` style (and in the KwickOS dock and app menu) a finger held for
half a second opens the context menu; the lift that follows does not click. Mouse presses are never affected. Turn it off with
`kwick-touch hold off` (Settings > Touch & Tablet > Touch and hold to right-click).

Edge swipes can be turned off (`kwick-touch edges off`): KWin's `TouchEdges` and the Overview border are cleared, Hyprland gets
`workspace_swipe_touch = false`. Tap to click (`kwick-touch tap on|off`, on by default) is applied to every touchpad KWin knows
through its `org.kde.KWin.InputDevice` D-Bus interface (KWin saves it per device), to GNOME's
`org.gnome.desktop.peripherals.touchpad tap-to-click`, to Hyprland through `kwick-touch.conf` and to sway through `swaymsg`.

## Rotation

`iio-sensor-proxy` (138 KB) provides the accelerometer. KwickOS runs without systemd, so the upstream udev rule that pulls in the
systemd unit does nothing. Instead kinit starts the daemon at boot (it exits at once when the machine has no sensor), and
`/usr/lib/udev/rules.d/90-kwick-sensor-proxy.rules` starts it through D-Bus activation
(`/usr/share/dbus-1/system-services/net.hadess.SensorProxy.service`) when a sensor appears later. `monitor-sensor` and KWin only
watch for the service, they do not start it.

* KDE: KWin rotates in tablet mode. KWin 6.3 has no command line for its per-output rotation policy, so the lock rewrites
  `autoRotation` in `~/.config/kwinoutputconfig.json` and applies from the next login.
* GNOME: `org.gnome.settings-daemon.peripherals.touchscreen orientation-lock`.
* Hyprland: `kwick-touch rotated` asks D-Bus for the sensor (which starts the daemon), follows `monitor-sensor` and turns the
  built-in panel, the touchscreen and the pen with `hyprctl`.

## `kwick-touch`

```
kwick-touch [status]                   current settings, devices and gestures (Settings reads this)
kwick-touch tablet auto|on|off
kwick-touch osk on|off
kwick-touch rotation auto|locked
kwick-touch targets auto|on|off        larger touch targets (auto follows tablet mode)
kwick-touch size standard|large        44 or 52 px
kwick-touch hold on|off                touch and hold to right-click in Qt apps and KwickOS
kwick-touch edges on|off               edge swipes
kwick-touch tap on|off                 tap the touchpad to click
kwick-touch apps on|off                full-screen apps without title bars in tablet mode
kwick-touch swipes on|off              tablet swipes: home, app switcher, switch apps, notifications and quick settings
kwick-touch homescreen on|off          swipeable app pages as the desktop and hide the dock in tablet mode
kwick-touch large                      prints yes when touch targets are in effect now
kwick-touch keyboard show|hide|toggle
kwick-touch apply                      apply to the running session
```

Settings live in `~/.config/kwick/touch`. `kwick-layout` calls `kwick-touch apply` on every layout switch, so gestures and edges
follow the layout. Devices are detected from udev's database (`ID_INPUT_TOUCHSCREEN`, `ID_INPUT_TOUCHPAD`, `ID_INPUT_TABLET`) and
`/sys/bus/iio`.

## Packages added

| Package | Installed size | Why |
| --- | --- | --- |
| `plasma-keyboard` 6.6.0 (built by KwickOS, inside `kwick-desktop`) | 1.6 MB | Plasma on-screen keyboard |
| `qt6-virtualkeyboard-plugin` | 35 KB | Qt input context plugin the keyboard needs; without it no key reaches the app (QML module and library were already installed) |
| `qml6-module-org-kde-layershell` | 55 KB | language popup of the keyboard (library was already installed) |
| `iio-sensor-proxy` | 138 KB | accelerometer for rotation |
| `wvkbd` | 801 KB | Hyprland on-screen keyboard |
| `libinput-tools` | 953 KB, plus `python3-libevdev` and `python3-pyudev` (about 0.4 MB) | `libinput debug-events` for the gesture watcher |

Total: about 4 MB installed.

## Testing in the VM lab

`tools/vmlab/qmp.py` gained `tap x y w h [hold]` and `swipe x0 y0 x1 y1 w h [fingers] [steps]`, which drive a QEMU
`virtio-multitouch-pci` device (start the VM with `EXTRA='-device virtio-multitouch-pci'`). `tools/vmlab/touchpad.py` runs inside
the guest and creates a uinput touchpad with `python3-libevdev` to play 3- and 4-finger swipes and pinches
(`python3 touchpad.py up 3`, `pinch 4`, `spread 4`).

Results are in [VERIFICATION.md](VERIFICATION.md#touch-and-tablet).

## Screenshots

| | |
| --- | --- |
| ![Keyboard, dark](img/touch-osk-dark.png) | ![Keyboard, light](img/touch-osk-light.png) |
| ![Login screen](img/touch-sddm.png) | ![Installer](img/touch-installer.png) |
| ![Settings](img/touch-settings.png) | ![Tablet mode](img/touch-tablet-mode.png) |
| ![3-finger swipe up](img/touch-gesture-overview.png) | ![Hyprland keyboard](img/touch-hyprland-osk.png) |
| ![Files with touch targets](img/touch-files.png) | ![Software with touch targets](img/touch-store.png) |
| ![Context menu with taller rows](img/touch-context-menu.png) | |
