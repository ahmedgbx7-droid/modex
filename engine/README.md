# Modex 3D engine

A dependency-free Rust foundation for Android/OpenGL ES. The workspace has four crates: `core`, `physics`, `render`, and `app`. Physics uses a fixed timestep; rendering is backend-agnostic through `Renderer`, so EGL/GLES can be added without coupling the simulation to Android.

Run from this directory: `cargo test --workspace`. The CI workflow also builds for `armv7-linux-androideabi`.
