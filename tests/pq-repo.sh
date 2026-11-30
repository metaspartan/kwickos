#!/bin/bash
set -uo pipefail
if [ "${1:-}" != --inside ]; then
  ROOT=$(cd "$(dirname "$0")/.." && pwd)
  exec docker run --rm --cpus "${CPUS:-6}" -e GOTOOLCHAIN=auto -v "$ROOT:/src:ro" golang:1.27 nice -n 19 bash /src/tests/pq-repo.sh --inside
fi
PASS=0; FAIL=0
ok() { echo "PASS: $*"; PASS=$((PASS + 1)); }
bad() { echo "FAIL: $*"; FAIL=$((FAIL + 1)); }
apt-get update -qq >/dev/null && apt-get install -y -qq --no-install-recommends gnupg dpkg-dev xz-utils busybox >/dev/null 2>&1 || { echo "apt failed"; exit 1; }
export OUT=/tmp/out GOFLAGS=-mod=mod
mkdir -p $OUT/repo/pool/main
(cd /src/src/kpkg && CGO_ENABLED=0 go build -buildvcs=false -o /tmp/kpkg .) || { echo "kpkg build failed"; exit 1; }
KWICK_PQ_PUBLIC_KEY=/nonexistent bash /src/scripts/mkrepo.sh --dev-key stable >/tmp/mkrepo.log 2>&1 || { cat /tmp/mkrepo.log; exit 1; }
R=$OUT/repo
[ -s $R/dists/stable/InRelease.mldsa ] && ok "mkrepo --dev-key wrote InRelease.mldsa" || bad "no InRelease.mldsa"
grep -q "^Kwick-PQ-Signature: ML-DSA-65" $R/dists/stable/InRelease && ok "the OpenPGP-signed Release declares the ML-DSA signature" || bad "Release does not declare Kwick-PQ-Signature"
grep -q '^Algorithm: ML-DSA-65$' $R/kwickos-archive-pq.pub && ok "mkrepo published kwickos-archive-pq.pub" || bad "no public key"

busybox httpd -p 127.0.0.1:8088 -h $R
T=/tmp/root
mkdir -p $T/etc/apt/sources.list.d $T/usr/share/keyrings $T/var/lib/dpkg $T/var/lib/apt/lists
touch $T/var/lib/dpkg/status
cp $R/kwickos-archive-keyring.asc $T/usr/share/keyrings/
printf 'Types: deb\nURIs: http://127.0.0.1:8088\nSuites: stable\nComponents: main\nSigned-By: /usr/share/keyrings/kwickos-archive-keyring.asc\n' > $T/etc/apt/sources.list.d/kwickos.sources
up() { KPKG_ROOT=$T KPKG_NO_INVOKE=1 /tmp/kpkg update >/tmp/up.log 2>&1; }
up && ok "OpenPGP-only client (no PQ key yet) updates" || { bad "plain update"; cat /tmp/up.log; }
cp $R/kwickos-archive-pq.pub $T/usr/share/keyrings/
up && ok "client with the ML-DSA key verifies the hybrid signature" || { bad "hybrid update"; cat /tmp/up.log; }
mv $R/dists/stable/InRelease.mldsa /tmp/sig
up && bad "update succeeded with InRelease.mldsa stripped" || ok "stripped ML-DSA signature refused: $(grep -o 'not signed with its post-quantum.*' /tmp/up.log | cut -c1-110)"
cp /tmp/sig $R/dists/stable/InRelease.mldsa
sed -i 's/^Signature: \(.\{20\}\)./Signature: \1A/' $R/dists/stable/InRelease.mldsa
cmp -s /tmp/sig $R/dists/stable/InRelease.mldsa && sed -i 's/^Signature: \(.\{20\}\)./Signature: \1B/' $R/dists/stable/InRelease.mldsa
up && bad "corrupted ML-DSA signature accepted" || ok "corrupted ML-DSA signature refused: $(grep -o 'BADSIG.*' /tmp/up.log | head -1)"
cp /tmp/sig $R/dists/stable/InRelease.mldsa
up && ok "restored signature verifies again" || bad "restore"
rm $T/usr/share/keyrings/kwickos-archive-pq.pub
up && bad "pinned repo updated after the PQ key was removed" || ok "pin survives key removal (fail closed)"
echo "== $PASS passed, $FAIL failed"
[ "$FAIL" = 0 ]
