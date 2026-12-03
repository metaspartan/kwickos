#!/bin/bash
set -euo pipefail

VMD=${VMD:-/vm/cg}
DISP=${DISP:-9}
W=${W:-1600}
H=${H:-900}
VUSER=${VUSER:-kwickos}
OUT=${OUT:-/lab/out}
TMP=${TMP:-/lab/fxtmp}
GIFW=${GIFW:-800}
GIFFPS=${GIFFPS:-40}
VIDFPS=${VIDFPS:-60}
GIFMB=${GIFMB:-5}
SLOW=${SLOW:-8}
RATE=${RATE:-120}
XFER=${XFER:-/lab/xfer}
ACCESS=${ACCESS:-/tmp/nginx.acc}
GUESTURL=${GUESTURL:-http://10.0.2.2:8080}
HERE=$(cd "$(dirname "$0")" && pwd)
QMP=$VMD/qmp.sock
SER=$VMD/ser.sock
LOG=$VMD/serial.log

usage() {
  cat <<EOF
usage: fx-capture.sh SCENE [NAME]
Runs inside the vmlab container next to a running KwickOS guest whose serial console has a root shell,
with "serve-repo $XFER 8080" running so the guest can signal each cube frame over HTTP.
Scenes: setup cube cube-reverse wobbly magiclamp flame inferno ember blue legacy dissolve flip door tilt glass all
Helpers: run CMD (as the desktop user), root CMD, shot NAME, swipe X0 X1 [Y FINGERS STEPS] (touchscreen, needs virtio-multitouch-pci)
Frames are written to $TMP/NAME, the GIF, MP4 and WebM to $OUT.
cube scenes step the effect's own spring simulation at RATE Hz through Scrub (deterministic frames);
window effects are recorded live with KWin's animation speed slowed SLOW times and played back at normal speed.
EOF
}

qmp() {
  { printf '{"execute":"qmp_capabilities"}\n'; printf '%s\n' "$@"; sleep 0.2; } | socat -t1 - "UNIX-CONNECT:$QMP" >/dev/null
}

key() {
  local ks="" k
  for k in "$@"; do ks="$ks${ks:+,}{\"type\":\"qcode\",\"data\":\"$k\"}"; done
  qmp "{\"execute\":\"send-key\",\"arguments\":{\"keys\":[$ks],\"hold-time\":60}}"
}

pointer() {
  local x=$(( $1 * 32767 / W )) y=$(( $2 * 32767 / H ))
  printf '{"execute":"input-send-event","arguments":{"events":[{"type":"abs","data":{"axis":"x","value":%d}},{"type":"abs","data":{"axis":"y","value":%d}}]}}' "$x" "$y"
}

button() {
  printf '{"execute":"input-send-event","arguments":{"events":[{"type":"btn","data":{"button":"left","down":%s}}]}}' "$1"
}

drag() {
  local x0=$1 y0=$2 x1=$3 y1=$4 n=${5:-60} i cmds
  cmds=("$(pointer "$x0" "$y0")" "$(button true)")
  for ((i = 1; i <= n; i++)); do cmds+=("$(pointer $((x0 + (x1 - x0) * i / n)) $((y0 + (y1 - y0) * i / n)))"); done
  { printf '{"execute":"qmp_capabilities"}\n'; for c in "${cmds[@]}"; do printf '%s\n' "$c"; sleep "${STEPDELAY:-0.033}"; done; printf '%s\n' "$(button false)"; sleep 0.2; } | socat -t1 - "UNIX-CONNECT:$QMP" >/dev/null
}

touches() {
  local phase=$1 x=$2 y=$3 n=$4 s ev="" tid
  for ((s = 0; s < n; s++)); do
    tid=$((s + 1))
    [ "$phase" = end ] && tid=-1
    ev="$ev${ev:+,}{\"type\":\"mtt\",\"data\":{\"type\":\"$phase\",\"slot\":$s,\"tracking-id\":$tid,\"axis\":\"x\",\"value\":0}}"
    if [ "$phase" != end ]; then
      ev="$ev,{\"type\":\"mtt\",\"data\":{\"type\":\"data\",\"slot\":$s,\"tracking-id\":$tid,\"axis\":\"x\",\"value\":$(( (x + 90 * s) * 32767 / W ))}}"
      ev="$ev,{\"type\":\"mtt\",\"data\":{\"type\":\"data\",\"slot\":$s,\"tracking-id\":$tid,\"axis\":\"y\",\"value\":$(( y * 32767 / H ))}}"
    fi
  done
  printf '{"execute":"input-send-event","arguments":{"events":[%s]}}' "$ev"
}

swipe() {
  local x0=$1 x1=$2 y=$3 n=${4:-3} steps=${5:-30} i
  {
    printf '{"execute":"qmp_capabilities"}\n'
    touches begin "$x0" "$y" "$n"; printf '\n'; sleep 0.03
    for ((i = 1; i <= steps; i++)); do
      touches update $((x0 + (x1 - x0) * i / steps)) "$y" "$n"; printf '\n'; sleep "${STEPDELAY:-0.016}"
    done
    touches end "$x1" "$y" "$n"; printf '\n'; sleep 0.2
  } | socat -t1 - "UNIX-CONNECT:$QMP" >/dev/null
}

park() {
  qmp "$(pointer $((W - 2)) $((H / 2)))"
}

guest() {
  local tag
  tag=F$RANDOM$RANDOM
  {
    printf '%s; echo __%s_$?__\n' "$1" "$tag"
    for ((i = 0; i < ${2:-600}; i++)); do
      grep -q "__${tag}_[0-9]" "$LOG" 2>/dev/null && break
      sleep 0.1
    done
  } | socat -u - "UNIX-CONNECT:$SER"
  grep -q "__${tag}_[0-9]" "$LOG" 2>/dev/null && return 0
  echo "guest command timed out: $1" >&2
  return 1
}

user() {
  local b chunk
  b=$(printf %s "$1" | base64 -w0)
  if [ ${#b} -le 160 ]; then
    guest "su $VUSER -s /bin/sh -c '/tmp/fxu.sh $b'" "${2:-600}"
    return
  fi
  guest ": > /tmp/fxc.b64"
  for chunk in $(printf %s "$b" | fold -w 160); do guest "printf %s $chunk >> /tmp/fxc.b64"; done
  guest "chmod 644 /tmp/fxc.b64; su $VUSER -s /bin/sh -c '/tmp/fxu.sh -f /tmp/fxc.b64'" "${2:-600}"
}

kcfg() {
  user "kwriteconfig6 --file kwinrc --group $1 --key $2 $3"
}

setup() {
  local chunk
  { printf '\003\nexport PS1="# " TERM=dumb\nstty -echo cols 4000\n'; sleep 2; } | socat -u - "UNIX-CONNECT:$SER"
  for f in fxu fxscrub; do
    guest ": > /tmp/$f.b64"
    for chunk in $(base64 -w 160 "$HERE/$f.sh"); do guest "printf %s $chunk >> /tmp/$f.b64"; done
    guest "base64 -d /tmp/$f.b64 > /tmp/$f.sh && chmod 755 /tmp/$f.sh"
  done
  for g in AC Battery LowBattery; do
    user "kwriteconfig6 --file powerdevilrc --group $g --group Display --key TurnOffDisplayWhenIdle false"
    user "kwriteconfig6 --file powerdevilrc --group $g --group Display --key DimDisplayWhenIdle false"
  done
  user "kwriteconfig6 --file kscreenlockerrc --group Daemon --key Autolock false"
  user "qdbus6 org.kde.KWin /KWin org.kde.KWin.currentDesktop"
}

reconfigure() {
  user "qdbus6 org.kde.KWin /Effects org.kde.kwin.Effects.reconfigureEffect $1"
}

speed() {
  user "kwriteconfig6 --notify --file kdeglobals --group KDE --key AnimationDurationFactor $1 && qdbus6 org.kde.KWin /KWin reconfigure"
  sleep 2
}

pin_window() {
  local w
  for w in $(DISPLAY=":$DISP" xdotool search --name QEMU 2>/dev/null); do DISPLAY=":$DISP" xdotool windowmove "$w" 0 0 2>/dev/null || true; done
}

shot() {
  pin_window
  ffmpeg -v error -y -f x11grab -draw_mouse 0 -video_size "${W}x${H}" -i ":$DISP" -frames:v 1 "$1"
}

record() {
  pin_window
  ffmpeg -v error -y -f x11grab -draw_mouse 0 -framerate "${CAPFPS:-60}" -video_size "${W}x${H}" -i ":$DISP" -t "$1" -c:v utvideo -pred left -threads 2 "$2" &
  REC=$!
}

trim() {
  ffmpeg -v error -y -i "$1" -vf "setpts=(PTS-STARTPTS)/$SLOW,fps=$RATE" -c:v libx264rgb -qp 0 -preset ultrafast "$2"
}

motion() {
  ffmpeg -v error -i "$1" -vf "scale=320:-1,format=gray,tblend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-" -f null - 2>/dev/null |
    awk -v t="${MOTION:-0.25}" '/^frame:/ { sub("frame:", "", $1); n = $1 + 1 } /YAVG=/ { split($0, a, "="); if (a[2] + 0 > t) { if (first == "") first = n; last = n } } END { if (first == "") { first = 0; last = 0 } print first, last }'
}

autotrim() {
  local first last lead=${3:-0.25} tail=${4:-0.3}
  read -r first last < <(motion "$1")
  ffmpeg -v error -y -i "$1" -vf "trim=start=$(awk "BEGIN{s = $first / $RATE - $lead; print (s < 0 ? 0 : s)}"):end=$(awk "BEGIN{print $last / $RATE + $tail}"),setpts=PTS-STARTPTS" -c:v libx264rgb -qp 0 -preset ultrafast "$2"
}

join() {
  local out=$1 list="$TMP/join.txt" f
  shift
  : > "$list"
  for f in "$@"; do printf "file '%s'\n" "$f" >> "$list"; done
  ffmpeg -v error -y -f concat -safe 0 -i "$list" -c:v libx264rgb -qp 0 -preset ultrafast "$out"
}

encode() {
  local src=$1 name=$2 pad=${3:-0.35} colors size
  mkdir -p "$OUT"
  local base="tpad=start_mode=clone:start_duration=$pad:stop_mode=clone:stop_duration=$pad"
  ffmpeg -v error -y -i "$src" -vf "$base,fps=$VIDFPS,scale=1280:-2:flags=lanczos,format=yuv420p" -c:v libx264 -preset slow -crf 18 -movflags +faststart -an "$OUT/$name.mp4"
  ffmpeg -v error -y -i "$src" -vf "$base,fps=$VIDFPS,scale=1280:-2:flags=lanczos,format=yuv420p" -c:v libvpx-vp9 -b:v 0 -crf 30 -row-mt 1 -an "$OUT/$name.webm"
  for colors in 256 192 128 96 64; do
    ffmpeg -v error -y -i "$src" -vf "$base,fps=$GIFFPS,scale=$GIFW:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=$colors:stats_mode=full[p];[b][p]paletteuse=dither=sierra2_4a:diff_mode=rectangle" "$OUT/$name.gif"
    gifsicle -O3 --batch "$OUT/$name.gif" 2>/dev/null || true
    size=$(stat -c %s "$OUT/$name.gif")
    [ "$size" -le $((GIFMB * 1024 * 1024)) ] && break
  done
  ffmpeg -v error -y -i "$src" -vf "select=not(mod(n\,$((RATE / 10)))),scale=320:-1,tile=6x3" -frames:v 1 "$OUT/$name-frames.png"
  ffmpeg -v error -y -i "$src" -vf "select=gte(n\,$(ffprobe -v error -count_frames -select_streams v -show_entries stream=nb_read_frames -of csv=p=0 "$src") * 2 / 5),scale=1280:-2:flags=lanczos" -frames:v 1 -q:v 3 "$OUT/$name-poster.jpg"
  ls -l "$OUT/$name".*
}

cube_scrub() {
  local name=$1 from=$2 to=$3 secs=${4:-1.3} dir="$TMP/$1" i n
  rm -rf "$dir"; mkdir -p "$dir"
  park
  kcfg Effect-kwick_cubeslide ScrubFrom "$from"
  kcfg Effect-kwick_cubeslide ScrubTo "$to"
  n=$(awk "BEGIN{print int($secs * $RATE + 0.5)}")
  local run=R$RANDOM$RANDOM j
  mkdir -p "$XFER/fxack"
  guest "(setsid sh /tmp/fxscrub.sh $run $n $RATE ${SETTLE:-0.3} $VUSER $GUESTURL >/dev/null 2>&1 &)"
  for ((i = 0; i <= n; i++)); do
    for ((j = 0; j < 1200; j++)); do
      grep -q "GET /fxsig/${run}_$i " "$ACCESS" && break
      sleep 0.05
    done
    shot "$(printf '%s/%05d.png' "$dir" "$i")"
    : > "$XFER/fxack/${run}_$i"
  done
  for ((j = 0; j < 200; j++)); do
    grep -q "GET /fxsig/${run}_done " "$ACCESS" && break
    sleep 0.05
  done
  rm -f "$XFER/fxack/${run}"_*
  kcfg Effect-kwick_cubeslide Scrub "-- -1"
  reconfigure kwick_cubeslide
  ffmpeg -v error -y -framerate "$RATE" -i "$dir/%05d.png" -c:v libx264rgb -qp 0 -preset ultrafast "$dir.mkv"
  encode "$dir.mkv" "$name"
}

live() {
  local name=$1 secs=$2 action=$3
  mkdir -p "$TMP"
  park
  speed "$SLOW"
  record "$secs" "$TMP/$name-raw.mkv"
  sleep 0.6
  "$action"
  wait "$REC" || true
  speed 1
  trim "$TMP/$name-raw.mkv" "$TMP/$name.mkv"
  encode "$TMP/$name.mkv" "$name"
}

click() {
  { printf '{"execute":"qmp_capabilities"}\n'; pointer "$1" "$2"; printf '\n'; sleep 0.05; button true; printf '\n'; sleep 0.08; button false; printf '\n'; sleep 0.2; } | socat -t1 - "UNIX-CONNECT:$QMP" >/dev/null
}

desktop() {
  user "qdbus6 org.kde.KWin /KWin org.kde.KWin.setCurrentDesktop $1"
  sleep "${DESKWAIT:-10}"
}

open_close() {
  user "kwick-effects open-close $1 >/dev/null 2>&1; true"
  sleep 1
}

live_oc() {
  local name=$1
  mkdir -p "$TMP"
  park
  speed "$SLOW"
  record $((10 + 2 * SLOW)) "$TMP/$name-open-raw.mkv"
  sleep 0.6
  user "(setsid ${APP:-dolphin} >/dev/null 2>&1 &)"
  wait "$REC" || true
  record $((2 + 2 * SLOW)) "$TMP/$name-close-raw.mkv"
  sleep 0.6
  key ctrl q
  wait "$REC" || true
  speed 1
  trim "$TMP/$name-open-raw.mkv" "$TMP/$name-open.mkv"
  trim "$TMP/$name-close-raw.mkv" "$TMP/$name-close.mkv"
  autotrim "$TMP/$name-open.mkv" "$TMP/$name-open-cut.mkv" 0.2 0.35
  autotrim "$TMP/$name-close.mkv" "$TMP/$name-close-cut.mkv" 0.05 0.3
  join "$TMP/$name.mkv" "$TMP/$name-open-cut.mkv" "$TMP/$name-close-cut.mkv"
  encode "$TMP/$name.mkv" "$name" 0.15
}

act_minimize() {
  user "qdbus6 org.kde.kglobalaccel /component/kwin org.kde.kglobalaccel.Component.invokeShortcut 'Window Minimize'"
  sleep $((2 * SLOW))
  click "${DOCKX:-616}" "${DOCKY:-856}"
}

act_wobble() {
  STEPDELAY=0.05 drag 760 130 1060 270 50
  sleep 0.4
  STEPDELAY=0.05 drag 1060 270 760 130 50
}

act_glass() {
  STEPDELAY=0.05 drag 900 130 900 520 70
  sleep 0.4
  STEPDELAY=0.05 drag 900 520 900 130 70
}

scene() {
  case $1 in
    setup) setup ;;
    run) user "$2" ;;
    root) guest "$2" ;;
    swipe) swipe "$2" "$3" "${4:-$((H / 2))}" "${5:-3}" "${6:-30}" ;;
    shot) shot "$OUT/$2.png" ;;
    cube) cube_scrub "${2:-effects-cube}" 0 90 1.0 ;;
    cube-reverse) cube_scrub "${2:-effects-cube-reverse}" 90 0 1.0 ;;
    wobbly) desktop 1; user "kwick-effects set wobbly on >/dev/null 2>&1; true"; SLOW=1 live "${2:-effects-wobbly}" 6 act_wobble ;;
    glass) desktop 1; SLOW=1 live "${2:-effects-liquidglass}" 7 act_glass ;;
    magiclamp) desktop 1; user "kwick-effects set lamp on >/dev/null 2>&1; true"; live "${2:-effects-magiclamp}" $((4 * SLOW)) act_minimize ;;
    dissolve) desktop 3; open_close dissolve; live_oc "${2:-effects-dissolve}" ;;
    flip|door|tilt)
      desktop 3
      open_close flip
      user "kwick-effects param flip $1 >/dev/null 2>&1; true"
      live_oc "${2:-effects-3dopen$([ "$1" = flip ] || echo "-$1")}" ;;
    flame|inferno|ember|blue|legacy)
      desktop 3
      open_close flame
      user "kwick-effects flame-style $([ "$1" = flame ] && echo classic || echo "$1") >/dev/null 2>&1; true"
      live_oc "${2:-effects-flame$([ "$1" = flame ] || echo "-$1")}" ;;
    all) for s in cube wobbly magiclamp flame inferno ember blue legacy dissolve flip door tilt glass; do scene "$s"; done ;;
    *) usage; exit 2 ;;
  esac
}

[ $# -ge 1 ] || { usage; exit 2; }
scene "$@"
