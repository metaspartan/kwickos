#!/bin/bash
set -euo pipefail
HERE=$(cd "$(dirname "$0")/.." && pwd)
NET=kwick-capture-uploads
IMAGE=${CAPTURE_BUILD_IMAGE:-debian:trixie}
RCLONE=${CAPTURE_RCLONE_IMAGE:-rclone/rclone:1.69}
USER_NAME=kc
PASS=$(head -c 12 /dev/urandom | od -An -tx1 | tr -d ' \n')
KEY=capture$(head -c 4 /dev/urandom | od -An -tx1 | tr -d ' \n')
SECRET=$(head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n')
cleanup() {
  docker rm -f capture-up-files capture-up-s3 capture-up-build >/dev/null 2>&1 || true
  docker network rm "$NET" >/dev/null 2>&1 || true
}
trap cleanup EXIT
cleanup
docker network create "$NET" >/dev/null
docker run -d --name capture-up-files --network "$NET" --cpus 1 --entrypoint sh "$RCLONE" -c \
  "mkdir -p /data; (rclone serve webdav /data --addr :8080 --user $USER_NAME --pass $PASS &); (rclone serve sftp /data --addr :2022 --user $USER_NAME --pass $PASS &); rclone serve ftp /data --addr :2121 --user $USER_NAME --pass $PASS --passive-port 30000-30020" >/dev/null
docker run -d --name capture-up-s3 --network "$NET" --cpus 1 --entrypoint sh "$RCLONE" -c \
  "mkdir -p /data/shots; rclone serve s3 /data --addr :9000 --auth-key $KEY,$SECRET" >/dev/null
docker run --name capture-up-build --network "$NET" --cpus 6 -v "$HERE/src/kwick-capture:/src:ro" \
  -e KC_S3_ENDPOINT=http://capture-up-s3:9000 -e KC_S3_BUCKET=shots -e KC_S3_ACCESS="$KEY" -e KC_S3_SECRET="$SECRET" \
  -e KC_DAV_URL=http://capture-up-files:8080/ -e KC_USER=$USER_NAME -e KC_PASS="$PASS" \
  -e KC_SFTP_HOST=capture-up-files -e KC_SFTP_PORT=2022 -e KC_FTP_HOST=capture-up-files -e KC_FTP_PORT=2121 \
  "$IMAGE" sh -c '
    set -e
    export DEBIAN_FRONTEND=noninteractive LC_ALL=C.UTF-8 HOME=/tmp/home
    apt-get update -qq >/dev/null
    apt-get install -y -qq --no-install-recommends build-essential cmake ninja-build pkg-config qt6-base-dev qtkeychain-qt6-dev libcurl4-openssl-dev >/dev/null
    nice -n 19 cmake -S /src -B /tmp/b -G Ninja -DKWICK_CAPTURE_TESTS=ON -DKWICK_CAPTURE_CORE_ONLY=ON -Wno-dev >/dev/null
    nice -n 19 cmake --build /tmp/b -j4 >/dev/null
    mkdir -p "$HOME"
    /tmp/b/capture-tests
    /tmp/b/capture-integration'
