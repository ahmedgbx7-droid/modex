# 3D engine interfaces

- `core`: Vec3, transforms, entity IDs, scene objects, and frame timing.
- `physics`: accumulator-driven fixed timestep and rigid-body boundary.
- `render`: camera plus backend-independent Renderer submission trait.
- `app`: Engine::tick advances physics then submits the scene, and exposes a minimal C ABI.

Scene data remains Rust-native until its versioned text/binary format is agreed. Video export belongs in a capture adapter that pipes RGB frames to ffmpeg; the engine does not spawn processes.
