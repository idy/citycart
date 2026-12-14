//! Static, material-batched scenery. A race retains the active city's VBOs
//! and texture set; the source GLBs are released immediately after baking.
use super::{Bounds, CpuMesh, GpuMesh, RaceView, Renderer3D};
use crate::glb::load_static_cpu_glb;
use crate::m3::{rgb, M4};
use crate::registry::BuildingKitDef;
use crate::track::BuildingPlacement;
use std::collections::HashMap;

pub(super) fn blocks(kit:&BuildingKitDef, placements:&[BuildingPlacement], lod:bool)->HashMap<String,CpuMesh>{
    let mut result=HashMap::new();
    for b in &kit.blocks{
        if !placements.iter().any(|p|p.block_id==b.id) {continue}
        let path=kit.dir.join(&b.glb);
        match load_static_cpu_glb(&path) {
            Ok(m)=>{result.insert(b.id.clone(),m);},
            Err(e)=>eprintln!("Missing building {}: {e}",b.id),
        }
        if lod && b.role=="landmark" {
            let far=path.with_file_name(format!("{}_far.glb",b.id));
            if far.is_file(){
                if let Ok(m)=load_static_cpu_glb(&far){result.insert(format!("{}_far",b.id),m);}
            }
        }
    }
    result
}

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) enum Kind {Street,Bridge,Landmark,Backdrop}

pub(super) struct Chunk {
    bounds:Bounds,
    near:GpuMesh,
    far:Option<GpuMesh>,
    kind:Kind
}

impl Chunk {
    pub fn bake(cpu:&CpuMesh,far:Option<&CpuMesh>,kind:Kind)->Option<Self>{
        Some(Self{bounds:Bounds::of(cpu),near:cpu.upload()?,far:far.and_then(CpuMesh::upload),kind})
    }

    fn distance(&self,view:&RaceView)->f32{
        let v=self.bounds.center-view.eye;
        let r=self.bounds.half;
        // Nearest point on the AABB, so a long bridge stays in its near
        // representation when the camera is only a few metres from a pier.
        let x=(v.x.abs()-r.x).max(0.);
        let y=(v.y.abs()-r.y).max(0.);
        let z=(v.z.abs()-r.z).max(0.);
        (x*x+y*y+z*z).sqrt()
    }
}

#[derive(Clone,Copy)]
pub(super) struct Visible {
    id:usize,
    distance:f32,
    priority:f32
}

impl Renderer3D {
    // Render scenery after opaque vehicles and before the ghost, then the
    // translucent FX pass. The vehicle and gate costs are known exactly here.
    pub(super) fn draw_city(&mut self,view:&RaceView,ghost:bool) {
        let Some(track)=self.baked.as_ref() else {return};
        let pal=track.palette_tex.as_ref().map_or(self.white_tex.tex,|p|p.tex);
        let mut visible=std::mem::take(&mut self.visible_city);
        visible.clear();
        let mobile=self.handheld_mode;
        for (id,chunk) in track.building_chunks.iter().enumerate(){
            let reach=match chunk.kind{
                Kind::Street=>if mobile {92.} else {300.},
                Kind::Bridge=>if mobile {195.}else{360.},
                Kind::Landmark=>if mobile {288.}else{440.},
                Kind::Backdrop=>if mobile {151.}else{350.}
            };
            if view.sees(chunk.bounds,reach) {
                let distance=chunk.distance(view);
                let priority=match chunk.kind{
                    Kind::Landmark=>distance*0.21,
                    Kind::Bridge=>distance*0.49,
                    Kind::Backdrop=>distance*1.6,
                    Kind::Street=>distance,
                };
                visible.push(Visible{id,distance,priority});
            }
        }
        visible.sort_unstable_by(|a,b|a.priority.total_cmp(&b.priority).then(a.id.cmp(&b.id)));
        // Reserve the single FX batch (96 skid ribbons, up to 110 two-quad
        // particles, four contact patches and exhausts) and a two-draw ghost.
        let glass = track.glass.as_ref().map_or(0, |g| g.tris);
        let fx = 880 + super::district::MAX_QUADS * 2;
        let mut tris=if mobile {21_999usize.saturating_sub(self.last_tris+fx+glass+if ghost{1850}else{0})} else {usize::MAX};
        let slots=if mobile {34usize.saturating_sub(self.last_draws+1+usize::from(glass > 0)+if ghost{2}else{0})} else {usize::MAX};
        let selected=&visible[..slots.min(visible.len())];
        // Reserve room for the other silhouettes before spending extra
        // triangles on a tower's clock face or window recesses.
        let mut reserved=0;
        if mobile {
            for entry in selected{
                let chunk=&track.building_chunks[entry.id];
                if let Some(far)=&chunk.far {reserved+=far.tris;}
            }
        }
        for entry in selected{
            let chunk=&self.baked.as_ref().unwrap().building_chunks[entry.id];
            let mesh=if let Some(far)=&chunk.far{
                reserved-=far.tris;
                if entry.distance>76. || chunk.near.tris+reserved>tris {far} else {&chunk.near}
            }else{&chunk.near};
            if mesh.tris+reserved>tris {continue}
            tris-=mesh.tris;
            self.draw_raw(mesh.mesh,mesh.tris,pal,rgb(0xffffff),M4::IDENTITY);
        }
        self.visible_city=visible;
        self.draw_glass();
    }
}
