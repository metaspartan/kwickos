#!/bin/bash
set -euo pipefail
DEVKEY=0
if [ "${1:-}" = --dev-key ]; then DEVKEY=1; shift; fi
SUITE=${1:-stable}; OUT=${OUT:-/out}; R="$OUT/repo"
cd "$R"
export GNUPGHOME=$(mktemp -d)
if [ -n "${KWICK_SIGNING_KEY:-}" ]; then
  bash /src/scripts/gpgimport.sh
elif [ "${CI:-}" = true ] || [ -n "${GITHUB_ACTIONS:-}" ]; then
  echo "mkrepo: KWICK_SIGNING_KEY is empty; CI repositories are only signed with the archive key" >&2
  exit 1
elif [ "$DEVKEY" = 1 ]; then
  echo "mkrepo: signing with a throwaway dev key (--dev-key); clients need this repo's kwickos-archive-keyring.asc" >&2
  gpg --batch --passphrase-fd 3 --pinentry-mode loopback --quick-gen-key "KwickOS dev archive key <dev@kwickos.org>" ed25519 sign 1y 3< <(printf '') 2>/dev/null
else
  echo "mkrepo: KWICK_SIGNING_KEY is empty; pass --dev-key to sign with a throwaway dev key" >&2
  exit 1
fi
KEYID=$(gpg --batch --list-secret-keys --with-colons | awk -F: '/^sec/{print $5; exit}')
gpg --batch --armor --export "$KEYID" > kwickos-archive-keyring.asc
for arch in amd64 arm64 riscv64; do
  d="dists/$SUITE/main/binary-$arch"; mkdir -p "$d"
  dpkg-scanpackages --arch "$arch" --multiversion pool /dev/null 2>/dev/null > "$d/Packages"
  gzip -9nk -f "$d/Packages"; xz -9k -f "$d/Packages"
done
PQSIGN=0
if [ -n "${KWICK_PQ_SIGNING_KEY:-}" ] || { [ "$DEVKEY" = 1 ] && [ "${CI:-}" != true ] && [ -z "${GITHUB_ACTIONS:-}" ]; }; then PQSIGN=1; fi
{
  echo "Origin: KwickOS"; echo "Label: KwickOS"; echo "Suite: $SUITE"; echo "Codename: $SUITE"
  echo "Date: $(date -Ru)"; echo "Architectures: amd64 arm64 riscv64"; echo "Components: main"
  echo "Acquire-By-Hash: no"
  if [ "$PQSIGN" = 1 ]; then echo "Kwick-PQ-Signature: ML-DSA-65 InRelease.mldsa"; fi
  echo "SHA256:"
  (cd "dists/$SUITE" && find main -type f | sort | while read -r f; do
     printf ' %s %16d %s\n' "$(sha256sum "$f" | cut -d' ' -f1)" "$(stat -c %s "$f")" "$f"; done)
} > "dists/$SUITE/Release"
gpg --batch --yes --local-user "$KEYID" --pinentry-mode loopback --passphrase-fd 3 --clearsign -o "dists/$SUITE/InRelease" "dists/$SUITE/Release" 3< <(printf '%s' "${KWICK_SIGNING_PASSPHRASE:-}")
gpg --batch --yes --local-user "$KEYID" --pinentry-mode loopback --passphrase-fd 3 -abs -o "dists/$SUITE/Release.gpg" "dists/$SUITE/Release" 3< <(printf '%s' "${KWICK_SIGNING_PASSPHRASE:-}")
rm -rf "$GNUPGHOME"
PQPUB=${KWICK_PQ_PUBLIC_KEY:-/src/keys/kwickos-archive-pq.pub}
PQDIR=$(mktemp -d)
if [ -z "${KWICK_PQ_SIGNING_KEY:-}" ] && [ "$DEVKEY" = 1 ] && [ "${CI:-}" != true ] && [ -z "${GITHUB_ACTIONS:-}" ]; then
  echo "mkrepo: signing InRelease with a throwaway ML-DSA-65 dev key (--dev-key); clients need this repo's kwickos-archive-pq.pub" >&2
  PQGEN=1
fi
if [ -n "${KWICK_PQ_SIGNING_KEY:-}" ] || [ "${PQGEN:-0}" = 1 ]; then
  (cd /src/tools/kwick-pqsign && GOTOOLCHAIN=${GOTOOLCHAIN:-auto} CGO_ENABLED=0 go build -trimpath -buildvcs=false -o "$PQDIR/kwick-pqsign" .)
  if [ "${PQGEN:-0}" = 1 ]; then
    "$PQDIR/kwick-pqsign" keygen "$PQDIR/key" >/dev/null
    KWICK_PQ_SIGNING_KEY=$(cat "$PQDIR/key/kwickos-archive-pq.seed")
    PQPUB=/dev/null
  fi
  export KWICK_PQ_SIGNING_KEY
  "$PQDIR/kwick-pqsign" pub > kwickos-archive-pq.pub
  if [ -f "$PQPUB" ] && ! cmp -s kwickos-archive-pq.pub "$PQPUB"; then
    echo "mkrepo: KWICK_PQ_SIGNING_KEY does not match $PQPUB" >&2
    rm -rf "$PQDIR"; exit 1
  fi
  "$PQDIR/kwick-pqsign" sign "dists/$SUITE/InRelease" "dists/$SUITE/InRelease.mldsa"
  "$PQDIR/kwick-pqsign" verify kwickos-archive-pq.pub "dists/$SUITE/InRelease" "dists/$SUITE/InRelease.mldsa"
  unset KWICK_PQ_SIGNING_KEY
elif [ -f "$PQPUB" ]; then
  echo "mkrepo: $PQPUB ships to clients, so InRelease must carry an ML-DSA signature, but KWICK_PQ_SIGNING_KEY is empty" >&2
  rm -rf "$PQDIR"; exit 1
else
  rm -f "dists/$SUITE/InRelease.mldsa" kwickos-archive-pq.pub
fi
rm -rf "$PQDIR"
echo "repo ready: $R (key $KEYID)"
