#!/bin/bash
set -euo pipefail
export LC_ALL=C.UTF-8
DEST=${1:?destdir}
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/kwin-plugin.sh"
VER=${POLKIT_KDE_VERSION:-6.3.6}
SUM=${POLKIT_KDE_SHA256:-d48dcca9df143da737a970c53641a3542e2d26528c6410ebbbcfef87e49d2678}
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y --no-install-recommends ca-certificates curl xz-utils patch binutils $KWIN_PLUGIN_DEPS \
  libpolkit-qt6-1-dev libkf6dbusaddons-dev libkf6i18n-dev libkf6crash-dev gettext
S=$(mktemp -d)
curl -fsSL "https://download.kde.org/stable/plasma/$VER/polkit-kde-agent-1-$VER.tar.xz" -o "$S/src.tar.xz"
echo "$SUM  $S/src.tar.xz" | sha256sum -c - >/dev/null
mkdir "$S/src" && tar -xJf "$S/src.tar.xz" -C "$S/src" --strip-components=1
sed -i '/^ki18n_install(po)$/d' "$S/src/CMakeLists.txt"
patch -s -d "$S/src" -p1 <<'PATCH'
--- a/QuickAuthDialog.cpp
+++ b/QuickAuthDialog.cpp
@@ -15,9 +15,11 @@
 #include <KRuntimePlatform>
 #include <KUser>

+#include <QFile>
 #include <QQmlApplicationEngine>
 #include <QQmlContext>
 #include <QQuickWindow>
+#include <QStandardPaths>
 #include <QTimer>

 QuickAuthDialog::QuickAuthDialog(const QString &actionId,
@@ -44,6 +46,14 @@
         }
     }

+    QFile kwickLayout(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + QStringLiteral("/kwick/layout"));
+    if (kwickLayout.open(QIODevice::ReadOnly)) {
+        const QString layout = QString::fromUtf8(kwickLayout.readLine(16)).trimmed();
+        if (layout == QLatin1String("macos") || layout == QLatin1String("windows") || layout == QLatin1String("linux")) {
+            props.insert("kwickLayout", layout);
+        }
+    }
+
     engine->setInitialProperties(props);
     engine->rootContext()->setContextObject(new KLocalizedQmlContext(engine));

--- a/qml/QuickAuthDialog.qml
+++ b/qml/QuickAuthDialog.qml
@@ -37,6 +37,9 @@
     property string descriptionActionId
     property string descriptionVendorName
     property string descriptionVendorUrl
+    property string kwickLayout: "macos"
+    readonly property bool plainButtons: kwickLayout !== "linux"
+    readonly property bool cancelFirst: kwickLayout === "macos"

     signal accept()
     signal reject()
@@ -204,7 +207,7 @@
                     QQC2.Button {
                         id: details
                         text: i18n("Details")
-                        icon.name: "documentinfo"
+                        icon.name: root.plainButtons ? "" : "documentinfo"
                         checkable: true
                         checked: false
                     }
@@ -215,14 +218,22 @@

                     // TODO: I'm not using a DialogButtonBox right now since there is weird extra padding right on the component, is there a way to fix that?
                     QQC2.Button {
+                        visible: root.cancelFirst
+                        text: i18n("Cancel")
+                        onClicked: root.reject()
+                    }
+
+                    QQC2.Button {
                         text: i18n("OK")
-                        icon.name: "dialog-ok"
+                        icon.name: root.plainButtons ? "" : "dialog-ok"
+                        highlighted: root.cancelFirst
                         onClicked: root.accept()
                     }

                     QQC2.Button {
+                        visible: !root.cancelFirst
                         text: i18n("Cancel")
-                        icon.name: "dialog-cancel"
+                        icon.name: root.plainButtons ? "" : "dialog-cancel"
                         onClicked: root.reject()
                     }
                 }
PATCH
grep -q 'kwickLayout' "$S/src/QuickAuthDialog.cpp"
grep -q 'cancelFirst' "$S/src/qml/QuickAuthDialog.qml"
O=$(mktemp -d)
kwin_plugin_build "$S/src" "$O"
mkdir -p "$DEST/usr/lib/kwick" "$DEST/etc/xdg/kwick-kde/autostart"
install -m 0755 "$(find "$O/usr" -type f -name polkit-kde-authentication-agent-1 | head -1)" "$DEST/usr/lib/kwick/polkit-agent"
strip --strip-unneeded "$DEST/usr/lib/kwick/polkit-agent" 2>/dev/null || true
sed -e 's|^Exec=.*|Exec=/usr/lib/kwick/polkit-agent|' -e '/^TryExec=/d' "$(find "$O" -path '*/autostart/polkit-kde-authentication-agent-1.desktop' | head -1)" \
  > "$DEST/etc/xdg/kwick-kde/autostart/polkit-kde-authentication-agent-1.desktop"
grep -q '^Exec=/usr/lib/kwick/polkit-agent$' "$DEST/etc/xdg/kwick-kde/autostart/polkit-kde-authentication-agent-1.desktop"
rm -rf "$S" "$O"
kwin_plugin_copyright "$DEST" kwick-polkit-agent <<EOF
polkit-kde-agent-1 $VER (KDE PolicyKit authentication agent), built for KwickOS

Source: https://download.kde.org/stable/plasma/$VER/polkit-kde-agent-1-$VER.tar.xz
sha256: $SUM
KwickOS changes: only the buttons of the password dialog. In the Cupertino
layout Cancel comes before the default OK button; in the Cupertino and Redmond
layouts the buttons carry no icons. The layout is read from
~/.config/kwick/layout. Authentication is untouched: the PAM conversation
still runs in polkit-agent-helper-1 through PolkitQt6-1, and translations
come from Debian's polkit-kde-agent-1 package.

License: GPL-2.0-or-later. License texts are in /usr/share/common-licenses.
EOF
du -sh "$DEST/usr"
