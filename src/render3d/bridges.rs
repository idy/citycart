//! Track-relative bridge spans. The deck follows the existing banked spline.

use super::{push_quad, CpuMesh};
use crate::m3::{v3, V3};
use crate::registry::{BridgeSpan, BridgeStyle};
use crate::track::{TrackGeom, TrackSeg};

type Paint = [u8; 4];
const RED: Paint = [196, 64, 41, 255];
const RED_LIGHT: Paint = [249, 122, 70, 255];
const CREAM: Paint = [235, 216, 176, 255];
const STEEL: Paint = [46, 88, 104, 255];
const TURQUOISE: Paint = [72, 148, 144, 255];

/// Tree line seen across the water. Each stand has a continuous dark base
/// and a second row of sunlit crowns, so its outline survives at small sizes.
pub(super) fn embankment(mesh: &mut CpuMesh, x: f32, start: f32, end: f32) {
    let n = ((end - start) / 7.5).round().max(1.0) as usize;
    let point = |i: usize, y: f32| v3(x, y, start + (end - start) * i as f32 / n as f32);
    let height = |i: usize| 3.4 + ((i * 17 + i * i * 11) % 13) as f32 * 0.20;
    let face = v3(1.0, 0.0, 0.0);
    for i in 0..n {
        let a = point(i, -0.25);
        let b = point(i + 1, -0.25);
        let c = point(i + 1, height(i + 1));
        let d = point(i, height(i));
        let top = if i % 3 == 0 {
            [89, 135, 100, 255]
        } else {
            [61, 112, 90, 255]
        };
        let base = mesh.colors.len();
        push_quad(mesh, b, a, d, c, face, top);
        mesh.colors[base..base + 2].fill([34, 75, 76, 255]);
        let crest = d.lerp(c, 0.5) + V3::UP * 1.25;
        push_quad(mesh, c, d, d.lerp(crest, 0.7), crest.lerp(c, 0.28), face, top);
    }
}

/// A rectangular member, open at joints. Keep its upper face level on slopes.
fn beam(mesh: &mut CpuMesh, a: V3, b: V3, radius: f32, paint: Paint) {
    let axis = (b - a).norm();
    let side = if axis.y.abs() > 0.99 {
        v3(1.0, 0.0, 0.0)
    } else {
        axis.cross(V3::UP).norm()
    };
    let up = axis.cross(side).norm();
    for normal in [side, up, -side, -up] {
        let offset = normal * radius;
        let across = axis.cross(normal) * radius;
        push_quad(
            mesh,
            a + offset - across,
            a + offset + across,
            b + offset + across,
            b + offset - across,
            normal,
            paint,
        );
    }
}

fn edge(track: &TrackGeom, s: f32, side: f32) -> V3 {
    let seg = track.sample(s);
    seg.pos + seg.right * (side * (seg.half_width + 2.3))
}

/// The promenade follows the outside edge of the elevated sidewalk. Keep it
/// below the driver's sightline through the bends on the eastern riverbank.
pub(super) fn quay(mesh: &mut CpuMesh, a: TrackSeg, b: TrackSeg, post: bool) {
    let edge = |s: TrackSeg| s.pos + s.right * (s.half_width + 4.65) + s.up * 0.22;
    let a = edge(a);
    let b = edge(b);
    let normal = (b - a).cross(V3::UP).norm();
    push_quad(mesh, a, b, v3(b.x, -1.6, b.z), v3(a.x, -1.6, a.z), -normal, STEEL);
    let rise = V3::UP * 0.84;
    let thickness = V3::UP * 0.18;
    push_quad(
        mesh,
        a + rise,
        b + rise,
        b + rise - thickness,
        a + rise - thickness,
        -normal,
        CREAM,
    );
    let strip = normal * 0.19;
    push_quad(
        mesh,
        a + rise - strip,
        b + rise - strip,
        b + rise + strip,
        a + rise + strip,
        V3::UP,
        CREAM,
    );
    if post {
        beam(mesh, a - V3::UP * 0.12, a + V3::UP * 1.02, 0.16, STEEL);
    }
}

/// Low concrete crash rail and a metal cap along exposed high decks.
/// No vertical wall to the ground: the road below can cross freely.
pub(super) fn parapet(mesh:&mut CpuMesh,a:TrackSeg,b:TrackSeg,side:f32,index:usize,night:bool){
    let edge=|p:TrackSeg| p.pos+p.right*(side*(p.half_width+1.28))+p.up*0.21;
    let (p,q)=(edge(a),edge(b));
    let face=-a.right*side;
    let slab=if night{[53,77,102,255]}else{[143,147,140,255]};
    let strip=if night{[255,186,85,255]}else{[48,112,128,255]};
    let quad=|m:&mut CpuMesh,c:[V3;4],n:V3,col:Paint|{
        if (c[1]-c[0]).cross(c[2]-c[0]).dot(n)>0. {
            push_quad(m,c[0],c[1],c[2],c[3],n,col);
        }else{
            push_quad(m,c[3],c[2],c[1],c[0],n,col);
        }
    };
    let (u,v)=(a.up,b.up);
    quad(mesh,[p,q,q+v*0.44,p+u*0.44],face,slab);
    quad(mesh,[p+u*0.44,q+v*0.44,q+v*0.5+face*0.065,p+u*0.5+face*0.065],face,strip);
    quad(mesh,[p+u*0.5+face*0.065,q+v*0.5+face*0.065,q+v*0.5-face*0.23,p+u*0.5-face*0.23],u,CREAM);
    quad(mesh,[p+u*0.87,q+v*0.87,q+v*0.96,p+u*0.96],face,CREAM);
    quad(mesh,[p+u*0.96,q+v*0.96,q+v*0.96-face*0.13,p+u*0.96-face*0.13],u,STEEL);
    if index%2==0{
        beam(mesh,p+u*0.42,p+u*0.98,0.075,STEEL);
        let f=p+u*0.68+face*0.082;
        quad(mesh,[f-a.fwd*0.105,f+a.fwd*0.105,f+a.fwd*0.105+u*0.18,f-a.fwd*0.105+u*0.18],face,[255,179,50,255]);
    }
}

fn cable_span(mesh: &mut CpuMesh, track: &TrackGeom, start: f32, length: f32) {
    for pier in [0.28, 0.72] {
        let s = start + pier * length;
        let seg = track.sample(s);
        let crown = seg.pos + V3::UP * 21.0;
        for side in [-1.0, 1.0] {
            let foot = edge(track, s, side);
            let top = crown + seg.right * (side * 6.9);
            let heel = foot - V3::UP * 1.2;
            let tip = top + V3::UP * 1.0;
            beam(mesh, v3(foot.x, -2.0, foot.z), heel, 0.95, STEEL);
            beam(mesh, heel, tip, 0.72, RED);
            beam(mesh, heel - seg.fwd * 0.84, tip - seg.fwd * 0.84, 0.15, RED_LIGHT);
            beam(mesh, foot, foot + V3::UP * 2.4, 0.95, STEEL);
            for (z,rise,radius,paint) in [(0.0,0.42,1.24,STEEL),(0.42,0.22,1.15,CREAM),(2.18,0.22,1.01,RED_LIGHT)]{
                beam(mesh,foot+V3::UP*z,foot+V3::UP*(z+rise),radius,paint);
            }
            beam(mesh, top, tip, 0.86, CREAM);
            // The stays fan to the outside of the carriageway on each bank.
            for direction in [-1.0, 1.0] {
                for i in 1..=4 {
                    let anchor_s = s + direction * length * (0.037 * i as f32 + 0.035);
                    let anchor = edge(track, anchor_s, side) + V3::UP * 0.86;
                    let attach = heel.lerp(tip, 0.64 + i as f32 * 0.065);
                    beam(mesh, anchor, attach, 0.095, CREAM);
                    let cable=(attach-anchor).norm();
                    beam(mesh,anchor-cable*0.2,anchor+cable*0.7,0.19,STEEL);
                    beam(mesh,anchor+cable*0.7,anchor+cable*0.95,0.15,RED_LIGHT);
                }
            }
        }
        beam(mesh, crown - seg.right * 6.9, crown + seg.right * 6.9, 0.66, RED);
        let cross = crown - V3::UP * 7.3;
        beam(mesh, cross - seg.right * 8.1, cross + seg.right * 8.1, 0.36, RED);
    }
}

fn truss_span(mesh: &mut CpuMesh, track: &TrackGeom, start: f32, length: f32) {
    let bays = 10;
    for i in 0..bays {
        let t = i as f32 / bays as f32;
        let next = (i + 1) as f32 / bays as f32;
        let height = |u: f32| 6.4 + 4.8 * (u * std::f32::consts::PI).sin();
        let upper = |u: f32, side| edge(track, start + length * u, side) + V3::UP * height(u);
        if i % 2 == 0 {
            beam(mesh, upper(t, -1.0), upper(t, 1.0), 0.26, STEEL);
        }
        for side in [-1.0, 1.0] {
            let base = edge(track, start + length * t, side);
            let head = upper(t, side);
            let end = upper(next, side);
            beam(mesh, head, end, 0.42, TURQUOISE);
            beam(mesh, base, head, 0.24, STEEL);
            let foot = edge(track, start + length * next, side);
            if i % 2 == 0 {
                beam(mesh, head, foot, 0.15, TURQUOISE);
            } else {
                beam(mesh, base, end, 0.15, TURQUOISE);
            }
            if i == bays - 1 {
                beam(mesh, foot, end, 0.24, STEEL);
            }
        }
    }
    beam(
        mesh,
        edge(track, start + length, -1.0) + V3::UP * 6.4,
        edge(track, start + length, 1.0) + V3::UP * 6.4,
        0.26,
        STEEL,
    );
}

pub(super) fn structure(track: &TrackGeom, span: &BridgeSpan) -> CpuMesh {
    let start = span.start * track.total_len;
    let length = (span.end - span.start) * track.total_len;
    let mut mesh = CpuMesh::default();
    match span.style {
        BridgeStyle::Cable => cable_span(&mut mesh, track, start, length),
        BridgeStyle::Truss => truss_span(&mut mesh, track, start, length),
        // Suspension towers and anchor cables are city-specific authored GLBs.
        BridgeStyle::Suspension => {},
    }
    let bays = (length / 9.0).ceil().clamp(1.0, 128.0) as usize;
    for side in [-1.0, 1.0] {
        let foot = |i: usize| edge(track, start + length * i as f32 / bays as f32, side);
        for i in 0..bays {
            let a = foot(i);
            let b = foot(i + 1);
            beam(&mut mesh, a, a + V3::UP * 1.30, 0.105, STEEL);
            beam(&mut mesh, a + V3::UP * 1.30, b + V3::UP * 1.30, 0.10, CREAM);
            let face=track.sample(start+length*i as f32/bays as f32).right * -side;
            let u=V3::UP;
            let (l,r)=if side>0.0{(a,b)}else{(b,a)};
            push_quad(&mut mesh,l+u*0.23,r+u*0.23,r+u*0.63,l+u*0.63,face,STEEL);
            push_quad(&mut mesh,l+u*0.63,r+u*0.63,r+u*0.72,l+u*0.72,face,CREAM);
            if i==0 || i==bays-1 {
                let point=if i==0{a}else{b};
                beam(&mut mesh,point,point+u*1.45,0.21,RED_LIGHT);
                beam(&mut mesh,point+u*1.14,point+u*1.31,0.22,CREAM);
            }
        }
    }
    mesh
}
