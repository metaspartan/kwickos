case $- in *i*) ;; *) return 2>/dev/null || exit 0 ;; esac
[ -n "${KWICK_BANNER_SHOWN:-}" ] && return 0 2>/dev/null
export KWICK_BANNER_SHOWN=1
kw_t=$(awk 'FILENAME == "/proc/uptime" { u = $1; next } /MemTotal/{t=$2}/MemAvailable/{a=$2}END{d=int(u/86400); h=int(u%86400/3600); m=int(u%3600/60); if (d) up=sprintf("%dd %dh", d, h); else if (h) up=sprintf("%dh %dm", h, m); else if (m) up=sprintf("%dm", m); else up=sprintf("%ds", int(u)); printf "%d/%d MiB|%s", (t-a)/1024, t/1024, up}' /proc/meminfo /proc/uptime 2>/dev/null)
mem=${kw_t%|*}
up=${kw_t#*|}
ip=$(ip -4 -o addr show scope global 2>/dev/null | awk '{print $4; exit}')
kw_rel=
[ -r /etc/kwick-release ] && read -r kw_rel </etc/kwick-release
if [ -r /proc/sys/kernel/osrelease ]; then read -r kw_kr </proc/sys/kernel/osrelease; else kw_kr=$(uname -r); fi
printf '  \033[1;36m%s\033[0m  kernel %s  up %s  mem %s  ip %s\n\n' "$kw_rel" "$kw_kr" "$up" "$mem" "${ip:-none}"
unset kw_t kw_rel kw_kr
