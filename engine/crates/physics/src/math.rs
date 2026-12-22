use engine_core::Vec3;

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
}

/// Unit quaternion used for body orientation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub w: f32,
    pub v: Vec3,
}

impl Quat {
    pub const IDENTITY: Self = Self { w: 1.0, v: Vec3::ZERO };

    pub fn from_axis_angle(axis: Vec3, angle: f32) -> Self {
        let (s, c) = (angle * 0.5).sin_cos();
        Self { w: c, v: axis.normalized() * s }
    }

    pub fn conjugate(self) -> Self {
        Self { w: self.w, v: self.v * -1.0 }
    }

    pub fn rotate(self, p: Vec3) -> Vec3 {
        let t = cross(self.v, p) * 2.0;
        p + t * self.w + cross(self.v, t)
    }

    /// Advance by a world-space angular velocity over `dt`.
    pub fn integrate(self, omega: Vec3, dt: f32) -> Self {
        let speed = omega.length();
        if speed * dt <= f32::EPSILON {
            return self;
        }
        let d = Self::from_axis_angle(omega, speed * dt);
        let q = Self {
            w: d.w * self.w - d.v.dot(self.v),
            v: self.v * d.w + d.v * self.w + cross(d.v, self.v),
        };
        let n = (q.w * q.w + q.v.dot(q.v)).sqrt();
        Self { w: q.w / n, v: q.v * (1.0 / n) }
    }

    /// Euler angles (radians), applied X then Y then Z.
    pub fn to_euler(self) -> Vec3 {
        let (w, x, y, z) = (self.w, self.v.x, self.v.y, self.v.z);
        Vec3::new(
            (2.0 * (w * x + y * z)).atan2(1.0 - 2.0 * (x * x + y * y)),
            (2.0 * (w * y - z * x)).clamp(-1.0, 1.0).asin(),
            (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z)),
        )
    }
}
