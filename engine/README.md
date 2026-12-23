# Modex 3D engine

A dependency-free Rust foundation for Android/OpenGL ES. The workspace has four crates: `core`, `physics`, `render`, and `app`. Physics uses a fixed timestep and shares `Vec3`/`Quat`/`Transform` with rendering. `Engine::tick` advances physics and copies body transforms into scene objects before submission.

`app` exposes a real ffmpeg stdin pipe through `FfmpegCapture::start`, and `cargo run -p engine-app --example render_video` is a headless smoke example using `NullRenderer` RGB frames. The Android helper is `engine/tools/render.sh`; it requires an armv7 executable URL in `ENGINE_RELEASE_URL`, `curl`, and `ffmpeg` already installed on the phone. It does not save intermediate frames.

CI runs workspace tests, clippy with `-D warnings`, and an ARMv7 Android build with the NDK linker, then uploads generated `.so` files as an artifact.

## Verification status

The workflow and source changes were reviewed locally and the branch was rebased/pushed. Rust compilation, clippy, ffmpeg piping, EGL/ GLES rendering, and an actual Android-phone render have **not** been run in this session; CI/phone results must be checked before claiming a generated MP4 is valid.
