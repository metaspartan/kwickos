#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
LIST=config/etc-managed
OUT=config/etc-history.md5
{
  while read -r f; do
    [ -n "$f" ] || continue
    for c in $(git log --format=%H -- "rootfs/$f"); do
      git show "$c:rootfs/$f" 2>/dev/null | tr -d '\r' | md5sum | awk -v f="/$f" '{print $1, f}'
    done
    tr -d '\r' < "rootfs/$f" | md5sum | awk -v f="/$f" '{print $1, f}'
  done < "$LIST"
} | grep -v '^d41d8cd98f00b204e9800998ecf8427e ' | sort -u -k2,2 -k1,1 > "$OUT"
echo "wrote $OUT ($(wc -l < "$OUT") hashes)"
