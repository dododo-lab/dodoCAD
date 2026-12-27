#!/usr/bin/env bash
# cad.dododo.app 정적 다운로드 페이지 + APK를 운영서버(cview-dev, 115.68.132.72)에 직접 배포한다.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HOST="${DEPLOY_HOST:-cview-dev}"
REMOTE_DIR="${DEPLOY_DIR:-/srv/dodocad/site}"
APK_NAME="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["fileName"])' "$ROOT/web/release.json")"
APK_PATH="$ROOT/dist/$APK_NAME"
SHA_PATH="$ROOT/dist/$APK_NAME.sha256"

[[ -s "$APK_PATH" ]] || { echo "오류: APK 파일이 없습니다: $APK_PATH" >&2; exit 1; }
[[ -s "$SHA_PATH" ]] || { echo "오류: SHA-256 파일이 없습니다: $SHA_PATH" >&2; exit 1; }

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

mkdir -p "$STAGE/preview" "$STAGE/downloads"
cp -r "$ROOT/web/." "$STAGE/"
rm -f "$STAGE/CNAME" "$STAGE/.nojekyll"
cp -r "$ROOT/design_preview/." "$STAGE/preview/"
cp "$APK_PATH" "$STAGE/downloads/$APK_NAME"
cp "$SHA_PATH" "$STAGE/downloads/$APK_NAME.sha256"
chmod -R a+rX "$STAGE"

ssh "$HOST" "sudo mkdir -p '$REMOTE_DIR' && sudo chown -R \$(id -u):\$(id -g) '$REMOTE_DIR'"
rsync -avz --delete "$STAGE/" "$HOST:$REMOTE_DIR/"
ssh "$HOST" "sudo chown -R root:root '$REMOTE_DIR' && sudo chmod -R a+rX '$REMOTE_DIR' && ls -lh '$REMOTE_DIR/downloads'"
echo "배포 완료: $HOST:$REMOTE_DIR"
