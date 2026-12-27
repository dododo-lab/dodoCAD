#!/usr/bin/env bash
# Android용 Rust 네이티브 라이브러리를 빌드해 앱의 jniLibs에 배치한다. 어느 위치에서 실행해도 된다.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$ROOT/android/app/src/main/jniLibs"
LIBRARY=libdodo_android_bridge.so
ABIS=(arm64-v8a x86_64)
TARGETS=(aarch64-linux-android x86_64-linux-android)

fail() {
    echo "오류: $*" >&2
    exit 1
}

# NDK API 수준과 버전은 Gradle 설정을 단일 원본으로 삼는다.
GRADLE="$ROOT/android/app/build.gradle.kts"
API="$(sed -nE 's/^[[:space:]]*minSdk = ([0-9]+).*/\1/p' "$GRADLE")"
NDK_VERSION="$(sed -nE 's/^[[:space:]]*ndkVersion = "([^"]+)".*/\1/p' "$GRADLE")"
[[ -n "$API" && -n "$NDK_VERSION" ]] || fail "$GRADLE에서 minSdk 또는 ndkVersion을 읽지 못했습니다"

for tool in cargo rustup; do
    command -v "$tool" >/dev/null || fail "$tool이 없습니다. https://rustup.rs 에서 설치하세요"
done
cargo ndk --version >/dev/null 2>&1 || fail "cargo-ndk가 없습니다. 실행: cargo install cargo-ndk"

if [[ -z "${ANDROID_NDK_HOME:-}" ]]; then
    SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
    if [[ -z "$SDK" ]]; then
        for candidate in "$HOME/Library/Android/sdk" "$HOME/Android/Sdk"; do
            if [[ -d "$candidate" ]]; then
                SDK="$candidate"
                break
            fi
        done
    fi
    [[ -n "$SDK" ]] || fail "Android SDK를 찾을 수 없습니다. ANDROID_HOME을 지정하세요"
    export ANDROID_NDK_HOME="$SDK/ndk/$NDK_VERSION"
    [[ -d "$ANDROID_NDK_HOME" ]] || fail "NDK $NDK_VERSION이 없습니다. 실행: sdkmanager \"ndk;$NDK_VERSION\""
fi
[[ -f "$ANDROID_NDK_HOME/source.properties" ]] || fail "올바른 NDK 경로가 아닙니다: $ANDROID_NDK_HOME"

INSTALLED="$(rustup target list --installed)"
for target in "${TARGETS[@]}"; do
    grep -qx "$target" <<<"$INSTALLED" || fail "Rust 타깃이 없습니다. 실행: rustup target add ${TARGETS[*]}"
done

cd "$ROOT"
ARGS=()
for abi in "${ABIS[@]}"; do
    ARGS+=(-t "$abi")
done
cargo ndk "${ARGS[@]}" -P "$API" -o "$OUT" build --release --locked -p dodo-android-bridge

for abi in "${ABIS[@]}"; do
    [[ -s "$OUT/$abi/$LIBRARY" ]] || fail "$abi 라이브러리가 만들어지지 않았습니다"
    echo "완료: android/app/src/main/jniLibs/$abi/$LIBRARY"
done
