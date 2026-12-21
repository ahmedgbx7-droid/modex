# Building it

An x86-64 Docker host cross-compiles the release. The compile takes roughly half an hour with 4 jobs and about 16 GB of memory available to Docker.

## Inputs

The build volume, mounted at `/work`, needs two things the scripts do not download:

- `/work/android-ndk-r27d`: Android NDK r27d for Linux.
- `/work/termux-openssl`: `include/` and `lib/` from the 32-bit Termux `openssl` package. The release used the headers and libraries of OpenSSL 3.6.5. The binary links `libssl.so.3` and `libcrypto.so.3` dynamically.

[`build/Dockerfile`](build/Dockerfile) provides Rust 1.100.0 and the host tools. Its base image, Debian packages and rustup installer are not pinned.

## Steps

Run from the repository root. `fetch.sh` clones the upstream tag, applies [`patches/`](patches/) (04 and 05 modify dependency sources inside the isolated Cargo home) and fetches crates. `build.sh` compiles and strips the binary. `package.py` writes the `.deb`, the tarball and their checksums to `out/`.

```sh
docker build -t codex-armv7-build build
docker run --rm -v "$PWD:/in:ro" -v "$PWD/out:/out" -v codex-armv7-work:/work codex-armv7-build sh /in/build/fetch.sh
docker run --rm -v "$PWD:/in:ro" -v "$PWD/out:/out" -v codex-armv7-work:/work codex-armv7-build sh /in/build/build.sh
docker run --rm -v "$PWD:/in:ro" -v "$PWD/out:/out" -v codex-armv7-work:/work codex-armv7-build python /in/build/package.py
```

[`Cargo.lock`](Cargo.lock) records the dependency selection of the released binary.

## GitHub Actions

[`codex-armv7.yml`](.github/workflows/codex-armv7.yml) runs the same three steps on an `ubuntu-24.04` runner whenever `patches/` or `build/` changes, or on demand. It takes the runner's preinstalled NDK r27d (downloading it if missing) and the Termux `openssl_1:3.6.5_arm.deb`, checked against a pinned SHA-256. The outputs go to a prerelease tagged `ci-codex-<version>-<revision>-<commit>`. These prereleases are untested builds, not releases.

[`termux-bootstrap.yml`](.github/workflows/termux-bootstrap.yml) builds Termux bootstrap zips for `arm` and `aarch64` from source with [`bootstrap/bootstrap.sh`](bootstrap/bootstrap.sh), for an app package name other than `com.termux` (the `PKG` setting). The compile runs past the 6-hour job limit, so [`bootstrap/stage.sh`](bootstrap/stage.sh) stops each stage after 290 minutes and hands the build state to the next stage as an artifact; three stages are chained. The zips go to a prerelease tagged `ci-bootstrap-<commit>`. `termux-packages` is pinned in the workflow.

## What this does not establish

The release was built from a prepared volume and a fresh upstream clone and Cargo home. Nobody has yet reproduced it on a second machine, and identical output is not claimed.
