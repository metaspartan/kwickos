#!/bin/bash
set -euo pipefail
export LC_ALL=C.UTF-8
DEST=${1:?destdir}
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/kwin-plugin.sh"
kwin_plugin_build "${TABLET_SRC:-$HERE/../src/kwin-tablet}" "$DEST"
kwin_plugin_copyright "$DEST" kwick-tablet <<'TXT'
kwick_tablet KWin effect plugin (Tablet Apps: full-screen apps with rounded
corners and a home bar in tablet mode, bottom-edge swipes for home, the app
switcher and switching apps)

Source: src/kwin-tablet in the KwickOS repository.
License of the source: MIT, Copyright (c) 2026 Carsen Klock.

The compiled plugin links against KWin, which is licensed GPL-2.0-or-later,
so the binary kwick_tablet.so is distributed under the terms of the
GPL-2.0-or-later. Its MIT source is GPL-compatible and is available in the
KwickOS repository. KWin's license text is in /usr/share/common-licenses/GPL-2.
TXT
find "$DEST/usr" -name 'kwick_tablet.so' | head
