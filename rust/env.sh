# 이 저장소에서 cargo 를 부를 때 쓰는 환경 (빌드·시험 스크립트가 함께 씁니다).
export CARGO_HOME=${CARGO_HOME:-/workspace/.cargo}
export RUSTUP_HOME=${RUSTUP_HOME:-/workspace/.rustup}
export PATH="$CARGO_HOME/bin:$PATH"
export CC=${CC:-/workspace/toolchain/cc-gnu.sh}
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/workspace/toolchain/cc-gnu.sh
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=/workspace/toolchain/android-sdk/ndk/aarch64-linux-android26-clang.sh
