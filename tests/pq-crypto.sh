#!/bin/bash
set -uo pipefail
if [ "${1:-}" != --inside ]; then
  ROOT=$(cd "$(dirname "$0")/.." && pwd)
  LEAN=${LEAN_DEBS:-}
  args=(--rm --cpus "${CPUS:-6}" -v "$ROOT:/repo:ro")
  [ -n "$LEAN" ] && args+=(-v "$LEAN:/lean:ro")
  exec docker run "${args[@]}" debian:trixie nice -n 19 bash /repo/tests/pq-crypto.sh --inside
fi

export DEBIAN_FRONTEND=noninteractive
PASS=0; FAIL=0
ok() { echo "PASS: $*"; PASS=$((PASS + 1)); }
bad() { echo "FAIL: $*"; FAIL=$((FAIL + 1)); }
check() { local what=$1; shift; if "$@" >/dev/null 2>&1; then ok "$what"; else bad "$what"; fi; }
R=/repo/rootfs

apt-get update -qq >/dev/null
apt-get install -y -qq --no-install-recommends openssh-server openssh-client openssl python3 curl ca-certificates procps >/dev/null 2>&1 || { echo "apt failed"; exit 1; }
echo "Debian: $(ssh -V 2>&1), $(openssl version)"

install -Dm644 "$R/etc/ssh/sshd_config.d/40-kwick-pq.conf" /etc/ssh/sshd_config.d/40-kwick-pq.conf
install -Dm644 "$R/etc/ssh/ssh_config.d/40-kwick-pq.conf" /etc/ssh/ssh_config.d/40-kwick-pq.conf
install -Dm644 "$R/usr/share/kwick/ssh/kex-compat.conf" /usr/share/kwick/ssh/kex-compat.conf
install -Dm644 "$R/etc/ssl/openssl.cnf.d/kwick-pq.cnf" /etc/ssl/openssl.cnf.d/kwick-pq.cnf
install -Dm755 "$R/usr/lib/kwick/openssl-pq" /usr/lib/kwick/openssl-pq

echo "== SSH (Debian OpenSSH)"
mkdir -p /run/sshd; ssh-keygen -A >/dev/null
check "sshd -t accepts the drop-in" sshd -t
[ "$(sshd -T | awk 'tolower($1)=="kexalgorithms"{print $2}')" = mlkem768x25519-sha256,sntrup761x25519-sha512,sntrup761x25519-sha512@openssh.com ] && ok "sshd offers only hybrid PQ KEX" || bad "sshd kexalgorithms: $(sshd -T | grep ^kexalgorithms)"
[ "$(ssh -G example.org | awk 'tolower($1)=="kexalgorithms"{print $2}')" = mlkem768x25519-sha256,sntrup761x25519-sha512,sntrup761x25519-sha512@openssh.com ] && ok "ssh client offers only hybrid PQ KEX" || bad "ssh kexalgorithms: $(ssh -G example.org | grep ^kexalgorithms)"
ssh_kex() {
  timeout 10 ssh -vv -p "$1" -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null "${@:2}" nobody@127.0.0.1 true 2>&1 | tr -d '\r' | sed -n 's/^debug1: kex: algorithm: //p' | head -1
}
ssh_err() {
  timeout 10 ssh -p "$1" -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null "${@:2}" nobody@127.0.0.1 true 2>&1 | tail -1
}
/usr/sbin/sshd -p 2222
sleep 1
k=$(ssh_kex 2222); [ "$k" = mlkem768x25519-sha256 ] && ok "Debian ssh -> Debian sshd negotiates $k" || bad "negotiated '$k'"
k=$(ssh_kex 2222 -o KexAlgorithms=sntrup761x25519-sha512); [ "$k" = sntrup761x25519-sha512 ] && ok "sntrup761x25519-sha512 still accepted" || bad "sntrup: '$k'"
e=$(ssh_err 2222 -o KexAlgorithms=curve25519-sha256); case "$e" in *"no matching key exchange"*) ok "classical-only client refused: $e" ;; *) bad "classical client: $e" ;; esac
ln -s /usr/share/kwick/ssh/kex-compat.conf /etc/ssh/sshd_config.d/39-kwick-kex-compat.conf
pkill -f 'sshd -p 2222'; sleep 0.5; /usr/sbin/sshd -p 2222; sleep 1
k=$(ssh_kex 2222 -o KexAlgorithms=curve25519-sha256); [ "$k" = curve25519-sha256 ] && ok "compat toggle lets classical clients in" || bad "compat: '$k'"
k=$(ssh_kex 2222); [ "$k" = mlkem768x25519-sha256 ] && ok "compat toggle still prefers mlkem768x25519-sha256" || bad "compat pref: '$k'"
rm /etc/ssh/sshd_config.d/39-kwick-kex-compat.conf
pkill -f 'sshd -p 2222'; sleep 0.5

echo "== TLS (Debian OpenSSL $(openssl version | cut -d' ' -f2))"
cd /tmp
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -subj /CN=localhost -addext subjectAltName=DNS:localhost -days 2 -keyout k.pem -out c.pem >/dev/null 2>&1
cp c.pem /usr/local/share/ca-certificates/pq-test.crt; update-ca-certificates >/dev/null 2>&1
CNF=/etc/ssl/openssl.cnf
cp $CNF /tmp/openssl.cnf.orig
/usr/lib/kwick/openssl-pq
grep -qxF ".include /etc/ssl/openssl.cnf.d/kwick-pq.cnf" $CNF && ok "hook wired the drop-in into openssl.cnf" || bad "hook did not wire"
/usr/lib/kwick/openssl-pq
[ "$(grep -c 'kwick-pq.cnf' $CNF)" = 1 ] && ok "hook is idempotent" || bad "hook duplicated the include"
check "openssl accepts the wired config" openssl list -providers
srv() { pkill -f 's_server' 2>/dev/null; sleep 0.3; openssl s_server -quiet -accept 4433 -cert /tmp/c.pem -key /tmp/k.pem -www "$@" >/dev/null 2>&1 & sleep 1; }
grp() { echo | timeout 5 openssl s_client -connect localhost:4433 -servername localhost "$@" 2>/dev/null | sed -n 's/^Negotiated TLS1.3 group: //p'; }
srv
g=$(grp); [ "$g" = X25519MLKEM768 ] && ok "openssl s_client <-> s_server negotiate $g" || bad "negotiated '$g'"
sed 's/?\*X25519MLKEM768:?SecP256r1MLKEM768/?*SecP256r1MLKEM768:?X25519MLKEM768/' /etc/ssl/openssl.cnf.d/kwick-pq.cnf > /tmp/probe.cnf
cp /etc/ssl/openssl.cnf.d/kwick-pq.cnf /tmp/kwick-pq.cnf.keep; cp /tmp/probe.cnf /etc/ssl/openssl.cnf.d/kwick-pq.cnf
srv -groups SecP256r1MLKEM768:X25519MLKEM768:X25519
g=$(grp); [ "$g" = SecP256r1MLKEM768 ] && ok "the drop-in is really applied (probe group order honoured: $g)" || bad "drop-in not applied: '$g'"
cp /tmp/kwick-pq.cnf.keep /etc/ssl/openssl.cnf.d/kwick-pq.cnf
srv -groups X25519MLKEM768
check "curl (Debian, OpenSSL) handshakes with a ML-KEM-only server" curl -fsS -o /dev/null https://localhost:4433/
check "python3 ssl (Debian) handshakes with a ML-KEM-only server" python3 -c 'import ssl,urllib.request; urllib.request.urlopen("https://localhost:4433/", context=ssl.create_default_context()).read()'
g=$(grp -groups X25519); [ "$g" != X25519MLKEM768 ] && [ "$g" != X25519 ] && ok "a classical-only client cannot reach a ML-KEM-only server (sanity)" || bad "sanity: '$g'"
mv /etc/ssl/openssl.cnf.d/kwick-pq.cnf /tmp/kwick-pq.cnf.off
check "openssl still works with the include target missing (config_diagnostics=1)" openssl s_client -connect localhost:4433 -servername localhost </dev/null
/usr/lib/kwick/openssl-pq
grep -q 'kwick-pq.cnf' $CNF && bad "hook did not unwire after the drop-in was removed" || ok "removing the drop-in unwires it"
cmp -s $CNF /tmp/openssl.cnf.orig && ok "unwired openssl.cnf is byte-identical to Debian's" || bad "openssl.cnf differs after unwiring"
mv /tmp/kwick-pq.cnf.off /etc/ssl/openssl.cnf.d/kwick-pq.cnf
/usr/lib/kwick/openssl-pq

if [ -d /lean ]; then
  echo "== lean musl builds"
  dpkg -i /lean/kwick-musl_*.deb >/dev/null 2>&1 || bad "kwick-musl install"
  apt-get remove -y -qq openssh-server >/dev/null 2>&1
  dpkg -i --force-confold /lean/kwick-openssh-server_*.deb >/dev/null 2>&1 || dpkg --configure -a >/dev/null 2>&1
  printf 'Include /etc/ssh/sshd_config.d/*.conf\n\nKbdInteractiveAuthentication no\nX11Forwarding no\nPrintMotd no\nAcceptEnv LANG LC_*\nSubsystem sftp /usr/lib/openssh/sftp-server\n' > /etc/ssh/sshd_config
  install -Dm644 "$R/etc/ssh/sshd_config.d/40-kwick-pq.conf" /etc/ssh/sshd_config.d/40-kwick-pq.conf
  if [ -x /usr/sbin/sshd ] && /usr/sbin/sshd -V 2>&1 | grep -q OpenSSH_10.6; then
    echo "lean: $(/usr/sbin/sshd -V 2>&1 | head -1)"
    mkdir -p /run/sshd
    check "lean sshd -t accepts the drop-in (with the wired openssl.cnf)" /usr/sbin/sshd -t
    [ "$(/usr/sbin/sshd -T | awk 'tolower($1)=="kexalgorithms"{print $2}')" = mlkem768x25519-sha256,sntrup761x25519-sha512,sntrup761x25519-sha512@openssh.com ] && ok "lean sshd offers only hybrid PQ KEX" || bad "lean sshd -T: $(/usr/sbin/sshd -T 2>&1 | grep -iE '^kexalgorithms|error|fatal|unsupported|bad' | head -3)"
    /usr/sbin/sshd -p 2223; sleep 1
    k=$(ssh_kex 2223); [ "$k" = mlkem768x25519-sha256 ] && ok "Debian ssh -> lean sshd 10.6p2 negotiates $k" || bad "lean negotiated '$k'"
    e=$(ssh_err 2223 -o KexAlgorithms=curve25519-sha256); case "$e" in *"no matching key exchange"*) ok "lean sshd refuses classical-only clients" ;; *) bad "lean classical: $e" ;; esac
    pkill -f 'sshd -p 2223'
  else
    bad "lean sshd not installed"
  fi
  dpkg -i /lean/kwick-curl_*.deb >/dev/null 2>&1
  LC=/usr/bin/curl
  if $LC -V 2>/dev/null | grep -q mbedTLS; then
    echo "lean: $($LC -V | head -1)"
    srv -groups X25519MLKEM768:X25519
    check "lean curl (mbedTLS) still works against a hybrid-preferring server" $LC -fsS -o /dev/null https://localhost:4433/
    srv -groups X25519MLKEM768
    if $LC -fsS -o /dev/null https://localhost:4433/ 2>/dev/null; then ok "lean curl negotiates ML-KEM"; else echo "INFO: lean curl (mbedTLS $($LC -V | grep -o 'mbedTLS/[0-9.]*')) cannot negotiate X25519MLKEM768 (expected: mbedTLS has no ML-KEM)"; fi
  fi
  dpkg -i /lean/kwick-ca-bundle_*.deb >/dev/null 2>&1
  LP=/opt/leanpy; mkdir -p $LP; dpkg-deb -x /lean/kwick-python3_*.deb $LP 2>/dev/null
  PY=$(ls $LP/usr/bin/python3.* 2>/dev/null | head -1)
  if [ -n "$PY" ] && PYTHONHOME=$LP/usr "$PY" -c 'import ssl; print(ssl.OPENSSL_VERSION)' 2>/dev/null | grep -q '3\.5'; then
    echo "lean: python3 $(PYTHONHOME=$LP/usr "$PY" -c 'import ssl,sys; print(sys.version.split()[0], ssl.OPENSSL_VERSION)')"
    check "lean python3 (static OpenSSL 3.5.9) handshakes with a ML-KEM-only server" env PYTHONHOME=$LP/usr "$PY" -c 'import ssl,urllib.request; c=ssl.create_default_context(cafile="/tmp/c.pem"); urllib.request.urlopen("https://localhost:4433/", context=c).read()'
  fi
  if dpkg -i /lean/kwick-nginx_*.deb >/dev/null 2>&1 && [ -x /usr/sbin/nginx ]; then
    pkill -f s_server
    printf 'events {}\nhttp { server { listen 8443 ssl; ssl_certificate /tmp/c.pem; ssl_certificate_key /tmp/k.pem; location / { return 200 "ok\\n"; } } }\n' > /tmp/ng.conf
    mkdir -p /var/log/nginx /var/lib/nginx
    if /usr/sbin/nginx -c /tmp/ng.conf -t >/dev/null 2>&1; then
      echo "INFO: lean nginx starts with this /etc/ssl/openssl.cnf"
    else
      echo "INFO: lean nginx (LibreSSL, openssldir=/etc/ssl) refuses Debian's /etc/ssl/openssl.cnf: $(/usr/sbin/nginx -c /tmp/ng.conf -t 2>&1 | grep -oE 'unknown module name|module=[a-z_]+' | sort -u | tr '\n' ' '); measuring with it moved aside"
      mv /etc/ssl/openssl.cnf /tmp/openssl.cnf.aside
    fi
    /usr/sbin/nginx -c /tmp/ng.conf -g 'daemon on;' 2>/dev/null; sleep 1
    g=$(echo | timeout 5 openssl s_client -connect localhost:8443 -servername localhost 2>/dev/null | sed -n 's/^Negotiated TLS1.3 group: //p')
    [ "$g" = X25519MLKEM768 ] && ok "lean nginx (LibreSSL 4.4) negotiates $g with OpenSSL clients" || bad "lean nginx negotiated '$g'"
    /usr/sbin/nginx -c /tmp/ng.conf -s stop 2>/dev/null
    [ -f /tmp/openssl.cnf.aside ] && mv /tmp/openssl.cnf.aside /etc/ssl/openssl.cnf
  fi
fi
pkill -f s_server 2>/dev/null
echo "== $PASS passed, $FAIL failed"
[ "$FAIL" = 0 ]
