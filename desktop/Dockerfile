ARG BASE=kwickos:dev

FROM debian:trixie AS kwinflip
COPY --from=kwinflipsrc . /flip/src/kwin-flip
COPY --from=kwickscripts mkflippkg.sh kwin-plugin.sh /flip/scripts/
RUN bash /flip/scripts/mkflippkg.sh /flip/out

FROM debian:trixie AS kwinglass
COPY --from=kwinglasssrc . /glass/src/kwin-liquidglass
COPY --from=kwickscripts mkglasspkg.sh kwin-plugin.sh /glass/scripts/
RUN bash /glass/scripts/mkglasspkg.sh /glass/out

FROM debian:trixie AS kwintablet
COPY --from=kwintabletsrc . /tablet/src/kwin-tablet
COPY --from=kwickscripts mktabletpkg.sh kwin-plugin.sh /tablet/scripts/
RUN bash /tablet/scripts/mktabletpkg.sh /tablet/out

FROM debian:trixie AS macstyle
COPY --from=macstylesrc . /style/src/kwick-macstyle
COPY --from=kwickscripts mkmacstylepkg.sh kwin-plugin.sh /style/scripts/
RUN bash /style/scripts/mkmacstylepkg.sh /style/out

FROM debian:trixie AS kwindeco
COPY --from=kwindecosrc . /deco/src/kwin-deco
COPY --from=kwickscripts mkdecopkg.sh kwin-plugin.sh /deco/scripts/
RUN bash /deco/scripts/mkdecopkg.sh /deco/out

FROM debian:trixie AS spotlight
COPY --from=spotlightsrc . /spot/src/kwick-spotlight
COPY --from=kwickscripts mkspotlightpkg.sh kwin-plugin.sh /spot/scripts/
RUN bash /spot/scripts/mkspotlightpkg.sh /spot/out

FROM debian:trixie AS settingsapp
COPY --from=settingssrc . /sapp/src/kwick-settings
COPY --from=kwickscripts mksettingspkg.sh kwin-plugin.sh /sapp/scripts/
RUN bash /sapp/scripts/mksettingspkg.sh /sapp/out

FROM debian:trixie AS native
COPY --from=nativesrc kwick-quicklook /native/src/kwick-quicklook
COPY --from=nativesrc kwick-capture /native/src/kwick-capture
COPY --from=nativesrc kwick-nearby /native/src/kwick-nearby
COPY --from=nativesrc kwick-photo /native/src/kwick-photo
COPY --from=kwickscripts mknativepkg.sh kwin-plugin.sh /native/scripts/
RUN bash /native/scripts/mknativepkg.sh /native/out

FROM debian:trixie AS osk
COPY --from=kwickscripts mkkeyboardpkg.sh kwin-plugin.sh /osk/scripts/
RUN bash /osk/scripts/mkkeyboardpkg.sh /osk/out

FROM debian:trixie AS polkit
COPY --from=kwickscripts mkpolkitpkg.sh kwin-plugin.sh /polkit/scripts/
RUN bash /polkit/scripts/mkpolkitpkg.sh /polkit/out

FROM debian:trixie AS livewalls
COPY --from=wallsrc . /walls/wallpapers
COPY --from=kwickscripts wallpaper-catalogue.py mkwallpapers.sh /walls/scripts/
RUN WALLPAPERS_SRC=/walls/wallpapers bash /walls/scripts/mkwallpapers.sh /walls/out

FROM scratch AS plugins
COPY --from=kwinflip /flip/out/ /kwin-flip/
COPY --from=kwinglass /glass/out/ /kwin-liquidglass/
COPY --from=kwintablet /tablet/out/ /kwin-tablet/
COPY --from=macstyle /style/out/ /kwin-macstyle/
COPY --from=kwindeco /deco/out/ /kwin-deco/
COPY --from=spotlight /spot/out/ /kwin-spotlight/
COPY --from=settingsapp /sapp/out/ /kwin-settings/
COPY --from=native /native/out/ /kwin-native/
COPY --from=osk /osk/out/ /kwin-keyboard/
COPY --from=polkit /polkit/out/ /kwin-polkit/

FROM ${BASE}
SHELL ["/bin/sh", "-c"]
ENV DEBIAN_FRONTEND=noninteractive

COPY packages.list packages.amd64.list packages.arm64.list packages.riscv64.list /tmp/
COPY --from=kwickscripts mkessentialspkg.sh /tmp/
RUN sed -i 's/^Components: main$/Components: main contrib non-free non-free-firmware/' /etc/apt/sources.list.d/debian.sources \
 && apt update \
 && PK="$(grep -hv '^#' /tmp/packages.list | tr '\n' ' ')"; PK="$PK $(grep -hv '^#' /tmp/packages.$(dpkg --print-architecture).list 2>/dev/null | tr '\n' ' ')" \
 && ESS="$(sed -n '/^ESS_DEPENDS=(/,/^)/p' /tmp/mkessentialspkg.sh | grep -v '[()]' | tr -s ' ' '\n' | grep -v '^kwick-' | grep . | tr '\n' ' ')" && [ -n "$ESS" ] \
 && printf '%s\n' '#!/bin/sh' '/bin/chmod "$@" 2>/dev/null && exit 0' 'case "$*" in *" /etc/hosts"|*" /etc/hostname"|*" /etc/resolv.conf") exit 0;; esac' 'exec /bin/chmod "$@"' > /usr/local/sbin/chmod && /bin/chmod 755 /usr/local/sbin/chmod \
 && apt install -y --no-lean $PK $ESS \
 && rm -f /usr/local/sbin/chmod \
 && apt clean && rm -rf /var/lib/apt/lists/* /tmp/packages*.list /tmp/mkessentialspkg.sh

COPY rootfs/ /
COPY gaming/rootfs/ /
COPY --from=kwinflip /flip/out/ /
COPY --from=kwinglass /glass/out/ /
COPY --from=kwintablet /tablet/out/ /
COPY --from=macstyle /style/out/ /
COPY --from=kwindeco /deco/out/ /
COPY --from=spotlight /spot/out/ /
COPY --from=settingsapp /sapp/out/ /
COPY --from=native /native/out/ /
COPY --from=osk /osk/out/ /
COPY --from=polkit /polkit/out/ /
COPY --from=livewalls /walls/out/ /
COPY --from=rustout . /
RUN sed -i 's/^# *en_US.UTF-8 UTF-8/en_US.UTF-8 UTF-8/' /etc/locale.gen && grep -q '^en_US.UTF-8 UTF-8' /etc/locale.gen || echo 'en_US.UTF-8 UTF-8' >> /etc/locale.gen; locale-gen && update-locale LANG=en_US.UTF-8
RUN chmod 755 /usr/lib/kwick/fetch-fonts /usr/lib/kwick/fetch-effects && /usr/lib/kwick/fetch-fonts / all && fc-cache -f && /usr/lib/kwick/fetch-effects / all && glib-compile-schemas /usr/share/glib-2.0/schemas && update-mime-database /usr/share/mime
RUN set -e; \
    find /usr/lib/kwick /usr/bin/kwick-* /usr/local/bin/systemsettings /usr/bin/steam /usr/bin/steamos-* /usr/bin/jupiter-biosupdate /etc/skel/.local/share/nautilus/scripts /usr/lib/elogind/system-sleep -type f -exec chmod 755 {} +; \
    /usr/lib/kwick/desktop-units enable; \
    kwick-shell --default zsh; \
    adduser --disabled-password --gecos "KwickOS Live" --shell /bin/zsh kwick 2>/dev/null || adduser -D -g "KwickOS Live" -s /bin/zsh kwick; \
    for g in sudo video render audio input netdev bluetooth plugdev users; do grep -q "^$g:" /etc/group && adduser kwick $g >/dev/null 2>&1 || true; done; \
    passwd -d kwick >/dev/null 2>&1 || true; \
    mkdir -p /var/lib/AccountsService/icons /var/lib/AccountsService/users; cp /usr/share/kwick/faces/kwickos.png /var/lib/AccountsService/icons/kwick; chmod 644 /var/lib/AccountsService/icons/kwick; printf '[User]\nIcon=/var/lib/AccountsService/icons/kwick\nSystemAccount=false\n' > /var/lib/AccountsService/users/kwick; chmod 600 /var/lib/AccountsService/users/kwick; \
    echo 'kwick ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/kwick-live; chmod 440 /etc/sudoers.d/kwick-live; \
    printf '[Autologin]\nUser=kwick\nSession=plasma\nRelogin=false\n' > /etc/sddm.conf.d/20-autologin.conf; \
    rm -f /etc/kinit/autologin; \
    mkdir -p /etc/xdg; printf '[Daemon]\nAutolock=false\nLockOnResume=false\n' > /etc/xdg/kscreenlockerrc; \
    install -m 644 /usr/share/kwick/kwalletrc /etc/xdg/kwalletrc; \
    printf 'auto lo\niface lo inet loopback\n\nsource-directory /etc/network/interfaces.d\n' > /etc/network/interfaces; \
    for p in AC Battery LowBattery; do printf '[%s][SuspendAndShutdown]\nAutoSuspendAction=0\n\n[%s][Display]\nDimDisplayWhenIdle=false\nTurnOffDisplayWhenIdle=false\n\n' "$p" "$p"; done > /etc/xdg/powerdevilrc; \
    echo "KwickOS Desktop $(cat /etc/kwick-release | cut -d' ' -f2)" > /etc/kwick-edition; \
    flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo || true; \
    ls -l /usr/libexec/elogind /usr/lib/systemd/systemd-udevd /usr/bin/startplasma-wayland

RUN rm -rf /usr/share/doc /usr/share/man /usr/share/info /usr/share/help /usr/share/lintian \
 && find /usr/share/locale -mindepth 1 -maxdepth 1 ! -name 'en*' ! -name 'locale.alias' -exec rm -rf {} + \
 && rm -rf /var/cache/apt /var/lib/apt/lists/*

RUN rm -f /usr/lib/*/qt6/plugins/discover/packagekit-backend.so /usr/lib/*/qt6/plugins/discover/kns-backend.so

RUN (for t in KwickOS KwickOS-Fluent KwickOS-Linux hicolor; do gtk-update-icon-cache -f -t /usr/share/icons/$t || true; done) \
 && for l in macos windows linux; do [ -e /usr/share/plasma/look-and-feel/org.kwickos.$l/contents/systemdialog ] || cp -r /usr/share/plasma/look-and-feel/org.kde.breeze.desktop/contents/systemdialog /usr/share/plasma/look-and-feel/org.kwickos.$l/contents/; done \
 && rm -rf /usr/share/plasma/look-and-feel/org.kde.breeze.desktop /usr/share/plasma/look-and-feel/org.kde.breezedark.desktop /usr/share/plasma/look-and-feel/org.kde.breezetwilight.desktop /usr/share/plasma/look-and-feel/org.debian.desktop \
 && for l in macos windows linux; do cp /usr/share/kwick/plasma/$l.js /usr/share/plasma/look-and-feel/org.kwickos.$l/contents/layouts/org.kde.plasma.desktop-layout.js; done \
 && sh /usr/lib/kwick/plasma-overlay && cmp -s /usr/share/kwick/overlay/plasma/shells/org.kde.plasma.desktop/contents/osd/Osd.qml /usr/local/share/plasma/shells/org.kde.plasma.desktop/contents/osd/Osd.qml && test -f /usr/local/share/plasma/plasmoids/org.kde.kscreen/contents/ui/main.qml \
 && T=/usr/share/kwick/tiling K=/etc/skel/.config \
 && mkdir -p $K/hypr $K/sway \
 && cp $T/common/hyprland.conf $K/hypr/hyprland.conf && cp $T/macos/hyprland.conf $K/hypr/kwick-layout.conf \
 && : > $K/hypr/kwick-effects.conf && : > $K/hypr/kwick-bars.conf && : > $K/hypr/kwick-touch.conf && : > $K/hypr/kwick-a11y.conf && : > $K/sway/kwick-a11y.conf \
 && cp $T/common/sway.conf $K/sway/config && sed 's/@UI@/Inter/g' $T/macos/sway.conf > $K/sway/kwick-layout.conf \
 && touch -r /usr /etc/.updated /var/.updated \
 && su -s /bin/sh kwick -c 'cd && XDG_CURRENT_DESKTOP=KDE dbus-run-session /usr/lib/kwick/session-init kde' \
 && test -e /home/kwick/.config/kwick/kde.applied

