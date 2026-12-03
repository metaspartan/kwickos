#!/bin/sh
[ "$(id -u)" = 0 ] || { echo "run as root in a throwaway KwickOS desktop container (it installs and removes real packages)"; exit 2; }
SRC=${SRC:-$(cd "$(dirname "$0")/.." && pwd)}
BE=${KWICK_STORE_BACKEND:-/usr/lib/kwick/store/backend}
PKG=${KWICK_STORE_PKG:-/usr/lib/kwick/store/kwick-store-pkg}
STATE=${KWICK_STORE_STATE:-/var/lib/kwick/store}
DEB=${DEB_APP:-galculator}
FP=${FLATPAK_APP:-com.daidouji.oneko}
VENDOR=${VENDOR_APP:-tailscale}
NIXPKG=${NIX_APP:-hello}
fail=0
skips=""
ok() { printf 'ok    %s\n' "$1"; }
bad() { printf 'FAIL  %s\n' "$1"; fail=1; }
skip() { printf 'skip  %s\n' "$1"; skips="$skips $2"; }
t0() { T0=$(date +%s%3N); }
ms() { echo $(( $(date +%s%3N) - T0 )); }

if [ "${INSTALL:-0}" = 1 ]; then
	lf() { mkdir -p "$(dirname "$2")"; sed 's/\r$//' "$1" > "$2"; chmod "${3:-644}" "$2"; }
	rbin() { for d in "${KWICK_RUST_BIN_DIR:-}" "$SRC/src/rust/$1/target/release"; do [ -n "$d" ] && [ -x "$d/$1" ] && { echo "$d/$1"; return 0; }; done; echo "missing $1: build it with scripts/build-rust.sh" >&2; return 1; }
	b=$(rbin kwick-store-backend) && install -D -m 755 "$b" /usr/lib/kwick/store/backend
	lf "$SRC/desktop/rootfs/usr/lib/kwick/store/kwick-store-pkg" /usr/lib/kwick/store/kwick-store-pkg 755
	for f in "$SRC"/desktop/rootfs/usr/share/kwick/store/*.qml "$SRC"/desktop/rootfs/usr/share/kwick/store/qmldir "$SRC"/desktop/rootfs/usr/share/kwick/store/curated.json; do lf "$f" "/usr/share/kwick/store/$(basename "$f")"; done
	lf "$SRC/rootfs/usr/bin/kwick-vendor" /usr/bin/kwick-vendor 755
	lf "$SRC/rootfs/usr/bin/kwick-nix" /usr/bin/kwick-nix 755
	b=$(rbin kwick-nix-index) && install -D -m 755 "$b" /usr/lib/kwick/nix/kwick-nix-index
	lf "$SRC/config/nix.env" /usr/lib/kwick/nix/nix.env
	lf "$SRC/rootfs/usr/sbin/kwick-update" /usr/sbin/kwick-update 755
	mkdir -p /usr/lib/kwick/vendor
	lf "$SRC/config/vendor/apps.tsv" /usr/lib/kwick/vendor/apps.tsv
	lf "$SRC/config/vendor/repos.tsv" /usr/lib/kwick/vendor/repos.tsv
	cp -r "$SRC/config/vendor/keys" /usr/lib/kwick/vendor/
fi

be() { "$BE" "$@"; }
field() { python3 -I -c 'import json,sys
try:
    d = json.load(sys.stdin)
except ValueError:
    d = {}
for k in sys.argv[1].split("."):
    d = d.get(k) if isinstance(d, dict) else None
print("" if d is None else (json.dumps(d) if isinstance(d, (dict, list, bool)) else d))' "$1"; }
has_key() { python3 -I -c 'import json,sys
d = json.load(sys.stdin)
sys.exit(0 if any(i.get("key") == sys.argv[1] or i.get("pkg") == sys.argv[1] or i.get("id") == sys.argv[1] for i in d.get("items", [])) else 1)' "$1"; }
result() { cut -d' ' -f2 "$STATE/result" 2>/dev/null; }

SERVE_IN=/tmp/store-e2e.in
SERVE_OUT=/tmp/store-e2e.out
serve_start() {
	rm -f "$SERVE_IN" "$SERVE_OUT"
	mkfifo "$SERVE_IN"
	"$BE" serve < "$SERVE_IN" > "$SERVE_OUT" &
	SERVE_PID=$!
	exec 7>"$SERVE_IN"
	echo 0 > /tmp/store-e2e.seq
}
serve_stop() { exec 7>&-; wait "$SERVE_PID" 2>/dev/null; }
scall() {
	SEQ=$(( $(cat /tmp/store-e2e.seq) + 1 ))
	echo "$SEQ" > /tmp/store-e2e.seq
	cmd=$1; shift
	args=$(python3 -I -c 'import json,sys; print(json.dumps(sys.argv[1:]))' "$@")
	printf '{"id":%d,"cmd":"%s","args":%s}\n' "$SEQ" "$cmd" "$args" >&7
	i=0
	while [ $i -lt 600 ]; do
		line=$(grep "^{\"id\":$SEQ," "$SERVE_OUT" | tail -n 1)
		[ -n "$line" ] && { printf '%s\n' "$line" | field out; return 0; }
		sleep 0.05
		i=$((i + 1))
	done
	return 1
}

section() { case " ${SECTIONS:-debian flathub vendor update nix failures qml bench} " in *" $1 "*) return 0 ;; esac; return 1; }

echo "== catalog"
t0; r=$(be refresh); echo "refresh $(ms) ms: $r"
[ "$(printf '%s' "$r" | field count)" -gt 100 ] 2>/dev/null && ok "catalog built ($(printf '%s' "$r" | field count) apps)" || bad "catalog refresh: $r"

if section debian; then
	echo "== Debian: $DEB"
	dpkg -s "$DEB" >/dev/null 2>&1 && apt-get remove -y "$DEB" >/dev/null 2>&1
	key=apt:$DEB
	[ "$(be app "$key" | field installed)" = false ] && ok "app page shows $DEB as not installed" || bad "app page before install"
	be search "$DEB" | python3 -I -c 'import json,sys; d=json.load(sys.stdin); sys.exit(0 if any(x.get("pkg")==sys.argv[1] for x in d["items"]+d["packages"]) else 1)' "$DEB" && ok "search finds $DEB" || bad "search $DEB"
	t0; out=$("$PKG" install apt "$DEB" 2>&1); rc=$?
	[ $rc = 0 ] && [ "$(result)" = 0 ] && ok "install $DEB ($(ms) ms)" || bad "install $DEB rc=$rc: $out"
	[ ! -e "$STATE/job" ] && ok "job file cleared" || bad "job file left behind"
	[ "$(be app "$key" | field installed)" = true ] && ok "app page shows installed" || bad "app page after install"
	be installed | has_key "$DEB" && ok "Installed lists $DEB" || bad "Installed misses $DEB"
	l=$(be launch "$key")
	d=$(printf '%s' "$l" | field desktop)
	if [ "$(printf '%s' "$l" | field ok)" = true ] && [ -f "$d" ]; then
		exe=$(sed -n 's/^Exec=\([^ ]*\).*/\1/p' "$d" | head -n 1)
		command -v "$exe" >/dev/null && ok "Open runs $exe from $d" || bad "Open: $exe not found"
	else bad "Open: $l"; fi
	out=$("$PKG" update apt "$DEB" 2>&1) && ok "update $DEB (already current)" || bad "update $DEB: $out"
	out=$("$PKG" remove apt "$DEB" 2>&1) && ok "remove $DEB" || bad "remove $DEB: $out"
	[ "$(be app "$key" | field installed)" = false ] && ok "app page shows removed" || bad "app page after remove"
	out=$("$PKG" remove apt kwick-desktop 2>&1) && bad "removing kwick-desktop was allowed" || ok "kwick-desktop is protected: $out"
fi

if section update; then
	echo "== Debian update through the Store"
	if /usr/sbin/kwick-update check --quiet >/tmp/check.log 2>&1; then ok "kwick-update check"; else bad "kwick-update check: $(tail -n 2 /tmp/check.log)"; fi
	u=$(be updates)
	pkg=$(printf '%s' "$u" | python3 -I -c 'import json,sys; d=json.load(sys.stdin); s=[x["name"] for x in d.get("system",[]) if x["name"] in ("firefox-esr","thunderbird","libreoffice-core")] or [x["name"] for x in d.get("system",[])]; print(s[0] if s else "")')
	if [ -n "$pkg" ]; then
		from=$(dpkg-query -W -f '${Version}' "$pkg")
		t0; out=$("$PKG" update apt "$pkg" 2>&1); rc=$?
		to=$(dpkg-query -W -f '${Version}' "$pkg")
		[ $rc = 0 ] && [ "$from" != "$to" ] && ok "update $pkg $from -> $to ($(ms) ms)" || bad "update $pkg rc=$rc $from -> $to: $out"
	else
		skip "no pending Debian update in this image" update
	fi
fi

if section flathub; then
	echo "== Flathub: $FP"
	if ! command -v flatpak >/dev/null; then skip "flatpak is not installed" flathub; else
		flatpak uninstall -y --noninteractive --system "$FP" >/dev/null 2>&1
		key=flathub:$FP
		a=$(be app "$key")
		[ "$(printf '%s' "$a" | field installed)" = false ] && ok "app page: not installed, download $(printf '%s' "$a" | field download)" || bad "flathub app page: $(printf '%s' "$a" | head -c 300)"
		printf '%s' "$(printf '%s' "$a" | field download)" | grep -q '?' && bad "download size has a broken unit"
		t0; out=$("$PKG" install flatpak flathub "$FP" 2>&1); rc=$?
		[ $rc = 0 ] && ok "install $FP ($(ms) ms)" || bad "install $FP rc=$rc: $out"
		[ "$(be app "$key" | field installed)" = true ] && ok "app page shows installed" || bad "app page after flatpak install"
		be installed | has_key "$key" && ok "Installed lists $FP" || bad "Installed misses $FP"
		l=$(be launch "$key")
		[ "$(printf '%s' "$l" | field ok)" = true ] && ok "Open: $(printf '%s' "$l" | field desktop)" || bad "Open $FP: $l"
		cur=$(flatpak info --system --show-commit "$FP" 2>/dev/null)
		old=$(flatpak remote-info --system --log flathub "app/$FP/$(flatpak --default-arch)/stable" 2>/dev/null | sed -n 's/^ *Commit: //p' | sed -n 2p)
		if [ -n "$old" ] && flatpak update -y --noninteractive --system --commit="$old" "$FP" >/dev/null 2>&1; then
			ok "downgraded $FP to ${old%"${old#????????}"}"
			out=$("$PKG" update flatpak "$FP" 2>&1); rc=$?
			now=$(flatpak info --system --show-commit "$FP" 2>/dev/null)
			[ $rc = 0 ] && [ "$now" = "$cur" ] && ok "Store update brought $FP back to the latest commit" || bad "flatpak update rc=$rc now=$now want=$cur: $out"
		else
			skip "$FP has no older commit to downgrade to" flathub-update
		fi
		out=$("$PKG" remove flatpak "$FP" 2>&1) && ok "remove $FP" || bad "remove $FP: $out"
		[ "$(be app "$key" | field installed)" = false ] && ok "app page shows removed" || bad "app page after flatpak remove"
	fi
fi

if section vendor; then
	echo "== Vendor: $VENDOR"
	if [ "$(dpkg --print-architecture)" != amd64 ] && [ "$VENDOR" != tailscale ]; then skip "vendor app $VENDOR is amd64 only" vendor; else
		key=vendor:$VENDOR
		a=$(be app "$key")
		[ "$(printf '%s' "$a" | field installed)" = false ] && [ "$(printf '%s' "$a" | field repoOn)" = false ] && ok "app page: not installed, repository off" || bad "vendor app page: $(printf '%s' "$a" | head -c 300)"
		t0; out=$("$PKG" install vendor "$VENDOR" 2>&1); rc=$?
		[ $rc = 0 ] && ok "install $VENDOR ($(ms) ms)" || bad "install $VENDOR rc=$rc: $out"
		a=$(be app "$key")
		[ "$(printf '%s' "$a" | field installed)" = true ] && [ "$(printf '%s' "$a" | field repoOn)" = true ] && ok "app page: installed $(printf '%s' "$a" | field installedVer), repository on" || bad "vendor after install: $(printf '%s' "$a" | head -c 300)"
		pkg=$(printf '%s' "$a" | field pkg)
		cur=$(dpkg-query -W -f '${Version}' "$pkg")
		old=$(apt-cache madison "$pkg" 2>/dev/null | awk -F'|' '{gsub(/ /,"",$2); print $2}' | grep -vx "$cur" | head -n 1)
		if [ -n "$old" ] && apt-get install -y --allow-downgrades "$pkg=$old" >/dev/null 2>&1; then
			ok "downgraded $pkg to $old"
			out=$("$PKG" update vendor "$VENDOR" 2>&1); rc=$?
			now=$(dpkg-query -W -f '${Version}' "$pkg")
			[ $rc = 0 ] && [ "$now" = "$cur" ] && ok "Store update brought $pkg back to $cur" || bad "vendor update rc=$rc now=$now want=$cur: $out"
		else
			skip "no older $pkg in the vendor repository" vendor-update
		fi
		out=$("$PKG" remove vendor "$VENDOR" 2>&1) && ok "remove $VENDOR" || bad "remove $VENDOR: $out"
		a=$(be app "$key")
		[ "$(printf '%s' "$a" | field installed)" = false ] && [ "$(printf '%s' "$a" | field repoOn)" = false ] && ok "removed with its repository" || bad "vendor after remove: $(printf '%s' "$a" | head -c 300)"
	fi
fi

if section nix; then
	echo "== Nix: $NIXPKG"
	if ! id kwicktest >/dev/null 2>&1; then useradd -m -s /bin/sh kwicktest 2>/dev/null; fi
	if [ ! -x /nix/var/nix/profiles/default/bin/nix ]; then
		t0; out=$(SUDO_USER=kwicktest kwick-nix enable --single-user 2>&1); rc=$?
		[ $rc = 0 ] && ok "kwick-nix enable --single-user ($(ms) ms)" || skip "Nix could not be turned on in this container: $(printf '%s' "$out" | tail -n 1)" nix
	fi
	if [ -x /nix/var/nix/profiles/default/bin/nix ]; then
		asu() { su -s /bin/sh kwicktest -c "cd; $*"; }
		asu "$BE refresh" >/dev/null 2>&1
		a=$(asu "$BE app nix:$NIXPKG")
		[ "$(printf '%s' "$a" | field installed)" = false ] && ok "app page nix:$NIXPKG not installed" || bad "nix app page: $(printf '%s' "$a" | head -c 300)"
		t0; r=$(asu "$BE userjob nix install $NIXPKG")
		[ "$(printf '%s' "$r" | field ok)" = true ] && ok "install nix:$NIXPKG ($(ms) ms)" || bad "nix install: $r"
		[ "$(asu "$BE app nix:$NIXPKG" | field installed)" = true ] && ok "app page shows installed" || bad "nix app page after install"
		asu "$BE installed" | has_key "nix:$NIXPKG" && ok "Installed lists nix:$NIXPKG" || bad "Installed misses nix:$NIXPKG"
		asu "\$HOME/.nix-profile/bin/$NIXPKG" >/dev/null 2>&1 && ok "$NIXPKG runs" || bad "$NIXPKG does not run"
		r=$(asu "$BE userjob nix remove $NIXPKG")
		[ "$(printf '%s' "$r" | field ok)" = true ] && ok "remove nix:$NIXPKG" || bad "nix remove: $r"
		[ "$(asu "$BE app nix:$NIXPKG" | field installed)" = false ] && ok "app page shows removed" || bad "nix app page after remove"
	fi
fi

if section failures; then
	echo "== failure paths"
	serve_start
	[ "$(scall app "apt:$DEB" | field installed)" = false ] && ok "warm backend: $DEB not installed" || bad "warm backend app page"
	apt-get install -y "$DEB" >/dev/null 2>&1
	[ "$(scall app "apt:$DEB" | field installed)" = true ] && ok "warm backend sees an install made outside the Store" || bad "warm backend missed an outside install"
	s1=$(scall state)
	apt-get remove -y "$DEB" >/dev/null 2>&1
	[ "$(scall app "apt:$DEB" | field installed)" = false ] && ok "warm backend sees a removal made outside the Store" || bad "warm backend missed an outside removal"
	s2=$(scall state)
	[ -n "$s1" ] && [ "$s1" != "$s2" ] && ok "state fingerprint changes after an outside removal" || bad "state fingerprint did not change: $s1"
	serve_stop

	python3 -I -c 'import fcntl,time; f=open("/var/lib/dpkg/lock-frontend","w"); fcntl.flock(f, fcntl.LOCK_EX); fcntl.lockf(f, fcntl.LOCK_EX); open("/tmp/locked","w").close(); time.sleep(6)' &
	lp=$!
	while [ ! -e /tmp/locked ]; do sleep 0.1; done
	saw=
	( while kill -0 $lp 2>/dev/null; do grep -q "Waiting for another installer" "$STATE/progress" 2>/dev/null && { echo yes > /tmp/saw; break; }; sleep 0.2; done ) &
	t0; out=$(timeout 120 "$PKG" install apt "$DEB" 2>&1); rc=$?
	wait $lp 2>/dev/null; rm -f /tmp/locked
	d=$(ms)
	[ $rc = 0 ] && [ "$d" -ge 4000 ] && ok "install waits for a busy package manager and then works ($d ms)" || bad "install while apt is busy rc=$rc after $d ms: $out"
	[ -s /tmp/saw ] && ok "progress says it is waiting for another installer" || bad "no waiting message while the package manager was busy"
	rm -f /tmp/saw
	[ ! -e "$STATE/job" ] && ok "job file cleared" || bad "job file left after waiting"
	apt-get remove -y "$DEB" >/dev/null 2>&1

	"$PKG" install apt "$DEB" >/tmp/first.log 2>&1 &
	p1=$!
	"$PKG" install apt "$DEB" >/tmp/second.log 2>&1
	rc2=$?
	wait $p1
	rc1=$?
	if [ $rc1 = 0 ] && [ $rc2 != 0 ]; then refused=/tmp/second.log; elif [ $rc2 = 0 ] && [ $rc1 != 0 ]; then refused=/tmp/first.log; else refused=; fi
	[ -n "$refused" ] && grep -q "another install is running" "$refused" && ok "a second install at the same time is refused" || bad "double install rc1=$rc1 rc2=$rc2: $(cat /tmp/first.log /tmp/second.log)"
	apt-get remove -y "$DEB" >/dev/null 2>&1

	printf 'Types: deb\nURIs: http://unreachable.invalid/debian\nSuites: trixie\nComponents: main\n' > /etc/apt/sources.list.d/zz-broken.sources
	t0; r=$(timeout 300 "$BE" refresh --force); rc=$?
	[ $rc = 0 ] && [ "$(printf '%s' "$r" | field count)" -gt 100 ] 2>/dev/null && ok "catalog refresh with an unreachable repository still works ($(ms) ms)" || bad "refresh with a broken repo rc=$rc: $r"
	out=$("$PKG" install apt "$DEB" 2>&1) && ok "install works with an unreachable repository configured" || bad "install with a broken repo: $out"
	rm -f /etc/apt/sources.list.d/zz-broken.sources
	apt-get remove -y "$DEB" >/dev/null 2>&1
fi

if section offline; then
	echo "== no network (run the container with --network none)"
	t0; r=$(be refresh); echo "refresh offline $(ms) ms: $r"
	[ "$(printf '%s' "$r" | field count)" -gt 100 ] 2>/dev/null && ok "catalog still loads offline" || bad "offline refresh: $r"
	a=$(be app "flathub:$FP")
	[ -n "$(printf '%s' "$a" | field name)" ] && ok "Flathub app page opens offline" || bad "offline flathub app page: $(printf '%s' "$a" | head -c 200)"
	t0; out=$(timeout 120 "$PKG" install apt "$DEB" 2>&1); rc=$?
	[ $rc != 0 ] && [ $rc != 124 ] && printf '%s' "$out" | grep -q "internet connection" && ok "Debian install fails in $(ms) ms with: $out" || bad "offline apt install rc=$rc: $out"
	t0; out=$(timeout 120 "$PKG" install flatpak flathub "$FP" 2>&1); rc=$?
	[ $rc != 0 ] && [ $rc != 124 ] && printf '%s' "$out" | grep -q "internet connection" && ok "Flathub install fails in $(ms) ms with: $out" || bad "offline flatpak install rc=$rc: $out"
	t0; out=$(timeout 120 "$PKG" install vendor "$VENDOR" 2>&1); rc=$?
	[ $rc != 0 ] && [ $rc != 124 ] && printf '%s' "$out" | grep -q "internet connection" && ok "vendor install fails in $(ms) ms with: $out" || bad "offline vendor install rc=$rc: $out"
	[ "$(be app "vendor:$VENDOR" | field installed)" = false ] && ok "vendor app page still shows $VENDOR as not installed" || bad "vendor app page after a failed install"
	[ ! -e "$STATE/job" ] && ok "no job file left behind" || bad "job file left behind offline"
fi

if section disk; then
	echo "== full disk (run with --tmpfs /var/cache/apt/archives:size=2m)"
	big=${BIG_APP:-inkscape}
	t0; out=$(timeout 300 "$PKG" install apt "$big" 2>&1); rc=$?
	[ $rc != 0 ] && [ $rc != 124 ] && printf '%s' "$out" | grep -q "not enough free disk space" && ok "install of $big on a full disk fails in $(ms) ms with: $out" || bad "full disk rc=$rc: $out"
	dpkg -s "$big" >/dev/null 2>&1 && bad "$big got installed anyway" || ok "$big is not half installed"
fi

qml_run() {
	app=/usr/lib/kwick/kwick-settings-app
	[ -x "$app" ] || return 1
	cp "$SRC/tests/$1" "/usr/share/kwick/store/E2e.qml"
	shift
	mkdir -p /tmp/store-e2e-bin /tmp/store-e2e-rt
	chmod 700 /tmp/store-e2e-rt
	printf '#!/bin/sh\nexit 1\n' > /tmp/store-e2e-bin/sudo
	printf '#!/bin/sh\n[ -e /tmp/pkexec-cancel ] && exit 126\nexec "$@"\n' > /tmp/store-e2e-bin/pkexec
	chmod 755 /tmp/store-e2e-bin/*
	PATH=/tmp/store-e2e-bin:$PATH XDG_RUNTIME_DIR=/tmp/store-e2e-rt QT_QPA_PLATFORM=offscreen QT_QUICK_CONTROLS_STYLE=Basic QML_XHR_ALLOW_FILE_READ=1 \
		KWICK_APP_ID=kwick-store-e2e KWICK_APP_QML=/usr/share/kwick/store/E2e.qml timeout 600 "$app" "$@" 2>&1 | sed -n 's/^qml: //p'
	rm -f /usr/share/kwick/store/E2e.qml /tmp/pkexec-cancel
}

if section qml; then
	echo "== the Store's QML layer: queue, password, outside changes, backend crash"
	if [ -x /usr/lib/kwick/kwick-settings-app ]; then
		apt-get remove -y "$DEB" >/dev/null 2>&1
		qml_run store-flow.qml > /tmp/flow.log
		sed 's/^FLOW //' /tmp/flow.log | grep -v '^done'
		grep -q "FLOW done fails=0" /tmp/flow.log && ok "QML flow" || bad "QML flow"
		apt-get remove -y "$DEB" >/dev/null 2>&1
	else
		skip "kwick-settings-app is not installed" qml
	fi
fi

if section bench; then
	echo "== timings through the Store's QML layer (command line, then warm backend)"
	if [ -x /usr/lib/kwick/kwick-settings-app ]; then
		qml_run store-bench.qml --cli | sed 's/^BENCH /cli   /'
		qml_run store-bench.qml | sed 's/^BENCH /warm  /'
	else
		skip "kwick-settings-app is not installed" bench
	fi
fi

echo
[ -n "$skips" ] && echo "skipped:$skips"
[ $fail = 0 ] && echo "store e2e: all passed" || echo "store e2e: FAILED"
exit $fail
