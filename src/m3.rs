//! Compact 3D math and color utilities shared across simulation and rendering.

use raylib_sys::{Color, Matrix, Vector3};
use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[inline]
pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    pub const ZERO: V3 = v3(0.0, 0.0, 0.0);
    pub const UP: V3 = v3(0.0, 1.0, 0.0);

    #[inline]
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    #[inline]
    pub fn cross(self, o: V3) -> V3 {
        v3(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    #[inline]
    pub fn len_sq(self) -> f32 {
        self.dot(self)
    }

    #[inline]
    pub fn len(self) -> f32 {
        self.len_sq().sqrt()
    }

    #[inline]
    pub fn norm(self) -> V3 {
        let l = self.len();
        if l > 1e-6 { self * (1.0 / l) } else { v3(0.0, 0.0, 1.0) }
    }

    #[inline]
    pub fn lerp(self, o: V3, t: f32) -> V3 {
        self + (o - self) * t
    }

    #[inline]
    pub fn xz_dist_sq(self, o: V3) -> f32 {
        let dx = self.x - o.x;
        let dz = self.z - o.z;
        dx * dx + dz * dz
    }

    #[inline]
    pub fn to_rl(self) -> Vector3 {
        Vector3 { x: self.x, y: self.y, z: self.z }
    }
}

impl Add for V3 {
    type Output = V3;
    #[inline]
    fn add(self, o: V3) -> V3 { v3(self.x + o.x, self.y + o.y, self.z + o.z) }
}

impl Sub for V3 {
    type Output = V3;
    #[inline]
    fn sub(self, o: V3) -> V3 { v3(self.x - o.x, self.y - o.y, self.z - o.z) }
}

impl Mul<f32> for V3 {
    type Output = V3;
    #[inline]
    fn mul(self, s: f32) -> V3 { v3(self.x * s, self.y * s, self.z * s) }
}

impl Neg for V3 {
    type Output = V3;
    #[inline]
    fn neg(self) -> V3 { v3(-self.x, -self.y, -self.z) }
}

/// Column-major 4x4 transform matrix (matching OpenGL & raylib Matrix layout).
#[derive(Clone, Copy, Debug)]
pub struct M4(pub [f32; 16]);

impl M4 {
    pub const IDENTITY: M4 = M4([
        1.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ]);

    pub fn translate(p: V3) -> M4 {
        M4([
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            p.x, p.y, p.z, 1.0,
        ])
    }

    pub fn scale(s: V3) -> M4 {
        M4([
            s.x, 0.0, 0.0, 0.0,
            0.0, s.y, 0.0, 0.0,
            0.0, 0.0, s.z, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ])
    }

    pub fn rot_y(rad: f32) -> M4 {
        let (s, c) = rad.sin_cos();
        M4([
            c, 0.0, -s, 0.0,
            0.0, 1.0, 0.0, 0.0,
            s, 0.0, c, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ])
    }

    pub fn rot_x(rad: f32) -> M4 {
        let (s, c) = rad.sin_cos();
        M4([
            1.0, 0.0, 0.0, 0.0,
            0.0, c, s, 0.0,
            0.0, -s, c, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ])
    }

    pub fn rot_z(rad: f32) -> M4 {
        let (s, c) = rad.sin_cos();
        M4([
            c, s, 0.0, 0.0,
            -s, c, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ])
    }

    pub fn from_quat(q: [f32; 4]) -> M4 {
        let [x, y, z, w] = q;
        let xx = x * x; let yy = y * y; let zz = z * z;
        let xy = x * y; let xz = x * z; let yz = y * z;
        let wx = w * x; let wy = w * y; let wz = w * z;
        M4([
            1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz),       2.0 * (xz - wy),       0.0,
            2.0 * (xy - wz),       1.0 - 2.0 * (xx + zz), 2.0 * (yz + wx),       0.0,
            2.0 * (xz + wy),       2.0 * (yz - wx),       1.0 - 2.0 * (xx + yy), 0.0,
            0.0,                   0.0,                   0.0,                   1.0,
        ])
    }

    pub fn mul(self, b: M4) -> M4 {
        let a = self.0;
        let b = b.0;
        let mut r = [0.0f32; 16];
        for col in 0..4 {
            for row in 0..4 {
                r[col * 4 + row] =
                    a[row] * b[col * 4]
                    + a[4 + row] * b[col * 4 + 1]
                    + a[8 + row] * b[col * 4 + 2]
                    + a[12 + row] * b[col * 4 + 3];
            }
        }
        M4(r)
    }

    pub fn transform_point(self, p: V3) -> V3 {
        let m = self.0;
        v3(
            m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
            m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
            m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14],
        )
    }

    pub fn transform_dir(self, d: V3) -> V3 {
        let m = self.0;
        v3(
            m[0] * d.x + m[4] * d.y + m[8] * d.z,
            m[1] * d.x + m[5] * d.y + m[9] * d.z,
            m[2] * d.x + m[6] * d.y + m[10] * d.z,
        )
        .norm()
    }

    pub fn perspective(fovy_deg: f32, aspect: f32, near: f32, far: f32) -> M4 {
        let f = 1.0 / (fovy_deg.to_radians() * 0.5).tan();
        let nf = 1.0 / (near - far);
        M4([
            f / aspect.max(0.1), 0.0, 0.0, 0.0,
            0.0, f, 0.0, 0.0,
            0.0, 0.0, (far + near) * nf, -1.0,
            0.0, 0.0, 2.0 * far * near * nf, 0.0,
        ])
    }

    pub fn look_at(eye: V3, target: V3, up: V3) -> M4 {
        let z = (eye - target).norm();
        let x = up.cross(z).norm();
        let y = z.cross(x);
        M4([
            x.x, y.x, z.x, 0.0,
            x.y, y.y, z.y, 0.0,
            x.z, y.z, z.z, 0.0,
            -x.dot(eye), -y.dot(eye), -z.dot(eye), 1.0,
        ])
    }

    /// Convert column-major M4 to raylib's row-major Matrix struct.
    pub fn to_rl(self) -> Matrix {
        let m = self.0;
        Matrix {
            m0: m[0],  m4: m[4],  m8:  m[8],  m12: m[12],
            m1: m[1],  m5: m[5],  m9:  m[9],  m13: m[13],
            m2: m[2],  m6: m[6],  m10: m[10], m14: m[14],
            m3: m[3],  m7: m[7],  m11: m[11], m15: m[15],
        }
    }
}

pub const fn rgb(hex: u32) -> Color {
    Color { r: ((hex >> 16) & 0xFF) as u8, g: ((hex >> 8) & 0xFF) as u8, b: (hex & 0xFF) as u8, a: 255 }
}

pub fn rgba(hex: u32, a: f32) -> Color {
    let c = rgb(hex);
    Color { a: (a.clamp(0.0, 1.0) * 255.0) as u8, ..c }
}

pub fn parse_hex_color(s: &str) -> Color {
    let hex = s.trim().trim_start_matches('#');
    u32::from_str_radix(hex, 16).map(rgb).unwrap_or(rgb(0xFFFFFF))
}

pub fn color_f32(c: Color) -> [f32; 4] {
    [c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0, c.a as f32 / 255.0]
}

pub fn wrap_angle(mut a: f32) -> f32 {
    while a > std::f32::consts::PI { a -= std::f32::consts::TAU; }
    while a < -std::f32::consts::PI { a += std::f32::consts::TAU; }
    a
}

pub fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
