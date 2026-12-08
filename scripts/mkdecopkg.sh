#!/bin/bash
set -euo pipefail
DEST=${1:?destdir}
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/kwin-plugin.sh"
kwin_plugin_build "${DECO_SRC:-$HERE/../src/kwin-deco}" "$DEST"
kwin_plugin_copyright "$DEST" kwin-deco <<'EOF'
KwickOS native window decoration plugin (Cupertino & Redmond, KDecoration3)
Copyright (C) 2026 KwickOS
License: GPL-2.0-or-later
Source: src/kwin-deco in the KwickOS repository.
EOF
