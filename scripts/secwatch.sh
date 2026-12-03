#!/bin/bash
set -uo pipefail
SRC=${SRC:-$(cd "$(dirname "$0")/.." && pwd)}
CFG=$SRC/config/secwatch
SOURCES=$SRC/config/musl-lean/sources
PATCHES=$SRC/config/musl-lean/patches
OUT=${SECWATCH_OUT:-${RUNNER_TEMP:-$SRC}/secwatch-out}
WORK=${SECWATCH_WORK:-$(mktemp -d)}
UA="kwickos-secwatch/1"
TAB=$'\t'
NAME_RE='^[a-z0-9]+(\+CVE-[0-9]{4}-[0-9]+)?$'
VER_RE='^[0-9A-Za-z._+-]{1,40}$'
SHA_RE='^[0-9a-f]{64}$'
TEXT_RE='^[A-Za-z0-9 ._@():/,+-]{0,400}$'
COSIGN_BIN=${COSIGN_BIN:-cosign}

log() { printf 'secwatch: %s\n' "$*" >&2; }
die() { log "$*"; exit 1; }
flat() { printf '%s' "$*" | tr '\t\r\n' '   '; }
summary() { printf '%s\n' "$*"; [ -z "${GITHUB_STEP_SUMMARY:-}" ] || printf '%s\n' "$*" >> "$GITHUB_STEP_SUMMARY"; }
vgt() { [ -n "$1" ] && [ -n "$2" ] && [ "$1" != "$2" ] && [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -n 1)" = "$1" ]; }
vge() { [ "$1" = "$2" ] || vgt "$1" "$2"; }
series() {
	local v=$1 d=$2
	[ "$d" -gt 0 ] || { echo all; return; }
	printf '%s' "$v" | grep -oE "^[0-9]+(\.[0-9]+){$((d - 1))}" | head -n 1
}
finding() {
	local key=$1 sev=$2 title=$3 detail=$4
	printf '%s\t%s\t%s\t%s\n' "$(flat "$key")" "$sev" "$(flat "$title")" "$(flat "$detail")" >> "$OUT/findings.tsv"
}
http() {
	curl -fsSL --proto '=https' --proto-redir '=https' --tlsv1.2 --retry 3 --retry-delay 5 --connect-timeout 20 --speed-limit 2000 --speed-time 30 --max-time 900 --max-filesize 1500000000 -A "$UA" "$@"
}

mirrors_of() { awk -F'	' -v n="$1" -v r="$2" '$1 == n && $2 == r { print $3 }' "$CFG/mirrors.tsv" 2>/dev/null; }

fetch_any() {
	local out=$1 name=$2 role=$3 v=$4 t=$5 primary=$6 u
	rm -f "$out"
	http -o "$out" "$primary" 2>/dev/null && return 0
	for u in $(mirrors_of "$name" "$role"); do
		[ "$u" != repo ] || continue
		rm -f "$out"
		if http -o "$out" "$(tmpl "$u" "$v" "$t")" 2>/dev/null; then
			log "$name $v: $role served by a mirror ($(tmpl "$u" "$v" "$t")); the signature is still checked against the pinned key"
			return 0
		fi
	done
	rm -f "$out"
	return 1
}

fetch_sig() {
	local out=$1 name=$2 v=$3 t=$4 primary=$5 stored
	fetch_any "$out" "$name" sig "$v" "$t" "$primary" && return 0
	mirrors_of "$name" sig | grep -qx repo || return 1
	stored=$CFG/sigs/$(basename "$primary")
	[ -s "$stored" ] || return 1
	cp "$stored" "$out" || return 1
	log "$name $v: upstream signature unreachable, using the detached signature stored in config/secwatch/sigs; it is still checked against the pinned key"
	return 0
}

NIXPIN=$SRC/config/nix.env
nix_pin() { sed -n "s/^$1=\([0-9A-Za-z._-]*\)$/\1/p" "$NIXPIN" 2>/dev/null | head -n 1; }
nix_var() { case $1 in nixamd64) echo NIX_SHA256_AMD64 ;; nixarm64) echo NIX_SHA256_ARM64 ;; nixriscv64) echo NIX_SHA256_RISCV64 ;; esac; }
nix_system() { case $1 in nixamd64) echo x86_64-linux ;; nixarm64) echo aarch64-linux ;; nixriscv64) echo riscv64-linux ;; esac; }
nixcache_keys() { awk -F'\t' -v g="$1" '$1 == g && $2 == "nixcache" { print $3 }' "$CFG/signers.tsv"; }

bb_ver() { sed -n 's/^BB_VER=\${BB_VER:-\([0-9.]*\)}$/\1/p' "$SRC/scripts/build-userland.sh" | head -n 1; }
bb_sha() { sed -n 's/^BB_SHA256=\${BB_SHA256:-\([0-9a-f]\{64\}\)}$/\1/p' "$SRC/scripts/build-userland.sh" | head -n 1; }
cur_ver() {
	case $1 in
	busybox) bb_ver ;;
	nixamd64 | nixarm64 | nixriscv64) nix_pin NIX_VERSION ;;
	*) awk -v n="$1" '$1 == n { print $2 }' "$SOURCES" ;;
	esac
}
cur_sha() {
	case $1 in
	busybox) bb_sha ;;
	nixamd64 | nixarm64 | nixriscv64) nix_pin "$(nix_var "$1")" ;;
	*) awk -v n="$1" '$1 == n { print $3 }' "$SOURCES" ;;
	esac
}

tmpl() {
	local s=$1 v=$2 t=$3
	s=${s//\{v\}/$v}
	s=${s//\{t\}/$t}
	printf '%s' "$s"
}

signers_of() { awk -F'\t' -v g="$1" '$1 == g && $2 == "pgp" { print $3 }' "$CFG/signers.tsv"; }

gpg_home() {
	local g=$1 h=$WORK/gpg-$1 fp f got n
	if [ -f "$h/.ready" ]; then echo "$h"; return 0; fi
	rm -rf "$h"
	mkdir -p "$h"
	chmod 700 "$h"
	for fp in $(signers_of "$g"); do
		f=$CFG/keys/$fp.asc
		[ -f "$f" ] || { log "$g: pinned key file for $fp is missing"; return 1; }
		n=$(gpg --homedir "$h" --batch --show-keys --with-colons "$f" 2>/dev/null | awk -F: '$1 == "pub" { c++ } END { print c + 0 }')
		got=$(gpg --homedir "$h" --batch --show-keys --with-colons "$f" 2>/dev/null | awk -F: '$1 == "pub" { p = 1; next } p && $1 == "fpr" { print $10; exit }')
		[ "$n" = 1 ] && [ "$got" = "$fp" ] || { log "$g: key file $fp.asc does not contain exactly the pinned key"; return 1; }
		gpg --homedir "$h" --batch --quiet --import "$f" 2>/dev/null || { log "$g: cannot import $fp"; return 1; }
	done
	: > "$h/.ready"
	echo "$h"
}

verify_pgp() {
	local file=$1 sig=$2 grp=$3 stream=$4 h st fp allowed
	h=$(gpg_home "$grp") || return 1
	if [ "$stream" = 1 ]; then
		st=$(xz -dc -- "$file" 2>/dev/null | gpg --homedir "$h" --batch --no-auto-key-retrieve --no-auto-key-locate --trust-model always --status-fd 1 --verify "$sig" - 2>/dev/null)
	else
		st=$(gpg --homedir "$h" --batch --no-auto-key-retrieve --no-auto-key-locate --trust-model always --status-fd 1 --verify "$sig" "$file" 2>/dev/null)
	fi
	if [ "$PINNED_RECHECK" = 1 ]; then
		printf '%s\n' "$st" | grep -qE '^\[GNUPG:\] (BADSIG|EXPSIG|REVKEYSIG|ERRSIG|NO_PUBKEY|NODATA)' && return 1
		printf '%s\n' "$st" | grep -qE '^\[GNUPG:\] (GOODSIG|EXPKEYSIG) ' || return 1
	else
		printf '%s\n' "$st" | grep -qE '^\[GNUPG:\] (BADSIG|EXPSIG|EXPKEYSIG|REVKEYSIG|ERRSIG|NO_PUBKEY|NODATA)' && return 1
		printf '%s\n' "$st" | grep -q '^\[GNUPG:\] GOODSIG ' || return 1
	fi
	[ "$(printf '%s\n' "$st" | grep -c '^\[GNUPG:\] VALIDSIG ')" = 1 ] || return 1
	fp=$(printf '%s\n' "$st" | awk '$1 == "[GNUPG:]" && $2 == "VALIDSIG" { print $12 }')
	allowed=$(signers_of "$grp")
	case " ${allowed//$'\n'/ } " in *" $fp "*) ;; *) return 1 ;; esac
	SIGNER=$fp
	return 0
}

verify_nixcache() {
	local file=$1 script=$2 grp=$3 name=$4 keys out
	keys=$(nixcache_keys "$grp")
	[ -n "$keys" ] || { log "$grp: no pinned binary cache key"; return 1; }
	out=$(python3 "$SRC/scripts/nix-tarball-verify.py" "$(nix_system "$name")" "$file" "$script" $keys 2>/dev/null) || return 1
	SIGNER=${out%% *}
	return 0
}

verify_sigstore() {
	local file=$1 bundle=$2 grp=$3 ver=$4 id iss
	command -v "$COSIGN_BIN" >/dev/null 2>&1 || { log "cosign is not installed; refusing to accept an unverified Sigstore artifact"; return 1; }
	read -r id iss < <(awk -F'\t' -v g="$grp" -v v="$ver" '$1 == g && $2 == "sigstore" && index(v, $3 ".") == 1 { print $4, $5; exit }' "$CFG/signers.tsv")
	[ -n "${id:-}" ] && [ -n "${iss:-}" ] || { log "$grp: no pinned Sigstore identity for $ver"; return 1; }
	"$COSIGN_BIN" verify-blob --bundle "$bundle" --certificate-identity "$id" --certificate-oidc-issuer "$iss" "$file" >/dev/null 2>&1 || return 1
	SIGNER="$id ($iss)"
	return 0
}

extra_check() {
	local extra=$1 file=$2 v=$3 t=$4 sha=$5 want
	case $extra in
	-) return 0 ;;
	sha3)
		want=$6
		[ "$(openssl dgst -sha3-256 -r "$file" 2>/dev/null | cut -d' ' -f1)" = "$want" ]
		;;
	sums:*)
		http -o "$WORK/sums.txt" "$(tmpl "${extra#sums:}" "$v" "$t")" 2>/dev/null || return 2
		grep -qiE "(^|[[:space:]])$sha([[:space:]]|$)" "$WORK/sums.txt"
		;;
	*) return 1 ;;
	esac
}

secdb_load() {
	[ -f "$WORK/secdb.json" ] && return 0
	{ http https://secdb.alpinelinux.org/edge/main.json && http https://secdb.alpinelinux.org/edge/community.json; } 2>/dev/null |
		jq -s '[.[].packages[].pkg] | map({(.name): .secfixes}) | add' > "$WORK/secdb.json.new" 2>/dev/null && [ "$(jq -r type "$WORK/secdb.json.new" 2>/dev/null)" = object ] && mv "$WORK/secdb.json.new" "$WORK/secdb.json"
}

patched_cves() { awk '$1 ~ /^openssl\+/ { sub(/^openssl\+/, "", $1); print $1 }' "$SOURCES"; }

NEED_V=""
NEED_CVES=""
OUTSIDE=""
DISTRO=""
advisories() {
	local name=$1 alp=$2 pin=$3 pd=$4 cd=$5 fixed cves up rel c open
	NEED_V=""; NEED_CVES=""; OUTSIDE=""; DISTRO=""
	[ "$alp" != - ] || return 0
	[ -f "$WORK/secdb.json" ] || return 0
	local have
	have=" $(patched_cves | tr '\n' ' ') $(awk -F'\t' -v n="$name" '$1 == n { print $2 }' "$CFG/not-affected.tsv" 2> /dev/null | tr '\n' ' ')"
	while IFS=$'\t' read -r fixed cves; do
		[ -n "$fixed" ] || continue
		up=$(printf '%s' "${fixed%-r*}" | sed 's/_//g')
		rel=${fixed##*-r}
		if vgt "$up" "$pin"; then
			if [ "$(series "$up" "$cd")" = "$(series "$pin" "$cd")" ]; then
				if [ -z "$NEED_V" ] || vgt "$up" "$NEED_V"; then NEED_V=$up; fi
				NEED_CVES="$NEED_CVES $cves"
			else
				OUTSIDE="$OUTSIDE $up($cves)"
			fi
		elif [ "$up" = "$pin" ] && [ "${rel:-0}" != 0 ]; then
			open=""
			for c in $cves; do
				case $have in *" $c "*) ;; *) open="$open $c" ;; esac
			done
			[ -z "$open" ] || DISTRO="$DISTRO$open"
		fi
	done < <(jq -r --arg p "$alp" '.[$p] // {} | to_entries[] | "\(.key)\t\(.value | join(" "))"' "$WORK/secdb.json")
	NEED_CVES=$(echo "$NEED_CVES" | sed "s/^ *//" | tr ' ' '\n' | sort -u | awk 'NR <= 6 { printf "%s ", $0 } END { if (NR > 6) printf "and %d more", NR - 6 }' | sed 's/ $//')
	DISTRO=$(echo "$DISTRO" | tr ' ' '\n' | sort -u | tr '\n' ' ' | sed 's/ $//')
}

discover() {
	local kind=$1 arg=$2 re=$3 sedx=$4 m v
	case $kind in
	index)
		{ http "$arg" 2>/dev/null || for m in $(mirrors_of "$ARG_NAME" index); do http "$m" 2>/dev/null && break; done; } | grep -oE "$re" | sort -u | while read -r m; do
			v=$(printf '%s' "$m" | sed -E "$sedx")
			printf '%s\t-\t-\n' "$v"
		done
		;;
	tags)
		git ls-remote --tags --refs "$arg" 2>/dev/null | awk '{ sub("refs/tags/", "", $2); print $2 }' | grep -E "$re" | while read -r m; do
			v=$(printf '%s' "$m" | sed -E "$sedx")
			printf '%s\t%s\t-\n' "$v" "$m"
		done
		;;
	sqlite)
		http "$arg" 2>/dev/null | grep -E '^PRODUCT,[0-9.]+,[0-9]{4}/sqlite-autoconf-[0-9]+\.tar\.gz,[0-9]+,[0-9a-f]{64}$' | awk -F, '{ print $2 "\t" $3 "\t" $5 }'
		;;
	esac
}

SIGNER=""
PINNED_RECHECK=0
fetch_verify() {
	local name=$1 v=$2 t=$3 x=$4 urlt=$5 sk=$6 sigt=$7 grp=$8 extra=$9
	local url file sigfile rc
	url=$(tmpl "$urlt" "$v" "$t")
	file=$WORK/dl/$name-$v.bin
	sigfile=$WORK/dl/$name-$v.sig
	mkdir -p "$WORK/dl"
	rm -f "$file" "$sigfile"
	fetch_any "$file" "$name" file "$v" "$t" "$url" || return 2
	SIGNER=""
	case $sk in
	pgp | pgpstream)
		fetch_sig "$sigfile" "$name" "$v" "$t" "$(tmpl "$sigt" "$v" "$t")" || return 2
		if [ "$sk" = pgpstream ]; then verify_pgp "$file" "$sigfile" "$grp" 1 || return 1; else verify_pgp "$file" "$sigfile" "$grp" 0 || return 1; fi
		;;
	sigstore)
		http -o "$sigfile" "$(tmpl "$sigt" "$v" "$t")" 2>/dev/null || return 2
		verify_sigstore "$file" "$sigfile" "$grp" "$v" || return 1
		;;
	nixcache)
		http -o "$sigfile" "$(tmpl "$sigt" "$v" "$t")" 2>/dev/null || return 2
		verify_nixcache "$file" "$sigfile" "$grp" "$name" || return 1
		;;
	none) SIGNER="" ;;
	*) return 1 ;;
	esac
	FILE_SHA=$(sha256sum "$file" | cut -d' ' -f1)
	extra_check "$extra" "$file" "$v" "$t" "$FILE_SHA" "$x"
	rc=$?
	[ $rc = 0 ] || return 3
	FILE_PATH=$file
	FILE_URL=$url
	return 0
}

openssl_patch_review() {
	local file=$1 d=$WORK/ossl-src n f
	DROP=""
	rm -rf "$d"
	mkdir -p "$d"
	tar -xf "$file" -C "$d" --strip-components=1 2>/dev/null || return 1
	for n in $(awk '$1 ~ /^openssl\+/ { print $1 }' "$SOURCES"); do
		f=$PATCHES/$(basename "$(awk -v n="$n" '$1 == n { print $4 }' "$SOURCES")")
		[ -f "$f" ] || return 1
		if (cd "$d" && patch -p1 -s --dry-run < "$f" >/dev/null 2>&1); then
			(cd "$d" && patch -p1 -s < "$f" >/dev/null 2>&1) || return 1
		elif (cd "$d" && patch -p1 -s -R --dry-run < "$f" >/dev/null 2>&1); then
			DROP="$DROP $n"
		else
			PATCH_FAIL=$n
			return 1
		fi
	done
	return 0
}

scan_component() {
	local name=$1 pd=$2 cd=$3 dk=$4 da=$5 dre=$6 dsed=$7 urlt=$8 sk=$9 sigt=${10} grp=${11} alp=${12} extra=${13}
	local cur cands newer p low top target tried v t x rc cls why bad="" status stat_tgt note latest
	cur=$(cur_ver "$name")
	[ -n "$cur" ] || { finding "pin:$name" high "$name: pin not found" "the pinned version of $name could not be read from the repository"; summary "| $name | ? | - | - | pin not found |"; return; }
	advisories "$name" "$alp" "$cur" "$pd" "$cd"
	ARG_NAME=$name
	mapfile -t cands < <(discover "$dk" "$da" "$dre" "$dsed" | grep -E "^[0-9A-Za-z._+-]{1,40}${TAB}[0-9A-Za-z._/+-]{1,80}${TAB}[0-9a-f-]{1,64}\$" | sort -t "$TAB" -k1,1V -u)
	if [ ${#cands[@]} -eq 0 ]; then
		finding "discover:$name" medium "$name: upstream release list unavailable" "no releases could be read from $da; $name $cur could not be checked for updates"
		summary "| $name | $cur | - | - | upstream unreachable |"
		return
	fi
	latest=$(printf '%s\n' "${cands[@]}" | cut -f1 | sort -V | tail -n 1)
	newer=()
	for p in "${cands[@]}"; do
		v=${p%%"$TAB"*}
		vgt "$v" "$cur" || continue
		if [ "$(series "$v" "$pd")" = "$(series "$cur" "$pd")" ]; then newer+=("$p"); continue; fi
		if [ -n "$NEED_V" ] && [ "$(series "$v" "$cd")" = "$(series "$cur" "$cd")" ] && vge "$v" "$NEED_V"; then newer+=("$p"); fi
	done
	top=""
	for p in "${newer[@]}"; do
		v=${p%%"$TAB"*}
		[ "$(series "$v" "$pd")" = "$(series "$cur" "$pd")" ] || continue
		top=$v
	done
	target=""
	if [ -z "$NEED_V" ]; then
		target=$top
	elif [ -n "$top" ] && vge "$top" "$NEED_V"; then
		target=$top
	else
		low=""
		for p in "${newer[@]}"; do
			v=${p%%"$TAB"*}
			vge "$v" "$NEED_V" || continue
			low=$v
			break
		done
		if [ -n "$low" ]; then
			for p in "${newer[@]}"; do
				v=${p%%"$TAB"*}
				[ "$(series "$v" "$pd")" = "$(series "$low" "$pd")" ] && target=$v
			done
		else
			target=$top
		fi
	fi
	stat_tgt="-"
	status="up to date"
	if [ -n "$target" ]; then
		tried=""
		local order=()
		for p in "${newer[@]}"; do
			v=${p%%"$TAB"*}
			[ "$(series "$v" "$pd")" = "$(series "$target" "$pd")" ] && vge "$target" "$v" && order=("$p" "${order[@]}")
		done
		for p in "${order[@]}"; do
			IFS=$'\t' read -r v t x <<< "$p"
			fetch_verify "$name" "$v" "$t" "$x" "$urlt" "$sk" "$sigt" "$grp" "$extra"
			rc=$?
			if [ $rc = 2 ]; then tried="$tried $v(not published yet)"; continue; fi
			if [ $rc = 1 ]; then
				finding "verify:$name:$v" high "$name $v failed signature verification" "$name $v was published upstream but its signature did not verify against the pinned signing keys (or the signer is not pinned); nothing was changed. Investigate before trusting it: $(tmpl "$urlt" "$v" "$t")"
				status="BAD SIGNATURE for $v"
				bad=$v
				break
			fi
			if [ $rc = 3 ]; then
				finding "verify:$name:$v" high "$name $v failed its integrity cross-check" "$name $v did not match the upstream-published checksum; nothing was changed"
				status="checksum mismatch for $v"
				bad=$v
				break
			fi
			cls=review
			why="patch release"
			if [ "$sk" = none ]; then
				why="upstream does not sign releases, a human must review"
			else
				cls=auto
				if [ "$(series "$v" "$pd")" != "$(series "$cur" "$pd")" ]; then why="compatible release that fixes $NEED_CVES"; fi
			fi
			if [ "$why" = "patch release" ] && [ -n "$NEED_CVES" ] && vge "$v" "$NEED_V"; then why="patch release, fixes $NEED_CVES"; fi
			local drop=""
			if [ "$name" = openssl ]; then
				PATCH_FAIL=""
				if openssl_patch_review "$FILE_PATH"; then
					drop=$DROP
				else
					finding "patch:openssl:$v" high "openssl $v: a security patch no longer applies" "the pinned OpenSSL patches are neither applicable nor already included in $v (${PATCH_FAIL:-unreadable tarball}); the bump was not proposed"
					status="patch conflict for $v"
					bad=$v
					break
				fi
			fi
			printf 'bump\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$name" "$cur" "$v" "$FILE_SHA" "$FILE_URL" "$cls" "$(flat "${SIGNER:-unsigned}")" "$(flat "$why")" >> "$OUT/plan.tsv"
			for dp in $drop; do printf 'droppatch\t%s\t%s\n' "$dp" "$v" >> "$OUT/plan.tsv"; done
			status="update to $v ($cls)"
			stat_tgt=$v
			break
		done
		if [ -z "$bad" ] && [ "$stat_tgt" = - ]; then status="newer $target not published/verifiable yet:$tried"; fi
	fi
	if [ -n "$NEED_V" ] && { [ "$stat_tgt" = - ] || vgt "$NEED_V" "$stat_tgt"; }; then
		finding "advisory:$name" high "$name $cur is affected by $NEED_CVES" "Alpine's security database lists these CVEs fixed in $name $NEED_V; no verifiable in-policy upstream release at or above that version exists yet (latest verified candidate: ${stat_tgt}). Pinned: $cur."
	fi
	if [ -n "$DISTRO" ] && [ "$stat_tgt" = - ]; then
		finding "distro:$name" medium "$name $cur: distro-only fixes" "Alpine patches $DISTRO in $name $cur but upstream has no release carrying the fixes and the repository holds no patch for them"
	fi
	note=""
	[ -z "$OUTSIDE" ] || note=" (fixes outside policy:$OUTSIDE)"
	summary "| $name | $cur | $latest | $stat_tgt | $status$note |"
}

scan_keys() {
	local f fp exp now
	now=$(date +%s)
	for f in "$CFG"/keys/*.asc; do
		fp=$(basename "$f" .asc)
		exp=$(gpg --batch --show-keys --with-colons "$f" 2>/dev/null | awk -F: '$1 == "pub" { print $7; exit }')
		[ -n "$exp" ] || continue
		if [ "$exp" -lt "$now" ]; then
			finding "key:$fp" high "pinned signing key $fp has expired" "$(gpg --batch --show-keys --with-colons "$f" 2>/dev/null | awk -F: '$1 == "uid" { print $10; exit }'): refresh config/secwatch/keys/$fp.asc from the upstream project"
		elif [ "$exp" -lt $((now + 45 * 86400)) ]; then
			summary "- pinned signing key $fp expires on $(date -u -d "@$exp" +%F); refresh config/secwatch/keys/$fp.asc once upstream extends it"
		fi
	done
}

scan_vendor_keys() {
	local vcfg=$SRC/config/vendor repo vendor uri suite comps arches keys sums fprs foreign k sum got exp now best name
	[ -f "$vcfg/repos.tsv" ] || return 0
	now=$(date +%s)
	while IFS=$'	' read -r repo vendor uri suite comps arches keys sums fprs foreign; do
		case $repo in '' | '#'*) continue ;; esac
		IFS=, read -r -a ka <<<"$keys"
		IFS=, read -r -a sa <<<"$sums"
		best=0
		for i in "${!ka[@]}"; do
			k=${ka[$i]}
			sum=${sa[$i]:-}
			got=$(sha256sum "$vcfg/keys/$k" 2>/dev/null | cut -d' ' -f1)
			[ "$got" = "$sum" ] || finding "vendor-key:$repo:$k" high "vendor key $k for the $vendor repository does not match its pin" "config/vendor/keys/$k has sha256 ${got:-missing}, config/vendor/repos.tsv pins $sum"
			exp=$(gpg --batch --show-keys --with-colons "$vcfg/keys/$k" 2>/dev/null | awk -F: '($1 == "pub" || $1 == "sub") && $12 ~ /s/ { if ($7 == "") { print "never"; exit } if ($7 > m) m = $7 } END { if (m) print m }' | head -n 1)
			[ "$exp" = never ] && { best=never; continue; }
			[ "$best" != never ] && [ -n "$exp" ] && [ "$exp" -gt "$best" ] && best=$exp
		done
		[ "$best" = never ] || [ "$best" = 0 ] && continue
		if [ "$best" -lt "$now" ]; then
			finding "vendor-key:$repo" high "the $vendor repository key has expired" "every signing key in config/vendor/keys for $repo expired on $(date -u -d "@$best" +%F); fetch the vendor's new key, check its fingerprint and update config/vendor/repos.tsv"
		elif [ "$best" -lt $((now + 45 * 86400)) ]; then
			summary "- the $vendor repository key ($repo) expires on $(date -u -d "@$best" +%F); refresh config/vendor/keys once the vendor publishes the next one"
		fi
	done <"$vcfg/repos.tsv"
}

scan_cacert_age() {
	local d age
	d=$(cur_ver cacert)
	[ -n "$d" ] || return 0
	age=$(( ( $(date +%s) - $(date -d "$d" +%s 2>/dev/null || echo 0) ) / 86400 ))
	[ "$age" -gt 150 ] && finding "age:cacert" medium "the pinned CA bundle is $age days old" "cacert-$d.pem is older than 150 days; the CA store should follow Mozilla's changes"
	return 0
}

cmd_scan() {
	mkdir -p "$OUT"
	: > "$OUT/plan.tsv"
	: > "$OUT/findings.tsv"
	summary "### Upstream pins"
	summary "| component | pinned | latest upstream | proposed | status |"
	summary "|---|---|---|---|---|"
	secdb_load || { finding "secdb" medium "the Alpine security database could not be read" "advisory checks were skipped; version-based bumps still ran"; }
	local row
	while IFS= read -r row; do
		[ -n "$row" ] || continue
		local f=()
		IFS=$'\t' read -r -a f <<< "$row"
		[ ${#f[@]} -eq 13 ] || die "components.tsv: malformed row for ${f[0]:-?}"
		scan_component "${f[@]}"
	done < "$CFG/components.tsv"
	nix_prune
	scan_keys
	scan_vendor_keys
	scan_cacert_age
	echo ok > "$OUT/status"
	summary ""
	summary "plan: $(grep -c '^bump' "$OUT/plan.tsv") bump(s), findings: $(wc -l < "$OUT/findings.tsv")"
}

cmd_verify_pins() {
	local row f name cur sha t rc bad=0 pins=0
	PINNED_RECHECK=1
	mkdir -p "$OUT"
	[ -f "$OUT/findings.tsv" ] || : > "$OUT/findings.tsv"
	while IFS= read -r row; do
		[ -n "$row" ] || continue
		IFS=$'\t' read -r -a f <<< "$row"
		name=${f[0]}
		[ "${f[8]}" != none ] || continue
		cur=$(cur_ver "$name")
		sha=$(cur_sha "$name")
		t=-
		[ "$name" != expat ] || t=R_${cur//./_}
		FILE_SHA=""
		fetch_verify "$name" "$cur" "$t" - "${f[7]}" "${f[8]}" "${f[9]}" "${f[10]}" -
		rc=$?
		pins=$((pins + 1))
		if [ $rc != 0 ]; then
			log "FAIL $name $cur: download or signature check failed (rc=$rc)"
			finding "pinsig:$name" high "$name $cur: the pinned source does not verify against its upstream signature" "the pinned $name $cur could not be downloaded and verified against the pinned signing keys (rc=$rc); the pin may be wrong, the signature may have been withdrawn, or the key must be refreshed"
			bad=$((bad + 1))
		elif [ "$FILE_SHA" != "$sha" ]; then
			log "FAIL $name $cur: verified upstream file has sha256 $FILE_SHA but the pin says $sha"
			finding "pinsha:$name" high "$name $cur: pinned sha256 differs from the signed upstream file" "the signature-verified upstream $name $cur has sha256 $FILE_SHA, the repository pins $sha"
			bad=$((bad + 1))
		else
			log "ok   $name $cur signed by $SIGNER and equal to the pinned sha256"
		fi
	done < "$CFG/components.tsv"
	log "$pins signed pins checked, $bad failed"
	[ "$bad" = 0 ]
}

validate_plan() {
	local plan=$1 kind a b c d e f g h
	while IFS=$'\t' read -r kind a b c d e f g h; do
		case $kind in
		bump)
			[[ $a =~ $NAME_RE ]] && [[ $b =~ $VER_RE ]] && [[ $c =~ $VER_RE ]] && [[ $d =~ $SHA_RE ]] && [[ $e =~ ^https://[A-Za-z0-9._/+~%-]+$ ]] && [[ $f =~ ^(auto|review)$ ]] && [[ $g =~ $TEXT_RE ]] && [[ $h =~ $TEXT_RE ]] || return 1
			grep -q "^$a${TAB}" "$CFG/components.tsv" || return 1
			;;
		droppatch)
			[[ $a =~ ^openssl\+CVE-[0-9]{4}-[0-9]+$ ]] && [[ $b =~ $VER_RE ]] || return 1
			;;
		'') ;;
		*) return 1 ;;
		esac
	done < "$plan"
	return 0
}

bump_version_file() {
	local v n
	v=$(tr -d ' \r\n' < "$SRC/VERSION")
	[[ $v =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || return 1
	n=$(printf '%s' "$v" | awk -F. '{ printf "%d.%d.%d", $1, $2, $3 + 1 }')
	printf '%s\n' "$n" > "$SRC/VERSION"
	echo "$n"
}

store_sig() {
	local name=$1 old=$2 new=$3 sigt f
	mirrors_of "$name" sig | grep -qx repo || return 0
	sigt=$(awk -F'	' -v n="$name" '$1 == n { print $10 }' "$CFG/components.tsv")
	[ -n "$sigt" ] && [ "$sigt" != - ] || return 0
	mkdir -p "$CFG/sigs"
	f=$CFG/sigs/$(basename "$(tmpl "$sigt" "$new" -)")
	http -o "$f" "$(tmpl "$sigt" "$new" -)" 2>/dev/null || { rm -f "$f"; log "$name $new: could not store the detached signature"; return 0; }
	rm -f "$CFG/sigs/$(basename "$(tmpl "$sigt" "$old" -)")"
}

apply_one() {
	local name=$1 old=$2 new=$3 sha=$4 url=$5 oldsha tmp
	if [ "$name" = busybox ]; then
		[ "$(bb_ver)" = "$old" ] || return 1
		oldsha=$(bb_sha)
		sed -i "s/^BB_VER=\${BB_VER:-$old}\$/BB_VER=\${BB_VER:-$new}/; s/^BB_SHA256=\${BB_SHA256:-$oldsha}\$/BB_SHA256=\${BB_SHA256:-$sha}/" "$SRC/scripts/build-userland.sh"
		sed -i "s/^BB_VER=\${BB_VER:-$old}\$/BB_VER=\${BB_VER:-$new}/" "$SRC/scripts/gen-busybox-config.sh"
		sed -i "s/busybox=$old-r0/busybox=$new-r0/; s/busybox-binsh=$old-r0/busybox-binsh=$new-r0/; s/ssl_client=$old-r0/ssl_client=$new-r0/; s/busybox (= 1:$old-1)/busybox (= 1:$new-1)/" "$SRC/scripts/mkrootfs.sh"
		[ "$(bb_ver)" = "$new" ] && [ "$(bb_sha)" = "$sha" ] || return 1
		store_sig busybox "$old" "$new"
		return 0
	fi
	case $name in
	nixamd64 | nixarm64 | nixriscv64)
		case $(nix_pin NIX_VERSION) in "$old" | "$new") ;; *) return 1 ;; esac
		sed -i "s/^NIX_VERSION=.*/NIX_VERSION=$new/; s/^$(nix_var "$name")=.*/$(nix_var "$name")=$sha/" "$NIXPIN"
		[ "$(cur_ver "$name")" = "$new" ] && [ "$(cur_sha "$name")" = "$sha" ]
		return
		;;
	esac
	[ "$(cur_ver "$name")" = "$old" ] || return 1
	tmp=$(mktemp)
	awk -v n="$name" -v v="$new" -v s="$sha" -v u="$url" 'BEGIN { OFS = " " } $1 == n { $2 = v; $3 = s; $4 = u } { print }' "$SOURCES" > "$tmp" && cat "$tmp" > "$SOURCES"
	rm -f "$tmp"
	[ "$(cur_ver "$name")" = "$new" ] && [ "$(cur_sha "$name")" = "$sha" ]
}

cmd_apply() {
	local plan=${1:?plan} kind a b c d e f g h patchfile
	validate_plan "$plan" || die "the plan failed validation; refusing to apply it"
	while IFS=$'\t' read -r kind a b c d e f g h; do
		case $kind in
		bump) apply_one "$a" "$b" "$c" "$d" "$e" || die "could not apply $a $b -> $c" ;;
		droppatch)
			patchfile=$PATCHES/$(basename "$(awk -v n="$a" '$1 == n { print $4 }' "$SOURCES")")
			awk -v n="$a" '$1 != n' "$SOURCES" > "$SOURCES.new" && cat "$SOURCES.new" > "$SOURCES"
			rm -f "$SOURCES.new" "$patchfile"
			;;
		esac
	done < "$plan"
	nix_consistent "$plan" || die "a Nix bump must update the tarball of every architecture together; refusing a partial bump"
	return 0
}

nix_prune() {
	nix_consistent "$OUT/plan.tsv" && return 0
	grep -vE "^bump${TAB}nix(amd64|arm64|riscv64)${TAB}" "$OUT/plan.tsv" > "$OUT/plan.tsv.new"
	mv "$OUT/plan.tsv.new" "$OUT/plan.tsv"
	finding "nix:partial" medium "Nix: not every architecture's tarball could be verified" "a newer Nix was verified for some architectures only; the pin in config/nix.env moves only when the x86_64, aarch64 and riscv64 tarballs all verify against the cache.nixos.org signature"
	summary "- Nix: bump held back until every architecture verifies"
}

nix_consistent() {
	local n
	grep -qE "^bump${TAB}nix(amd64|arm64|riscv64)${TAB}" "$1" || return 0
	for n in nixamd64 nixarm64 nixriscv64; do
		grep -qE "^bump${TAB}$n${TAB}" "$1" || return 1
	done
	return 0
}

govuln_json() {
	"$GOVULN" -format json ./... 2> /dev/null | jq -c 'select(.finding != null) | .finding | select((.trace[0].function // "") != "") | {osv, module: .trace[0].module, fixed: (.fixed_version // "")}' | sort -u
}

gomod_one() {
	local mod=$1 d=$SRC/src/$1 before after m fx osv gover cnt
	[ -f "$d/go.mod" ] || return 0
	cd "$d" || return 1
	cp go.mod "$WORK/$mod.go.mod"
	cp go.sum "$WORK/$mod.go.sum" 2> /dev/null || : > "$WORK/$mod.go.sum"
	before=$(govuln_json)
	summary "- $mod: $(printf '%s' "$before" | grep -c . || true) reachable vulnerabilities before bumping"
	go get -u=patch ./... > "$WORK/$mod.get.log" 2>&1 || { finding "gomod:$mod:get" medium "$mod: go get -u=patch failed" "$(tail -n 5 "$WORK/$mod.get.log")"; cp "$WORK/$mod.go.mod" go.mod; cp "$WORK/$mod.go.sum" go.sum; return 0; }
	while IFS=$'\t' read -r m fx; do
		[ -n "$m" ] && [ -n "$fx" ] || continue
		if [ "$m" = stdlib ]; then
			gover="go${fx#v}"
			[[ $gover =~ ^go[0-9]+\.[0-9]+(\.[0-9]+)?$ ]] && go mod edit -toolchain="$gover"
		elif [[ $m =~ ^[A-Za-z0-9._~/-]+$ ]] && [[ $fx =~ ^v[0-9A-Za-z.+-]+$ ]]; then
			go get "$m@$fx" >> "$WORK/$mod.get.log" 2>&1
		fi
	done < <(printf '%s\n' "$before" | jq -r '[.module, .fixed] | @tsv')
	go mod tidy >> "$WORK/$mod.get.log" 2>&1 || { finding "gomod:$mod:tidy" medium "$mod: go mod tidy failed after the bump" "$(tail -n 5 "$WORK/$mod.get.log")"; cp "$WORK/$mod.go.mod" go.mod; cp "$WORK/$mod.go.sum" go.sum; return 0; }
	if cmp -s go.mod "$WORK/$mod.go.mod" && cmp -s go.sum "$WORK/$mod.go.sum"; then
		summary "  - $mod: dependencies already current"
	else
		if go build ./... > "$WORK/$mod.test.log" 2>&1 && go vet ./... >> "$WORK/$mod.test.log" 2>&1 && go test -count=1 -timeout 20m ./... >> "$WORK/$mod.test.log" 2>&1; then
			mkdir -p "$OUT/gomod/$mod"
			cp go.mod go.sum "$OUT/gomod/$mod/"
			printf 'gomod\t%s\n' "$mod" >> "$OUT/gomod/plan.tsv"
			summary "  - $mod: go.mod and go.sum bumped, build, vet and tests pass"
		else
			finding "gomod:$mod:test" high "$mod: the Go module bump fails build or tests" "$(tail -n 8 "$WORK/$mod.test.log" | tr '\n' ' ')"
			cp "$WORK/$mod.go.mod" go.mod
			cp "$WORK/$mod.go.sum" go.sum
			summary "  - $mod: bump rejected, build or tests fail"
		fi
	fi
	after=$(govuln_json)
	cnt=$(printf '%s' "$after" | grep -c . || true)
	if [ "$cnt" -gt 0 ]; then
		finding "govuln:$mod" high "$mod: $cnt reachable Go vulnerabilities remain" "$(printf '%s' "$after" | jq -r '"\(.osv) in \(.module) fixed in \(.fixed // "no fixed version")"' | tr '\n' ';')"
	fi
	cp "$WORK/$mod.go.mod" go.mod
	cp "$WORK/$mod.go.sum" go.sum
	cd "$SRC" || return 1
}

cmd_gomod() {
	mkdir -p "$OUT/gomod"
	[ -f "$OUT/findings.tsv" ] || : > "$OUT/findings.tsv"
	: > "$OUT/gomod/plan.tsv"
	command -v go > /dev/null || die "go is not installed"
	GOVULN=${GOVULN:-$(command -v govulncheck || true)}
	[ -n "$GOVULN" ] || die "govulncheck is not installed"
	summary "### Go modules"
	local m
	for m in kpkg kwick-agents; do gomod_one "$m"; done
	echo ok > "$OUT/status"
}

cmd_catalog() {
	local cat=$SRC/desktop/agents/rootfs/usr/lib/kwick/agents/catalog.json
	[ -f "$cat" ] || return 0
	mkdir -p "$OUT"
	[ -f "$OUT/findings.tsv" ] || : > "$OUT/findings.tsv"
	summary "### Agent and inference pins (report only: vendor binaries carry no PGP signature, so nothing is bumped automatically)"
	local name ver source repo n body hits tag latest
	while IFS=$'\t' read -r name ver source; do
		[[ $source =~ ^https://github\.com/([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)$ ]] || continue
		repo=${BASH_REMATCH[1]}
		hits=""
		for tag in "v$ver" "$ver"; do
			body=$(jq -nc --arg v "$tag" --arg r "https://github.com/$repo" '{version: $v, package: {name: $r, ecosystem: "GIT"}}')
			n=$(curl -fsS --max-time 60 -H 'content-type: application/json' -d "$body" https://api.osv.dev/v1/query 2> /dev/null | jq -r '[.vulns[]?.id] | join(" ")' 2> /dev/null)
			[ -z "$n" ] || { hits=$n; break; }
		done
		if [ -n "$hits" ] && [ -f "$CFG/osv-accepted.tsv" ]; then
			hits=$(for id in $hits; do awk -F'	' -v l="$name" -v i="$id" -v d="$(date -u +%F)" '$1 == l && $3 == i && $4 >= d { f = 1 } END { exit !f }' "$CFG/osv-accepted.tsv" || printf '%s ' "$id"; done)
			hits=${hits% }
		fi
		latest=$(git ls-remote --tags --refs "https://github.com/$repo.git" 2> /dev/null | awk '{ sub("refs/tags/", "", $2); print $2 }' | grep -E '^v?[0-9]+(\.[0-9]+)+$' | sed 's/^v//' | sort -V | tail -n 1)
		summary "- $name $ver (upstream tag latest: ${latest:-unknown})${hits:+ OSV: $hits}"
		[ -z "$hits" ] || finding "osv:agent:$name" high "$name $ver has OSV advisories" "OSV lists $hits for $repo at $ver; the catalog pin is vendor-verified by hand: check the vendor's fixed release, verify its published checksum and re-pin config in desktop/agents/rootfs/usr/lib/kwick/agents/catalog.json"
	done < <(jq -r '.entries[] | [.name, .version, .source] | @tsv' "$cat")
}

cmd_locks() {
	local osv=${OSV_SCANNER:-$(command -v osv-scanner || true)} locks=$SRC/desktop/agents/rootfs/usr/lib/kwick/agents/locks l name n
	[ -n "$osv" ] || { log "osv-scanner not installed, skipping lockfile scan"; return 0; }
	mkdir -p "$OUT"
	[ -f "$OUT/findings.tsv" ] || : > "$OUT/findings.tsv"
	summary "### Agent lockfiles (OSV)"
	local today acc rows n accepted
	today=$(date -u +%F)
	for l in "requirements.txt:$locks/aider/requirements.txt" "$locks/openclaw/package-lock.json"; do
		f=${l#requirements.txt:}
		name=${f#"$SRC"/}
		[ -f "$f" ] || continue
		"$osv" scan source --format json -L "$l" > "$WORK/osv.json" 2> /dev/null
		case $? in
		0) summary "- $name: no known vulnerabilities" ;;
		1)
			acc=$(awk -F'\t' -v l="$(basename "$(dirname "$f")")" -v d="$today" '$1 == l && $4 >= d { print $2 "@" $3 }' "$CFG/osv-accepted.tsv" 2> /dev/null | jq -R . | jq -sc .)
			[ -n "$acc" ] || acc='[]'
			rows=$(jq -r --argjson acc "$acc" '.results[].packages[] | select((.groups // []) | length > 0) | . as $p | [$p.vulnerabilities[] | ([.id] + (.aliases // [])) | any(.[]; . as $i | $acc | index($p.package.name + "@" + $i) != null)] as $ok | "\(if all($ok[]; .) then "accepted" else "open" end)\t\($p.package.name) \($p.package.version)"' "$WORK/osv.json" | sort -u)
			n=$(printf '%s\n' "$rows" | awk -F'\t' '$1 == "open" { printf "%s%s", sep, $2; sep = ", " }')
			accepted=$(printf '%s\n' "$rows" | awk -F'\t' '$1 == "accepted" { printf "%s%s", sep, $2; sep = ", " }')
			[ -z "$accepted" ] || summary "- $name: accepted until expiry, upstream ships no fix (config/secwatch/osv-accepted.tsv): $accepted"
			if [ -z "$n" ]; then
				summary "- $name: no unaccepted vulnerabilities"
			else
				summary "- $name: advisories for $n"
				finding "osv:lock:$(basename "$(dirname "$f")")" high "$(basename "$(dirname "$f")") lockfile has known vulnerabilities" "OSV flags: $n. Refresh the lockfile (desktop/agents/rootfs/usr/lib/kwick/agents/locks)"
			fi
			;;
		*) summary "- $name: osv-scanner could not run" ;;
		esac
	done
}

cmd_list() { cut -f1 "$CFG/components.tsv"; }

case ${1:-} in
scan) cmd_scan ;;
gomod) cmd_gomod ;;
catalog) cmd_catalog ;;
locks) cmd_locks ;;
apply) shift; cmd_apply "$@" ;;
verify-pins) cmd_verify_pins ;;
validate) validate_plan "${2:?plan}" ;;
bump-version) bump_version_file ;;
list) cmd_list ;;
*) echo "usage: secwatch.sh scan|gomod|catalog|locks|apply PLAN|verify-pins|validate PLAN|bump-version|list" >&2; exit 2 ;;
esac
