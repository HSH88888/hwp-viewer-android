#!/bin/sh
# HWP 뷰어 v1.1.5 빌드 — Rust 한글 문서 코어(arm64) + Android 앱 + 릴리스 서명.
#
#   sh build.sh              # 전체 빌드 → dist/hwp-viewer-1.1.5.apk
#   sh build.sh --no-rust    # Rust 는 그대로 두고 앱만 다시 빌드
#
# Gradle 없이 aapt2 → javac → d8 → zipalign → apksigner 순서로 만듭니다.
set -eu

cd "$(dirname "$0")"
SDK=${ANDROID_SDK_ROOT:-/workspace/toolchain/android-sdk}
BT="$SDK/build-tools/34.0.0"
PLATFORM="$SDK/platforms/android-34/android.jar"
JDK=${JAVA_HOME:-/workspace/toolchain/jdk-17.0.21+9}
CARGO_BIN=${CARGO_BIN:-$(dirname "$(command -v cargo 2>/dev/null || echo /workspace/.cargo/bin/cargo)")}
NDK_CLANG=${NDK_CLANG:-"$SDK/ndk/aarch64-linux-android26-clang.sh"}

VERSION=1.1.5
VCODE=6
KS=app/hwpviewer.keystore
KS_PASS=hwpviewer2026
KS_ALIAS=hwpviewer

export PATH="$CARGO_BIN:$JDK/bin:$PATH"
export CARGO_HOME=${CARGO_HOME:-/workspace/.cargo}
export RUSTUP_HOME=${RUSTUP_HOME:-/workspace/.rustup}
export JAVA_HOME="$JDK"
export CC=${CC:-/workspace/toolchain/cc-gnu.sh}
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=${CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER:-/workspace/toolchain/cc-gnu.sh}

BUILD=build
DIST=dist

echo "==> 1/6 Rust 한글 문서 코어 (arm64-v8a, 초경량 release)"
if [ "${1:-}" != "--no-rust" ]; then
    ( cd rust && \
      CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK_CLANG" \
      cargo build -p hwp-jni --release --target aarch64-linux-android )
fi
SO=rust/target/aarch64-linux-android/release/libhwpviewer.so
[ -f "$SO" ] || { echo "!! $SO 가 없습니다. Rust 빌드가 실패했습니다."; exit 1; }
echo "    $(wc -c < "$SO") bytes"

echo "==> 2/6 리소스 컴파일 (aapt2)"
rm -rf "$BUILD"
mkdir -p "$BUILD/res" "$BUILD/gen" "$BUILD/classes" "$BUILD/dex" "$DIST"
"$BT/aapt2" compile --dir app/res -o "$BUILD/res/resources.zip"

echo "==> 3/6 리소스 링크 + Manifest"
"$BT/aapt2" link \
    -o "$BUILD/base.apk" \
    -I "$PLATFORM" \
    --manifest app/AndroidManifest.xml \
    -R "$BUILD/res/resources.zip" \
    --java "$BUILD/gen" \
    --min-sdk-version 30 \
    --target-sdk-version 34 \
    --version-code "$VCODE" \
    --version-name "$VERSION" \
    --auto-add-overlay

echo "==> 4/6 Java 컴파일 + dex (d8)"
find app/src "$BUILD/gen" -name '*.java' > "$BUILD/sources.txt"
if ! "$JDK/bin/javac" -encoding UTF-8 -nowarn -source 8 -target 8 \
    -bootclasspath "$PLATFORM" -classpath "$PLATFORM" \
    -d "$BUILD/classes" @"$BUILD/sources.txt" > "$BUILD/javac.log" 2>&1; then
    echo "!! Java 컴파일 실패:"; grep -v "^Note:" "$BUILD/javac.log" | head -40; exit 1
fi
for f in MainActivity ViewerActivity UpdateCheck DocView Doc Json Layout PagePainter PdfExport HwpCore Store Ui Search Hit; do
    [ -f "$BUILD/classes/com/hsh/hwpviewer/$f.class" ] || echo "    (참고) $f.class 없음"
done

find "$BUILD/classes" -name '*.class' > "$BUILD/classes.txt"
"$BT/d8" --release --min-api 30 --lib "$PLATFORM" --output "$BUILD/dex" @"$BUILD/classes.txt"

echo "==> 5/6 APK 묶기 (dex + libhwpviewer.so) + zipalign"
python3 tools/pack_apk.py "$BUILD/base.apk" "$BUILD/dex/classes.dex" "$SO" "$BUILD/packed.apk"
"$BT/zipalign" -f 4 "$BUILD/packed.apk" "$BUILD/aligned.apk"

echo "==> 6/6 릴리스 서명 (apksigner)"
[ -f "$KS" ] || { echo "!! $KS 가 없습니다"; exit 1; }
"$BT/apksigner" sign \
    --ks "$KS" --ks-pass "pass:$KS_PASS" --key-pass "pass:$KS_PASS" \
    --ks-key-alias "$KS_ALIAS" \
    --v1-signing-enabled true --v2-signing-enabled true --v3-signing-enabled true \
    --out "$DIST/hwp-viewer-$VERSION.apk" "$BUILD/aligned.apk"
"$BT/apksigner" verify --print-certs "$DIST/hwp-viewer-$VERSION.apk" | head -6

SZ=$(wc -c < "$DIST/hwp-viewer-$VERSION.apk")
echo
echo "==> 완료: $DIST/hwp-viewer-$VERSION.apk  (${SZ} bytes = $(awk "BEGIN{printf \"%.2f\", $SZ/1024}") KB)"
echo "    Rust 코어 (.so): $(wc -c < "$SO") bytes"
