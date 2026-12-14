//! Static cosmetic ranges. A wheel, rider or pair of decals can be drawn
//! directly from its index buffer even when the selection changes mid-frame.
use super::{v3, CpuMesh, GpuMesh, M4, V3};
use crate::economy::Cosmetics;
use crate::registry::cosmetics::Series;
use std::f32::consts::{PI, TAU};
use std::ops::Range;

fn tint(hex: u32) -> [u8; 4] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255]
}
const INK: u32 = 0x121E37;
const WHITE: u32 = 0xF7F9FF;
const GOLD: u32 = 0xFFD04B;
const ICE: u32 = 0x58EDFF;

fn face(mesh: &mut CpuMesh, vertices: &[V3], outward: V3, color: u32) {
    let base = mesh.positions.len() as u16;
    let n = (vertices[1] - vertices[0]).cross(vertices[2] - vertices[0]).norm();
    let reverse = n.dot(outward) < 0.;
    let normal = if reverse { -n } else { n };
    for &p in vertices {
        mesh.positions.push([p.x, p.y, p.z]);
        mesh.normals.push([normal.x, normal.y, normal.z]);
        mesh.texcoords.push([-1., 2.]);
        mesh.colors.push(tint(color));
    }
    for j in 2..vertices.len() as u16 {
        let k = base + j;
        if reverse {
            mesh.indices.extend([base, k, k - 1]);
        } else {
            mesh.indices.extend([base, k - 1, k]);
        }
    }
}

fn extrude(mesh: &mut CpuMesh, section: &[V3], delta: V3, cap: u32, edge: u32) {
    let other: Vec<_> = section.iter().map(|&v| v + delta).collect();
    let mid = section.iter().fold(V3::ZERO, |sum, &v| sum + v) * (1. / section.len() as f32);
    face(mesh, section, -delta, cap);
    face(mesh, &other, delta, cap);
    for i in 0..section.len() {
        let j = (i + 1) % section.len();
        face(
            mesh,
            &[section[i], section[j], other[j], other[i]],
            section[i] - mid,
            edge,
        );
    }
}

// Sockets match scripts/blender/racer_face.py::head_pivot. Helmets follow
// the same seat and bank transform as the driver, including bicycle lean.
fn helmet(theme: Series) -> CpuMesh {
    let mut mesh = CpuMesh::default();
    let (shell, band, accent) = match theme {
        Series::East => (0x078BAC, WHITE, 0xFFB72A),
        Series::West => (0xE7F2FC, 0x2149B3, 0xFF7842),
        Series::Euro => (0x252449, 0xCD3DF9, ICE),
        Series::Fantasy => (0xC31A33, 0x2D1737, GOLD),
    };
    const STEPS: usize = 16;
    // Crown and open face. The front lip stays above the brow, and the
    // skirt drops only once it reaches the temples.
    let ring = |i: usize, k: usize| {
        let a = TAU * i as f32 / STEPS as f32;
        let (side, front) = a.sin_cos();
        let rim = match i.min(STEPS - i) {
            0..=2 => 0.132,
            3 => -0.043,
            4 => -0.158,
            _ => -0.182,
        };
        let (height, radius) = match k {
            0 => (rim, 0.91),
            1 => (rim + 0.014, 0.982),
            2 => (rim + 0.048, 1.0),
            3 => (0.237, 1.01),
            4 => (0.339, 0.857),
            5 => (0.418, 0.54),
            6 => (0.45, 0.215),
            _ => unreachable!(),
        };
        v3(0.374 * side * radius, height, -0.008 + 0.407 * front * radius)
    };
    for i in 0..STEPS {
        let j = (i + 1) % STEPS;
        let stripe = matches!(i, 0 | 7 | 8 | 15);
        for k in 0..6 {
            let pts = [ring(i, k), ring(j, k), ring(j, k + 1), ring(i, k + 1)];
            let col = match k {
                0 => INK,
                1 => accent,
                2 if i == 2 || i == 13 => band,
                2 if i == 7 || i == 8 => band,
                2 => shell,
                3..=5 if stripe => band,
                _ => shell,
            };
            let start = mesh.positions.len();
            face(&mut mesh, &pts, pts[0] - v3(0., 0.10, 0.), col);
            if k >= 2 {
                // Smooth the crown but leave the lower welt and vents crisp.
                for (v, p) in pts.iter().enumerate() {
                    let n = v3(p.x, (p.y - 0.145).max(-0.070) * 1.5, p.z).norm();
                    mesh.normals[start + v] = [n.x, n.y, n.z];
                    let gain = (0.70 + 0.36 * (p.y + 0.18) / 0.63).min(1.);
                    for c in &mut mesh.colors[start + v][..3] {
                        *c = (*c as f32 * gain) as u8;
                    }
                }
            }
        }
        if (6..10).contains(&i) {
            let back = |w: f32, y: f32| {
                let a = ring(i, 2);
                let b = ring(j, 2);
                v3(a.x + (b.x - a.x) * w, y, a.z + (b.z - a.z) * w - 0.011)
            };
            for (h, color) in [(-0.075, INK), (-0.055, accent), (0.089, INK)] {
                let step = if i < 8 { 0.04 } else { -0.04 };
                let base = h + if i == 7 || i == 9 { step } else { 0. };
                face(
                    &mut mesh,
                    &[
                        back(0.045, base),
                        back(0.952, base + step),
                        back(0.952, base + step + 0.019),
                        back(0.045, base + 0.019),
                    ],
                    v3(0., 0., -1.),
                    color,
                );
            }
        }
        if i == 0 || i == 15 {
            // Two angular cooling ports just above the peak.
            let p = |u: f32, v: f32| {
                let a = ring(i, 3) * (1. - v) + ring(i, 4) * v;
                let b = ring(j, 3) * (1. - v) + ring(j, 4) * v;
                a * (1. - u) + b * u + v3(0., 0.002, 0.003)
            };
            for v in [0.14, 0.43] {
                face(
                    &mut mesh,
                    &[p(0.13, v), p(0.86, v), p(0.83, v + 0.145), p(0.17, v + 0.145)],
                    V3::UP,
                    INK,
                );
            }
        }
        face(
            &mut mesh,
            &[ring(i, 6), ring(j, 6), v3(0., 0.455, -0.008)],
            V3::UP,
            band,
        );
    }

    // A short brow with a coloured leading lip. A solid shell replaces the
    // crown, while the face, lashes, fringe and ponytail stay recognisable.
    let peak = if theme == Series::West { 0.028 } else { 0.077 };
    for i in [14, 15, 0, 1] {
        let points = |i: usize| {
            let p = ring(i, 1);
            [p, p + v3(0., -0.018, peak), p + v3(0., 0.003, peak)]
        };
        let a = points(i);
        let b = points((i + 1) % STEPS);
        face(&mut mesh, &[a[0], a[2], b[2], b[0]], V3::UP, band);
        face(&mut mesh, &[a[2], a[1], b[1], b[2]], v3(0., 0., 1.), accent);
        face(&mut mesh, &[a[1], a[0], b[0], b[1]], -V3::UP, INK);
    }

    for sign in [-1., 1.] {
        // Recessed communication cups flank the face opening.
        let axis = v3(sign, 0., 0.);
        let point = |i: usize, x: f32, r: f32| {
            let t = i as f32 * TAU / 8.;
            v3(sign * x, 0.002 + r * t.cos(), 0.038 + r * t.sin())
        };
        let size = if theme == Series::West { 0.128 } else { 0.097 };
        for i in 0..8 {
            let j = i + 1;
            let a = point(i, 0.36, size);
            let b = point(j, 0.36, size);
            let c = point(j, 0.409, size * 0.85);
            let d = point(i, 0.409, size * 0.85);
            face(&mut mesh, &[a, b, c, d], a - v3(sign * 0.35, 0., 0.038), INK);
            face(
                &mut mesh,
                &[c, d, point(i, 0.422, size * 0.60), point(j, 0.422, size * 0.60)],
                axis,
                band,
            );
            face(
                &mut mesh,
                &[
                    point(i, 0.422, size * 0.60),
                    point(j, 0.422, size * 0.60),
                    point(0, 0.437, 0.),
                ],
                axis,
                accent,
            );
        }
        let local = |x: f32, y: f32, z: f32| v3(sign * x, y, z);
        match theme {
            Series::East => {
                for j in 0..2 {
                    let rise = j as f32 * 0.089;
                    extrude(
                        &mut mesh,
                        &[
                            local(0.36, 0.037 + rise, -0.018),
                            local(0.35, 0.093 + rise, -0.035),
                            local(0.396, 0.18 + rise, -0.326),
                            local(0.388, 0.106 + rise, -0.233),
                        ],
                        axis * 0.025,
                        if j == 0 { accent } else { band },
                        INK,
                    );
                }
            }
            Series::West => {
                extrude(
                    &mut mesh,
                    &[
                        local(0.34, 0.061, -0.019),
                        local(0.34, 0.211, -0.109),
                        local(0.34, 0.228, -0.199),
                        local(0.34, 0.056, -0.195),
                    ],
                    axis * 0.06,
                    shell,
                    band,
                );
                extrude(
                    &mut mesh,
                    &[
                        local(0.399, 0.139, -0.162),
                        local(0.399, 0.189, -0.151),
                        local(0.399, 0.184, -0.119),
                        local(0.399, 0.133, -0.13),
                    ],
                    axis * 0.008,
                    accent,
                    INK,
                );
            }
            Series::Euro => {
                extrude(
                    &mut mesh,
                    &[
                        local(0.315, 0.251, 0.218),
                        local(0.369, 0.294, 0.10),
                        local(0.45, 0.434, -0.118),
                        local(0.418, 0.235, -0.012),
                    ],
                    axis * 0.019,
                    band,
                    accent,
                );
                extrude(
                    &mut mesh,
                    &[
                        local(0.352, 0.083, 0.078),
                        local(0.33, 0.088, 0.201),
                        local(0.315, 0.014, 0.248),
                        local(0.342, 0.013, 0.145),
                    ],
                    axis * 0.02,
                    accent,
                    INK,
                );
            }
            Series::Fantasy => {
                extrude(
                    &mut mesh,
                    &[
                        local(0.012, 0.242, 0.416),
                        local(0.05, 0.321, 0.39),
                        local(0.334, 0.528, 0.21),
                        local(0.205, 0.299, 0.289),
                    ],
                    v3(0., 0.004, -0.034),
                    GOLD,
                    0xA54420,
                );
                extrude(
                    &mut mesh,
                    &[
                        local(0.357, -0.115, 0.067),
                        local(0.355, -0.027, -0.116),
                        local(0.401, -0.204, -0.184),
                        local(0.392, -0.219, 0.02),
                    ],
                    axis * 0.019,
                    shell,
                    accent,
                );
            }
        }
    }
    mesh
}

pub(super) struct EquippedRider {
    pub(super) gpu: GpuMesh,
    spans: [Range<usize>; 5],
}

impl EquippedRider {
    pub(super) fn load(mut source: CpuMesh, bike: bool, driver: usize) -> Result<Self, String> {
        let origin = v3(0., 0.697, if bike { 0.30 } else { 0. });
        let mut spans = std::array::from_fn(|_| 0..source.tri_count());
        let mut visible: Vec<u16> = Vec::new();
        // Do not shave the side ponytail or buns. Their roots sit in the
        // side/rear shell. Remove the crown within the helmet's envelope.
        // Only vertices that protrude through the shell need a second
        // position. Reuse the others, including all of the original face.
        let mut cap = Vec::with_capacity(source.positions.len());
        for i in 0..source.positions.len() {
            let [x, y, z] = source.positions[i];
            let p = v3(x, y, z) - origin;
            let accessory = (driver == 2 && p.x < -0.224 && p.z < -0.072)
                || (driver == 1 && p.x.abs() > 0.188 && p.z < -0.105 && p.y > 0.198);
            let radial = p.x.hypot(p.z);
            let fringe = p.z > 0.166 && p.y < 0.061;
            let protected = p.y < -0.17 || accessory || fringe;
            let fitted = if !protected && radial > 0.316 {
                let s = 0.316 / radial;
                let dest = origin + v3(p.x * s, p.y, p.z * s);
                source.positions.push([dest.x, dest.y, dest.z]);
                source.normals.push(source.normals[i]);
                source.texcoords.push(source.texcoords[i]);
                source.colors.push(source.colors[i]);
                (source.positions.len() - 1) as u16
            } else {
                i as u16
            };
            cap.push((fitted, p.y < 0.176 || accessory));
        }
        for tri in source.indices.chunks_exact(3) {
            if tri.iter().any(|&i| cap[i as usize].1) {
                visible.extend(tri.iter().map(|&i| cap[i as usize].0));
            }
        }
        for style in Series::ALL {
            let start = source.tri_count();
            source.indices.extend_from_slice(&visible);
            source.append_transformed(&helmet(style), M4::translate(origin), None);
            spans[style as usize + 1] = start..source.tri_count();
        }
        let gpu = source.upload().ok_or("could not upload rider outfits")?;
        Ok(Self { gpu, spans })
    }

    pub(super) fn span(&self, theme: Option<Series>) -> Range<usize> {
        self.spans[theme.map_or(0, |s| s as usize + 1)].clone()
    }
}

/// Recolour the two concentric edges of the existing rim in a second static
/// mesh. The wheel remains one draw with exactly the same radius as before.
pub(super) fn striped(mut wheel: CpuMesh) -> CpuMesh {
    // Match entire faces, so tyre sidewalls do not inherit stripe colours.
    for tri in wheel.indices.chunks_exact(3) {
        let radius = |i: u16| {
            let [_, y, z] = wheel.positions[i as usize];
            y.hypot(z)
        };
        if tri.iter().all(|&i| {
            wheel.positions[i as usize][0] > 0.14
                && ((radius(i) - 0.213).abs() < 0.0001 || (radius(i) - 0.19).abs() < 0.0001)
        }) {
            for &i in tri {
                wheel.colors[i as usize] = tint(if radius(i) > 0.20 { GOLD } else { ICE });
            }
        }
    }
    wheel
}

/// Hood placement uses the straight span between the two nearest cowl
/// stations in each kit. The coordinate v increases towards the front axle.
fn plate(out: &mut CpuMesh, kit: &str, number: u8) {
    let (z0, z1, s0, h0, s1, h1) = match kit {
        "gale" => (0.746, 0.951, 0.832, 0.419, 0.969, 0.353),
        "blaze" => (0.798, 0.995, 0.781, 0.44, 1.023, 0.307),
        _ => (0.709, 0.91, 0.662, 0.489, 0.927, 0.342),
    };
    let mut rect = |a: f32, b: f32, c: f32, d: f32, layer: f32, color: u32| {
        let map = |x: f32, t: f32| {
            let z = z0 + t * (z1 - z0);
            let h = h0 + (h1 - h0) * (z - s0) / (s1 - s0);
            v3(x, h + 0.008 + layer, z)
        };
        face(out, &[map(a, b), map(c, b), map(c, d), map(a, d)], V3::UP, color);
    };
    rect(-0.149, 0., 0.149, 1., 0., GOLD);
    rect(-0.14, 0.034, 0.14, 0.966, 0.003, INK);
    // Two digits are retained, including leading zeroes.
    const MASK: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
    for (digit, cx) in [(number / 10, -0.063), (number % 10, 0.063)] {
        for (bit, (a, b, c, d)) in [
            (-0.045, 0.105, 0.045, 0.215),
            (0.024, 0.21, 0.045, 0.45),
            (0.024, 0.55, 0.045, 0.79),
            (-0.045, 0.785, 0.045, 0.895),
            (-0.045, 0.55, -0.024, 0.79),
            (-0.045, 0.21, -0.024, 0.45),
            (-0.045, 0.445, 0.045, 0.555),
        ]
        .into_iter()
        .enumerate()
        {
            if MASK[digit as usize] & (1 << bit) != 0 {
                rect(cx + a, b, cx + c, d, 0.006, WHITE);
            }
        }
    }
}

fn vinyl(out: &mut CpuMesh, kit: &str, theme: Series) {
    let (width, offset, slope) = match kit {
        "gale" => (0.722, 0.01, 0.15),
        "blaze" => (0.732, 0.048, 0.36),
        _ => (0.691, 0., 0.19),
    };
    for s in [-1., 1.] {
        let mut patch = |xy: &[(f32, f32)], layer: f32, color: u32| {
            let pts: Vec<_> = xy
                .iter()
                .map(|&(u, v)| v3(s * (width + layer), 0.31 + v + slope * u, -offset - u))
                .collect();
            face(out, &pts, v3(s, 0., 0.), color);
        };
        patch(
            &[
                (-0.236, -0.055),
                (0.18, -0.06),
                (0.24, 0.017),
                (0.203, 0.06),
                (-0.18, 0.06),
            ],
            0.,
            INK,
        );
        match theme {
            Series::East => {
                for (x, y, r) in [(-0.087, -0.008, 0.038), (-0.029, 0.009, 0.046), (0.022, -0.011, 0.035)] {
                    let disc: Vec<_> = (0..8)
                        .map(|i| {
                            let a = i as f32 * TAU / 8.;
                            (x + r * a.cos(), y + r * a.sin())
                        })
                        .collect();
                    patch(&disc, 0.003, GOLD);
                }
                // A curling cloud and two tapered tails.
                for i in 0..9 {
                    let a = i as f32 * 0.46;
                    let curl = |angle: f32, width: f32| {
                        let radius = 0.036 - 0.005 * angle + width;
                        (-0.029 + radius * angle.cos(), 0.009 + radius * angle.sin())
                    };
                    patch(
                        &[curl(a, 0.), curl(a + 0.46, 0.), curl(a + 0.46, -0.009), curl(a, -0.009)],
                        0.006,
                        INK,
                    );
                }
                patch(
                    &[(-0.186, -0.033), (0.146, -0.033), (0.206, -0.007), (-0.125, -0.007)],
                    0.005,
                    GOLD,
                );
                patch(
                    &[(0.042, 0.012), (0.135, 0.013), (0.18, 0.041), (0.072, 0.041)],
                    0.004,
                    WHITE,
                );
            }
            Series::West => {
                for (i, y) in [-0.032, 0.006, 0.038].into_iter().enumerate() {
                    let end = [0.162, 0.202, 0.148][i];
                    patch(
                        &[
                            (-0.044, y - 0.012),
                            (end, y - 0.009),
                            (end - 0.035, y + 0.007),
                            (-0.013, y + 0.012),
                        ],
                        0.004,
                        if i == 0 { ICE } else { WHITE },
                    );
                }
                for i in 0..5 {
                    let pt = |r: f32, a: f32| (-0.111 + r * a.cos(), r * a.sin());
                    let a = PI * 0.5 + TAU * i as f32 / 5.;
                    patch(
                        &[
                            pt(0.052, a),
                            pt(0.024, a + PI / 5.),
                            (-0.111, 0.),
                            pt(0.024, a - PI / 5.),
                        ],
                        0.004,
                        WHITE,
                    );
                }
            }
            Series::Euro => {
                for i in 0..7 {
                    let x = -0.174 + 0.05 * i as f32;
                    let y = if i % 2 == 0 { 0. } else { -0.05 };
                    patch(
                        &[(x, y), (x + 0.05, y), (x + 0.058, y + 0.05), (x + 0.008, y + 0.05)],
                        0.004,
                        WHITE,
                    );
                }
            }
            Series::Fantasy => {
                for (i, c) in [0xF76CAC, 0xCD46F8, 0x846AFF, 0x5794FD, ICE].into_iter().enumerate() {
                    let x = i as f32 * 0.07 - 0.196;
                    let y = -0.049 + i as f32 * 0.007;
                    patch(
                        &[(x, y), (x + 0.063, y + 0.006), (x + 0.126, 0.043), (x + 0.068, 0.036)],
                        0.004,
                        c,
                    );
                }
            }
        }
    }
}

/// One vertex set each for 100 numbers and four vinyls. Only the index
/// ranges are combined, so selecting a new look never rebuilds GPU data.
pub(super) struct Decals {
    pub(super) gpu: GpuMesh,
    ranges: Vec<Range<usize>>,
}

impl Decals {
    fn atlas(kit: &str) -> (CpuMesh, Vec<Range<usize>>) {
        let mut mesh = CpuMesh::default();
        let mut group = |draw: &dyn Fn(&mut CpuMesh)| {
            draw(&mut mesh);
            std::mem::take(&mut mesh.indices)
        };
        let mut numbers = vec![vec![]];
        for n in 0..100 {
            numbers.push(group(&|m| plate(m, kit, n)));
        }
        let mut sides = vec![vec![]];
        for s in Series::ALL {
            sides.push(group(&|m| vinyl(m, kit, s)));
        }
        let mut spans = Vec::with_capacity(505);
        for body in &sides {
            for n in &numbers {
                let start = mesh.indices.len() / 3;
                mesh.indices.extend_from_slice(body);
                mesh.indices.extend_from_slice(n);
                spans.push(start..mesh.indices.len() / 3);
            }
        }
        (mesh, spans)
    }

    pub(super) fn load(id: &str) -> Result<Self, String> {
        let (mesh, ranges) = Self::atlas(id);
        Ok(Self {
            gpu: mesh.upload().ok_or("invalid decal sheet")?,
            ranges,
        })
    }
    pub(super) fn select(&self, look: Cosmetics) -> Range<usize> {
        let n = look.number.filter(|n| *n < 100).map_or(0, |i| i as usize + 1);
        self.ranges[look.vinyl.map_or(0, |s| s as usize + 1) * 101 + n].clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn helmet_shells_and_livery_spans_fit_the_static_draw_limits() {
        for series in Series::ALL {
            let body = helmet(series);
            assert!(
                (270..=420).contains(&body.tri_count()),
                "{} {}",
                series.item_id(true),
                body.tri_count()
            );
            assert!(body.texcoords.iter().all(|uv| uv[0] < 0.));
            assert!(
                body.positions
                    .iter()
                    .all(|[x, y, z]| x.abs() > 0.24 || *y > 0.10 || *z < 0.),
                "eye opening"
            );
            assert!(body.normals.iter().flatten().all(|n| n.is_finite()));
            assert!(body.indices.iter().all(|&i| (i as usize) < body.positions.len()));
        }
        for kit in ["aurora", "gale", "blaze"] {
            let (body, spans) = Decals::atlas(kit);
            assert_eq!(spans.len(), 505);
            assert!(spans[0].is_empty());
            assert!(spans
                .iter()
                .skip(1)
                .all(|r| !r.is_empty() && r.len() <= 128 && r.end <= body.tri_count()));
            assert!(body.positions.len() < u16::MAX as usize);
            assert!(body.indices.iter().all(|&i| (i as usize) < body.positions.len()));
            assert_eq!(spans[89].len(), 32); // 88 has seven segments per digit, plus face and border.
        }
    }
}
