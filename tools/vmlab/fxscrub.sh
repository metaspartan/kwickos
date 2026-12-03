#!/bin/sh
run=$1
last=$2
rate=$3
settle=$4
user=$5
url=$6
i=0
while [ "$i" -le "$last" ]; do
  t=$(awk "BEGIN{printf \"%.5f\", $i / $rate}")
  cmd="kwriteconfig6 --file kwinrc --group Effect-kwick_cubeslide --key Scrub $t && qdbus6 org.kde.KWin /Effects org.kde.kwin.Effects.reconfigureEffect kwick_cubeslide"
  su "$user" -s /bin/sh -c "/tmp/fxu.sh $(printf %s "$cmd" | base64 -w0)"
  sleep "$settle"
  wget -q -O /dev/null "$url/fxsig/${run}_$i" 2>/dev/null
  n=0
  until wget -q -O /dev/null "$url/fxack/${run}_$i" 2>/dev/null; do
    n=$((n + 1))
    [ "$n" -gt 600 ] && exit 1
    sleep 0.1
  done
  i=$((i + 1))
done
wget -q -O /dev/null "$url/fxsig/${run}_done" 2>/dev/null
