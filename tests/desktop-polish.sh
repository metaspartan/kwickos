#!/bin/sh
SRC=${SRC:-$(cd "$(dirname "$0")/.." && pwd)}
R=$SRC/desktop/rootfs
fail=0
ok() { printf 'ok    %s\n' "$1"; }
bad() { printf 'FAIL  %s\n' "$1"; fail=1; }
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT

OV=/usr/share/kwick/overlay/plasma
S=$T/root/usr/share/plasma/shells/org.kde.plasma.desktop
K=$T/root/usr/share/plasma/plasmoids/org.kde.kscreen
mkdir -p "$S/contents/osd" "$S/contents/views" "$S/contents/configuration" "$K/contents/ui" "$T/root/usr/share/kwick"
echo '{}' > "$S/metadata.json"; echo '{}' > "$K/metadata.json"
: > "$S/contents/osd/Osd.qml"; : > "$S/contents/osd/OsdItem.qml"; : > "$S/contents/views/Desktop.qml"
: > "$K/contents/ui/main.qml"; : > "$K/contents/ui/ScreenLayoutSelection.qml"
cp -R "$R/usr/share/kwick/overlay" "$T/root/usr/share/kwick/"
sh "$R/usr/lib/kwick/plasma-overlay" "$T/root"
O=$T/root/usr/local/share/plasma/shells/org.kde.plasma.desktop
KO=$T/root/usr/local/share/plasma/plasmoids/org.kde.kscreen
cmp -s "$O/contents/osd/Osd.qml" "$R$OV/shells/org.kde.plasma.desktop/contents/osd/Osd.qml" && [ -f "$O/contents/osd/MacOsdItem.qml" ] \
  && ok "the shell overlay puts the KwickOS OSD in place" || bad "overlay Osd.qml"
[ -f "$O/contents/osd/OsdItem.qml" ] && [ ! -L "$O/contents/osd/OsdItem.qml" ] && ok "the stock OsdItem.qml stays reachable for the Windows and Linux layouts" || bad "overlay OsdItem.qml"
[ -f "$O/contents/views/Desktop.qml" ] && [ -f "$O/metadata.json" ] && [ -z "$(find "$O" "$KO" -type l)" ] \
  && ok "the overlays are real files, which KPackage accepts for applets" || bad "overlay views/metadata or symlinks"
cmp -s "$KO/contents/ui/ScreenLayoutSelection.qml" "$R$OV/plasmoids/org.kde.kscreen/contents/ui/ScreenLayoutSelection.qml" && [ -f "$KO/contents/ui/main.qml" ] \
  && ok "the display applet overlay replaces only ScreenLayoutSelection.qml" || bad "kscreen overlay"
echo changed > "$K/contents/ui/main.qml"
sh "$R/usr/lib/kwick/plasma-overlay" "$T/root"
[ "$(ls "$O/.." | wc -l)" = 1 ] && [ "$(ls "$KO/.." | wc -l)" = 1 ] && [ "$(cat "$KO/contents/ui/main.qml")" = changed ] \
  && ok "rerunning the overlay picks up Plasma updates and leaves one package each" || bad "overlay rerun: $(ls "$O/.." "$KO/..")"
grep -q '^printf .interest-noawait %s' "$SRC/scripts/mkdesktoppkg.sh" && grep -q '"\$1" = triggered' "$SRC/scripts/mkdesktoppkg.sh" \
  && ok "Plasma package updates re-run the overlay through a dpkg trigger" || bad "overlay trigger"
rm -rf "$S"
sh "$R/usr/lib/kwick/plasma-overlay" "$T/root"
[ ! -e "$O" ] && [ -d "$KO" ] && ok "without Plasma's shell package its overlay removes itself" || bad "overlay left behind without a stock shell"

SL=$R$OV/plasmoids/org.kde.kscreen/contents/ui/ScreenLayoutSelection.qml
grep -q 'model: root.multipleOutputs ? root.screenLayouts : \[\]' "$SL" && ! grep -q 'enabled: false' "$SL" \
  && ok "the display applet never disables its layout buttons off screen, so their shadow animators can't tick forever" || bad "kscreen ScreenLayoutSelection"

OQ=$R$OV/shells/org.kde.plasma.desktop/contents/osd/Osd.qml
for p in timeout osdValue osdMaxValue osdAdditionalText icon showingProgress; do
  grep -q "property [a-z]* $p\b" "$OQ" || bad "Osd.qml lacks the property plasmashell sets: $p"
done
grep -q 'PlasmaCore.Dialog.OnScreenDisplay$' "$OQ" && ok "Osd.qml keeps the properties and window type plasmashell expects" || bad "Osd.qml window type"

L=$R/usr/bin/kwick-layout
body() { awk -v f="$1() {" 'index($0, f) == 1 { on = 1; print; if ($0 ~ /\}$/ && $0 !~ /\{$/) exit; next } on { print } on && /^\}$/ { exit }' "$L"; }
{
  printf '%s\n' 'gtk4css() { sed "s/^windowcontrols\([ :.,{]\)/windowcontrols.$(gtkside "$1")\1/" "$GD/$1/gtk-4.0.css"; }'
  body gtkside; body gtk4controls; body gtk4nocontrols; body gtk4gnome
} > "$T/g.sh"
for want in macos windows linux; do
  GD=$R/usr/share/kwick/gtk want=$want sh -c ". '$T/g.sh'; gtk4gnome" > "$T/$want.css"
done
grep -q '^windowcontrols.start button.close' "$T/linux.css" && grep -q '^windowcontrols.end > image.icon ~ button.close' "$T/linux.css" && grep -q '^windowcontrols.end button.minimize image' "$T/linux.css" \
  && ok "GNOME gtk.css carries all three button styles, so a live layout switch restyles open GTK 4 windows" || bad "GNOME gtk.css for linux misses a style"
grep -q '^windowcontrols.end button.close,$' "$T/windows.css" && bad "Windows caption buttons must only apply behind the icon marker" || ok "Windows caption buttons apply only to windows that carry the Windows layout marker"
grep -q 'windowcontrols.end > button:only-child.close' "$T/windows.css" && ! grep -q 'only-child' "$T/linux.css" && ok "dialogs keep Windows close buttons in the Windows layout only" || bad "dialog close button rule"
grep -q '^windowcontrols > image.icon {' "$T/macos.css" && ok "the layout marker icon is invisible" || bad "marker icon is not hidden"
[ "$(grep -c '^windowcontrols' "$T/macos.css")" -gt 0 ] && ! grep -q '^windowcontrols {' "$T/macos.css" && ok "no unscoped windowcontrols rules leak across sides" || bad "unscoped windowcontrols rule"
grep -q "button-layout ':icon,minimize,maximize,close'" "$R/usr/share/kwick/gnome/windows.settings" && ok "the GNOME Windows layout sets the marker" || bad "windows.settings button-layout"

M=$R/usr/share/kwick/plasma/macos.js
grep -q 'top.addWidget("org.kde.plasma.notifications")' "$M" && grep -q 'var outOfTray = \["org.kde.plasma.notifications"\]' "$M" \
  && ok "macOS layout: the bell is its own menu bar item, so it opens on its own page" || bad "macos.js notifications placement"
grep -q 'standalone && historyModel.count === 0' "$R/usr/local/share/plasma/plasmoids/org.kde.plasma.notifications/contents/ui/main.qml" \
  && ok "the standalone bell hides while there is nothing to show" || bad "notifications standalone status"

grep -A1 '^\[Module-donationmessage\]' "$R/etc/xdg/kded5rc" | grep -q 'autoload=false' && ok "kded skips the donation nag and other unused modules" || bad "kded6rc"

P=$SRC/scripts/mkpolkitpkg.sh
grep -q '^SUM=.*[0-9a-f]\{64\}}$' "$P" && grep -q 'Exec=/usr/lib/kwick/polkit-agent' "$P" && grep -q 'kwin_plugin polkit mkpolkitpkg.sh' "$SRC/scripts/mkdesktoppkg.sh" \
  && ok "the polkit dialog build is pinned and wired into the desktop package" || bad "polkit build wiring"
grep -q 'password\|qDebug' "$P" && sed -n '/^patch /,/^PATCH$/p' "$P" | grep '^+' | grep -qi 'password\|qDebug\|qWarning' && bad "the polkit patch must not touch passwords or add logging" || ok "the polkit patch changes only button order and icons"
exit $fail
