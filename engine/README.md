# Forplit 3D engine

A dependency-free Rust foundation for Android/OpenGL ES. The workspace has four crates: `core`, `physics`, `render`, and `app`. Physics uses a fixed timestep and shares `Vec3`/`Quat`/`Transform` with rendering. `Engine::tick` advances physics and copies body transforms into scene objects before submission.

`engine-video` writes H.264 (intra only) in MP4 with no external libraries. `render-scene file.scene out.png` renders a still, and `render-scene file.scene out.mp4` animates its keyframes. `cargo run -p engine-app --example render_video` renders offscreen with `GlesRenderer` and encodes through the same crate (`render_video shop shop.mp4`).

Phone helpers (no Rust toolchain on the device):

- `ENGINE_RELEASE_URL=<engine-armv7-bin.zip> sh engine/tools/render.sh shop shop.mp4`
- `ENGINE_RELEASE_URL=<engine-armv7-bin.zip> sh engine/tools/bench.sh`

`ENGINE_RELEASE_URL` may also be a raw ELF. `render.sh` needs `curl` and `unzip` and does not save intermediate frames. `bench.sh` runs `physics_bench` and prints ms/step.

CI runs workspace tests and an ARMv7 Android build with the NDK linker. Artifact `engine-armv7` is the debug `.so` libraries. Artifact `engine-armv7-bin` is a zip of release executables `render_video` and `physics_bench` (`armv7-linux-androideabi`).

## Physics bench on the phone

Galaxy J7 Prime 2, SM-G611F, `armeabi-v7a` (Cortex-A53, 32-bit). Binary is the release `physics_bench` from Actions artifact `engine-armv7-bin` on run [51462807665](https://github.com/ahmedgbx7-droid/modex/actions/runs/51462807665) (commit `94ddb1b`), not an x86 build. 120 fixed steps, bodies kept awake:

| bodies | ms/step |
|---:|---:|
| 50 | 0.821 |
| 200 | 2.785 |
| 500 | 7.033 |
| 1000 | 19.871 |

At 1000 bodies a step is under a 30 fps frame (33 ms) and over a 60 fps frame (16.7 ms).


## Verification status

Commit `94ddb1b` on `engine`: GitHub Actions run 51462807665 finished green (workspace tests, debug armv7 libraries, release `render_video` and `physics_bench`). The physics bench numbers above were measured on the phone. Video and a real GLES frame have not been checked in this change.
