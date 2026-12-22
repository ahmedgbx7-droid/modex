#!/bin/sh
# Prepare a clean release tree: upstream tag, source patches, fresh Cargo home,
# dependency patches. /in is this repository (read-only), /work the build volume.
set -eu
TAG=rust-v0.179.0
R=/work/release
P=/in/patches
export CARGO_HOME=$R/cargo RUSTUP_TOOLCHAIN=1.100.0
mkdir -p $R
cd $R
[ -d codex/.git ] || git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$TAG" https://github.com/openai/codex.git codex
cd codex
git log -1 --format='source %H %cI %s'
git checkout --quiet -- . && git clean -fdq
for n in 01:1 02:2 03:2 06:2 07:2 08:2 09:2 10:2 11:1 13:1 15:1 16:1; do
    f=$(ls $P/${n%:*}-*.patch)
    tr -d '\r' < "$f" | git apply -p${n#*:} -
    echo "applied $(basename "$f")"
done
# Modex's own crate lives in this repository, not in a patch.
rm -rf codex-rs/ext/modex
cp -r /in/modex codex-rs/ext/modex
cp codex-rs/Cargo.lock $R/Cargo.lock.tag
cd codex-rs
cargo fetch --quiet
echo "lockfile changes against the tag:"
diff $R/Cargo.lock.tag Cargo.lock || true
for n in 04:git/checkouts 05:registry/src; do
    f=$(ls $P/${n%:*}-*.patch)
    if tr -d '\r' < "$f" | patch -p1 -d $CARGO_HOME --forward --dry-run >/dev/null; then
        tr -d '\r' < "$f" | patch -p1 -d $CARGO_HOME --forward
    else
        tr -d '\r' < "$f" | patch -p1 -d $CARGO_HOME --reverse --dry-run >/dev/null
        echo "already applied $(basename "$f")"
    fi
done
cp Cargo.lock /out/Cargo.lock.release
echo "prepared"
