# Modex 3D engine

A dependency-free Rust foundation for Android/OpenGL ES. The workspace has four crates: `core`, `physics`, `render`, and `app`. Physics uses a fixed timestep and shares `Vec3`/`Quat`/`Transform` with rendering. `Engine::tick` advances physics and copies body transforms into scene objects before submission.

`app` exposes a real ffmpeg stdin pipe through `FfmpegCapture::start`, and `cargo run -p engine-app --example render_video` is a headless smoke example using `NullRenderer` RGB frames. It takes `shop` or `cow` and an output path (`render_video shop shop.mp4`).

Phone helpers (no Rust toolchain on the device):

- `ENGINE_RELEASE_URL=<engine-armv7-bin.zip> sh engine/tools/render.sh shop shop.mp4`
- `ENGINE_RELEASE_URL=<engine-armv7-bin.zip> sh engine/tools/bench.sh`

`ENGINE_RELEASE_URL` may also be a raw ELF. `render.sh` needs `curl` and `ffmpeg` and does not save intermediate frames. `bench.sh` runs `physics_bench` and prints ms/step.

CI runs workspace tests and an ARMv7 Android build with the NDK linker. Artifact `engine-armv7` is the debug `.so` libraries. Artifact `engine-armv7-bin` is a zip of release executables `render_video` and `physics_bench` (`armv7-linux-androideabi`).

## Physics bench on the phone

Galaxy J7 Prime 2 (Cortex-A53, 32-bit ARM). Binary is the release `physics_bench` from artifact `engine-armv7-bin`, not an x86 build. Numbers are filled in after that binary is run on the phone.


## Verification status

The workflow and source changes were reviewed locally and the branch was rebased/pushed. Rust compilation, clippy, ffmpeg piping, EGL/ GLES rendering, and an actual Android-phone render have **not** been run in this session; CI/phone results must be checked before claiming a generated MP4 is valid.
