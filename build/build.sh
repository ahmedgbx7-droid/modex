#!/bin/sh
# Release cross-build of the prepared tree. Run fetch.sh first.
set -eu
R=/work/release
N=/work/android-ndk-r27d
L="$N/toolchains/llvm/prebuilt/linux-x86_64/bin"
T=armv7-linux-androideabi
export CARGO_HOME=$R/cargo RUSTUP_TOOLCHAIN=1.100.0 CARGO_TARGET_DIR=$R/target
export CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_INCREMENTAL=0
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$L/armv7a-linux-androideabi24-clang"
# Termux keeps libssl and libcrypto here; RUNPATH means no wrapper script is needed.
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_RUSTFLAGS="-C link-arg=-Wl,--enable-new-dtags,-rpath=/data/data/com.termux/files/usr/lib"
export CC_armv7_linux_androideabi="$L/armv7a-linux-androideabi24-clang"
export CXX_armv7_linux_androideabi="$L/armv7a-linux-androideabi24-clang++"
export AR_armv7_linux_androideabi="$L/llvm-ar"
export ANDROID_NDK_HOME="$N" ANDROID_NDK_ROOT="$N" OPENSSL_DIR=/work/termux-openssl OPENSSL_NO_VENDOR=1
export CMAKE_BUILD_PARALLEL_LEVEL=4
JOBS=${JOBS:-4}
cd $R/codex/codex-rs
start=$(date +%s)
echo "release build start $(date -u) jobs=$JOBS"
timeout 14400 cargo build --release --locked --offline --target $T -p codex-cli --bin codex -j "$JOBS"
echo "compiled in $(( $(date +%s) - start ))s"
cp $CARGO_TARGET_DIR/$T/release/codex /out/codex.unstripped
"$L/llvm-strip" --strip-all -o /out/codex /out/codex.unstripped
"$L/llvm-readelf" -h -d /out/codex | grep -E "Class|Machine|Type|NEEDED|RUNPATH|RPATH"
ls -l /out/codex /out/codex.unstripped
sha256sum /out/codex
