# 3D engine interfaces

- `core`: shared Vec3, Quat, Transform, entity IDs, scene objects, and frame timing.
- `physics`: CPU rigid bodies, collision/solver/joints, and accumulator-driven fixed timestep.
- `render`: camera plus backend-independent Renderer submission and RGB-frame readback.
- `app`: Engine::tick advances physics, synchronizes body transforms into Scene, submits the scene, and exposes the C game ABI.
- `app::video`: ffmpeg is an external capture adapter receiving raw RGB frames through stdin; the engine remains usable without video.

The scene model is versioned Rust data for now. A serialized scene format should map directly to `SceneObject` and remain independent of GLES. Android EGL/GLES and the final scene assets are host-side integrations.
