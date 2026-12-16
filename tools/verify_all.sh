#!/bin/sh
# 전체 검증 — Rust 코어 시험 → JNI 경계 시험 → Java 계산 시험 → APK 확인
set -eu
cd "$(dirname "$0")/.."
SDK=${ANDROID_SDK_ROOT:-/workspace/toolchain/android-sdk}
BT="$SDK/build-tools/34.0.0"
JDK=${JAVA_HOME:-/workspace/toolchain/jdk-17.0.21+9}/bin
export PATH=${CARGO_BIN:-/workspace/.cargo/bin}:$JDK:$PATH
export CARGO_HOME=${CARGO_HOME:-/workspace/.cargo} RUSTUP_HOME=${RUSTUP_HOME:-/workspace/.rustup}
export CC=${CC:-/workspace/toolchain/cc-gnu.sh}
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=${CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER:-/workspace/toolchain/cc-gnu.sh}
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=${NDK_CLANG:-"$SDK/ndk/aarch64-linux-android26-clang.sh"}

echo "==> 1/4 Rust 코어 시험 (실제 .hwp · .hwpx)"
(cd rust && cargo test -p hwp-core 2>&1 | grep -E "^test |^test result" | tail -20)

echo "==> 2/4 JNI 경계 시험 (호스트 JVM + libhwpviewer.so)"
mkdir -p build/jnitest build/unittest
(cd rust && cargo build -p hwp-jni --release 2>&1 | tail -1)
"$JDK/javac" -encoding UTF-8 -nowarn -d build/jnitest \
    app/src/com/hsh/hwpviewer/HwpCore.java tools/jnitest/HwpCoreTest.java
"$JDK/java" -Djava.library.path=rust/target/release -cp build/jnitest HwpCoreTest samples

echo "==> 3/4 Java 계산 시험 (JSON · 구조 · 배치 · 검색)"
"$JDK/javac" -encoding UTF-8 -nowarn -d build/unittest \
    app/src/com/hsh/hwpviewer/Json.java \
    app/src/com/hsh/hwpviewer/Doc.java \
    app/src/com/hsh/hwpviewer/Layout.java \
    app/src/com/hsh/hwpviewer/Hit.java \
    app/src/com/hsh/hwpviewer/Search.java \
    tools/unittest/RunUnitTests.java 2>&1 | grep -v "^Note:" || true
"$JDK/java" -cp build/unittest RunUnitTests

echo "==> 4/4 APK 확인"
APK=dist/hwp-viewer-1.2.0.apk
if [ -f "$APK" ]; then
    SZ=$(wc -c < "$APK")
    echo "    $APK : ${SZ} bytes ($(awk "BEGIN{printf \"%.1f\", $SZ/1024}") KB)"
    "$BT/aapt2" dump packagename "$APK" | sed 's/^/    package: /'
    "$BT/aapt2" dump badging "$APK" | grep -E "versionCode|versionName|launchable-activity" | sed 's/^/    /'
    python3 - "$APK" <<'PY'
import sys, zipfile
apk = zipfile.ZipFile(sys.argv[1])
names = apk.namelist()
print("    classes.dex:", "classes.dex" in names)
print("    native lib:", [n for n in names if n.endswith(".so")])
stored = [i.filename for i in apk.infolist() if i.compress_type == zipfile.ZIP_STORED]
print("    resources.arsc:", "resources.arsc" in names, "· 비압축" if "resources.arsc" in stored else "· 압축됨(경고)")
print("    dex bytes:", apk.getinfo("classes.dex").file_size if "classes.dex" in names else 0)
PY
    "$BT/zipalign" -c -v 4 "$APK" | grep -E "resources.arsc|Verification" | sed 's/^/    /'
    if "$BT/apksigner" verify "$APK"; then echo "    apksigner verify: OK"; fi
else
    echo "    (APK 가 아직 없습니다 — sh build.sh 먼저)"
fi
