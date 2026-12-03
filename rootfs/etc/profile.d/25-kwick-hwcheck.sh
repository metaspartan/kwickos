case $- in *i*) ;; *) return 2>/dev/null || exit 0 ;; esac
if [ -x /usr/bin/kwick-hwcheck ] && [ -t 1 ] && [ -z "${WAYLAND_DISPLAY:-}${DISPLAY:-}${KWICK_HWCHECK_HINT:-}" ] && ! grep -qis desktop /etc/kwick-edition; then
	export KWICK_HWCHECK_HINT=1
	kwick_hw_hint=$(/usr/bin/kwick-hwcheck hint 2>/dev/null)
	[ -n "$kwick_hw_hint" ] && printf '\033[1;33m%s\033[0m\n\n' "$kwick_hw_hint"
	unset kwick_hw_hint
fi
