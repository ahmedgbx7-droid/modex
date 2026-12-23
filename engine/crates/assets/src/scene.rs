//! Turntable camera, sun light and metal values.

use engine_core::Vec3;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug)]
pub struct CameraFrame {
    pub position: Vec3,
    /// Unit vector towards the target.
    pub forward: Vec3,
    pub view: [f32; 16],
}

#[derive(Clone, Copy, Debug)]
pub struct Turntable {
    pub target: Vec3,
    pub distance: f32,
    /// Height above the target.
    pub height: f32,
    /// Frames for one full turn.
    pub frames_per_turn: u32,
}

impl Turntable {
    pub fn frame(&self, frame: u32) -> CameraFrame {
        let turns = self.frames_per_turn.max(1);
        let angle = (frame % turns) as f32 / turns as f32 * TAU;
        let (s, c) = angle.sin_cos();
        let position = self.target + Vec3::new(s * self.distance, self.height, c * self.distance);
        let f = (self.target - position).normalized();
        // Right = forward x world up.
        let r = Vec3::new(-f.z, 0.0, f.x).normalized();
        let u = Vec3::new(r.y * f.z - r.z * f.y, r.z * f.x - r.x * f.z, r.x * f.y - r.y * f.x);
        let view = [
            r.x, u.x, -f.x, 0.0,
            r.y, u.y, -f.y, 0.0,
            r.z, u.z, -f.z, 0.0,
            -r.dot(position), -u.dot(position), f.dot(position), 1.0,
        ];
        CameraFrame { position, forward: f, view }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Sun {
    /// Unit vector from the surface towards the sun.
    pub direction: Vec3,
    pub colour: [f32; 3],
    pub intensity: f32,
    pub ambient: [f32; 3],
}

/// Warm, soft afternoon light.
pub fn soft_sun() -> Sun {
    Sun {
        direction: Vec3::new(0.4, 0.8, 0.45).normalized(),
        colour: [1.0, 0.94, 0.84],
        intensity: 2.2,
        ambient: [0.26, 0.29, 0.36],
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Metal {
    pub albedo: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
}

pub const GOLD: Metal = Metal { albedo: [1.0, 0.766, 0.336, 1.0], metallic: 1.0, roughness: 0.25 };
pub const SILVER: Metal = Metal { albedo: [0.972, 0.96, 0.915, 1.0], metallic: 1.0, roughness: 0.2 };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_looks_at_the_target_and_loops() {
        let t = Turntable { target: Vec3::new(1.0, 2.0, 3.0), distance: 6.0, height: 2.0, frames_per_turn: 120 };
        for frame in [0, 17, 60, 119] {
            let c = t.frame(frame);
            let m = c.view;
            let p = t.target;
            let v = [0, 1, 2].map(|i| m[i] * p.x + m[4 + i] * p.y + m[8 + i] * p.z + m[12 + i]);
            assert!(v[0].abs() < 1e-4 && v[1].abs() < 1e-4 && v[2] < 0.0, "{v:?}");
        }
        assert_eq!(t.frame(0).position, t.frame(120).position);
    }
}
