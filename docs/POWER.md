# Battery and power management

KwickOS manages power on laptops with `kwick-power`, a small POSIX shell tool in the desktop package. On desktops, VMs and
headless installs (no system battery) the service starts, finds no battery, logs one line and exits, so nothing changes there.
The headless and server images do not ship any of this.

## What it does

| Area | Behavior |
|---|---|
| Power mode per source | power-profiles-daemon's mode is remembered separately for the power adapter and for battery and switched as you plug and unplug (both default to balanced). Changing the mode by hand anywhere (the Plasma battery applet, Quick Settings, `powerprofilesctl`, `kwick-power mode`) is remembered for the current source. |
| Low Power Mode | On battery at or below 20% (Settings: Never, 10, 20 or 30%) the mode drops to power-saver until the laptop is plugged in. power-profiles-daemon keeps its default `battery_aware` setting, so balanced on battery also uses the CPU's power-saving energy preference. |
| Charge limit | Off by default. When on, charging stops at 80% (85, 90 or 95% in Settings) through the battery's `charge_control_end_threshold`, with the start threshold 5% lower where the firmware has one. "Charge to Full" charges to 100% once and turns the limit back on when the adapter is unplugged. The limit is written again at every boot, since firmware forgets it. |
| Save power on battery | On battery: PCI runtime power management (`power/control` = `auto`) for devices whose drivers handle it well (GPU, Intel ME, PCIe ports, USB controllers and Thunderbolt are left alone), HD audio codec power saving, and disk writeback every 15 s instead of 5 s. Each change is undone on the adapter. Settings or `kwick-power set tuning off` turns it off. |
| Always on (desktop package) | NMI watchdog off (`/usr/lib/sysctl.d/60-kwick-power.conf`), NVMe APST exit latency capped at 15 ms instead of 100 ms so SSDs reach their low-power idle state without long wake stalls (`/usr/lib/udev/rules.d/60-kwick-power.rules`). |
| Battery history | The service records level, state and draw every 10 minutes in `/var/lib/kwick/power/history.tsv` (kept 11 days); `kwick-power history` merges it with UPower's `/var/lib/upower/history-charge-*.dat` and `history-rate-*.dat`. |
| Sleep drain | An elogind sleep hook (`/usr/lib/elogind/system-sleep/kwick-power`) notes the charge before and after each sleep; Settings shows the last sleep's duration and battery use per hour. |
| Suspend then hibernate | Used only when it can work: the kernel offers `disk` in `/sys/power/state`, the command line has `resume=` and disk swap (not zram) is at least the hibernation image size. Then Plasma's sleep on battery becomes suspend-then-hibernate (`SleepMode=3` for the Battery and LowBattery profiles in `/etc/xdg/powerdevilrc`) and elogind hibernates after 3 hours (`/etc/elogind/sleep.conf.d/10-kwick-power.conf`). `kwick-power hibernate` prints `ready`, `no-swap`, `no-resume` or `unsupported`. |
| Low and critical battery | Plasma's PowerDevil warns at 10% and sleeps (or hibernates where possible) at 5%; dim, screen-off and sleep timers keep Plasma's laptop defaults (battery: dim 2 min, screen off 5 min, sleep 10 min). On Hyprland and sway `kwick-power session` runs swayidle with battery timers (lock 4 min, screen off 5 min, sleep 15 min; on the adapter lock 10 min and screen off 15 min as before), warns at 10% and 5% and sleeps a minute after the 5% warning. UPower's own critical action at 2% stays as the last safety net. While Keep Awake is on (`kwick-awake`, Settings > Displays) the swayidle lock, screen-off and idle-sleep actions are skipped; see [DESKTOP.md](DESKTOP.md#keep-awake). |

## Menu bar and taskbar

* Cupertino layout on Plasma: `org.kwickos.battery` sits after the tray and shows "87%" and a battery glyph whose fill
  follows the charge, with a knocked-out bolt while charging, a plug when the adapter holds the charge (full or at the charge
  limit), a yellow fill in Low Power Mode and a red one at 10% or less on battery. Its menu shows the power source, time
  remaining or until full, "Charging On Hold" at the limit, a Low Power Mode switch and Battery Settings…. Without a battery
  it is hidden and takes no space; Plasma's own tray battery is not loaded in this layout.
* Redmond layout: the Quick Settings taskbar button shows the battery level and a charging bolt at the real level.
* Helsinki layout: Plasma's tray battery applet.
* Hyprland and sway: waybar's battery module (hidden without a battery). The Cupertino bar shows the percentage before the glyph;
  the Helsinki bar shows a plug on the adapter; clicking opens Settings > Battery.

## Settings > Battery

<img src="img/settings-battery.png" width="420" alt="Settings, Battery with the charge and usage charts">

Shown in the sidebar only when a battery exists (`kwick-settings battery` opens it). It has the current charge, time and
draw; Battery Level (15-minute bars over the last 24 hours, charging shaded) and Battery Used per Hour, or Battery Used per Day
over the last 10 days, with totals and the average draw; power mode on battery and on the adapter; automatic Low Power Mode;
Save power on battery; the charge limit; health (full against design capacity, cycle count, vendor, model, chemistry); the
last sleep; whether suspend-then-hibernate is active; and a shortcut to Plasma's Power Management timers.

## Command line

```
kwick-power                            status in words
kwick-power status --json              status for scripts, Settings and agents
kwick-power history --hours 24 --json  hourly buckets (used, charged, average W, level) and level points
kwick-power history --days 10 --json   daily buckets
kwick-power mode power-saver           power mode now, remembered for the current source
kwick-power set charge-limit on|off|once
kwick-power set charge-limit-end 80
kwick-power set profile-battery power-saver|balanced|performance
kwick-power set profile-ac power-saver|balanced|performance
kwick-power set low-power-at 0|5..50
kwick-power set tuning on|off
kwick-power hibernate
```

`set` writes `/etc/kwick/power.conf` and needs root: it re-runs itself through `sudo -n` or `pkexec`. The polkit rule
`/usr/share/polkit-1/rules.d/50-kwickos-power.rules` allows exactly these `set` commands without a password for members of
sudo or wheel in the active local session; anything else asks for an administrator.

The service is `kwick-power.service` (`kwick-power daemon`, enabled by `desktop-units`). It checks every minute and at once
when the kernel reports a power supply change (`/usr/lib/udev/rules.d/60-kwick-power.rules` runs `kwick-power kick`). Runtime
state is in `/run/kwick/power`, history and the charge-to-full flag in `/var/lib/kwick/power`.

Agents get the same controls as `power.battery_profile`, `power.ac_profile`, `power.low_power_at`, `power.charge_limit`,
`power.charge_limit_percent` and `power.battery_saving` (see [AGENTS.md](AGENTS.md)); without a battery they report that the
machine has none.

## From Omarchy

Taken from Omarchy's recent power work (basecamp/omarchy, November 2026) and adapted to kinit, elogind and Plasma:

* power mode remembered per power source and switched on plug and unplug (`omarchy-powerprofiles-set`), including manual
  changes;
* battery detection by type and scope, so wireless mice and keyboards (scope `Device`) and batteries not named `BAT*`
  (`CMB0`, `macsmc-battery`) are handled (`omarchy-battery-present`);
* the charge limit with a one-time charge to full that re-arms on unplug (`omarchy-battery-limit`);
* time remaining from the energy left over the live draw, time to full counted to the charge limit, health from full against
  design capacity, charge-based batteries converted with `voltage_min_design` (`omarchy-battery-status`);
* battery history in the power panel (#20881) as Settings > Battery's charts;
* sleep drain recorded across suspend (`omarchy-sleep-stats`);
* hibernation only when the kernel offers `disk` and swap outside zram is large enough (`omarchy-hibernation-available`);
* NMI watchdog off (#20392) and the NVMe APST 15 ms latency cap (#20730);
* the low-battery warning.

Left out, and why:

* Turning off power-profiles-daemon's `battery_aware` (#20384): Omarchy keeps balanced on battery snappy; KwickOS keeps the
  battery-saving energy preference for longer battery life, with Low Power Mode on top.
* Performance as the default mode on the adapter: KwickOS uses balanced on both for quieter fans; pick High Power
  in Settings to change it.
* USB autosuspend off for all devices and Wi-Fi power save forced off: these trade battery for latency on specific hardware.
  KwickOS keeps the kernel and NetworkManager defaults.
* Ignoring the lid on external power: Plasma already ignores the lid while an external monitor is connected, and sleeping
  on lid close on the adapter is the expected default.
* The Snapdragon utilisation-clamp floor, cpuidle TEO and per-model fixes (Zenbook, Surface, HP ZBook, Qualcomm hibernation):
  hardware-specific; KwickOS has no such models in its hardware list yet.
* Setting up a hibernation swapfile and `resume=` automatically: it needs boot loader and initramfs changes KwickOS does not
  make yet. Suspend-then-hibernate turns on by itself once a resume-capable swap exists.

TLP and powertop are not installed: TLP conflicts with power-profiles-daemon, and the powertop tunables that are safe in
general are the ones above.
