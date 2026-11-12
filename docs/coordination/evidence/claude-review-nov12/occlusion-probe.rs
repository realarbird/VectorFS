//! The airport's lights through temporal upscaling: from the final approach at night, with the view
//! held, the lamps rendered at three quarters of the output's size show as many lit pixels as at
//! full size and settle as still.

use std::sync::Arc;

use vfs_airport::AirportPass;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::types::{TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface};
use vfs_render::glam::DVec3;
use vfs_render::{Capture, Exposure, FrameInputs};
use vfs_world::airports::find_airport;

#[derive(Debug)]
struct Flat;

const GROUND: f64 = 1_950.0;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

impl TerrainSampler for Flat {
    fn sample(&self, _lat: f64, _lon: f64) -> TerrainSample {
        TerrainSample {
            height_ellipsoid: GROUND,
            height_msl: GROUND,
            normal: [0.0, 0.0, 1.0],
            friction: 0.42,
            surface: TerrainSurface::Grass,
            quality: TerrainQuality::Dem,
            tile_key: String::new(),
            patch_hash: String::new(),
        }
    }
    fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
        0.0
    }
    fn ready(&self, _lat: f64, _lon: f64) -> bool {
        true
    }
}


use vfs_render::{GeometryPass,FrameView,depth_state,gbuffer_targets};
struct Screen { pipeline: wgpu::RenderPipeline }
impl Screen {
 fn new(gpu:&vfs_render::Gpu,layout:&wgpu::BindGroupLayout)->Self {
 let shader=gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {label:Some("codex opaque screen"),source:wgpu::ShaderSource::Wgsl(r#"
struct Out { @builtin(position) clip: vec4f }
struct GBuffer { @location(0) albedo: vec4f, @location(1) normal:vec4f, @location(2) motion:vec2f, @location(3) emissive:vec4f }
@vertex fn vs_main(@builtin(vertex_index) i:u32)->Out {
 let uv=vec2f(f32((i<<1u)&2u),f32(i&2u));
 return Out(vec4f(uv*2.0-1.0,0.05/2800.0,1.0));
}
@fragment fn fs_main()->GBuffer { return GBuffer(vec4f(0.0,0.0,0.0,1.0),vec4f(1.0,0.0,0.0,1.0),vec2f(0.0),vec4f(0.0)); }
"#.into())});
 let layout=gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {label:None,bind_group_layouts:&[Some(layout)],immediate_size:0});
 let pipeline=gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
 label:Some("codex opaque screen"),layout:Some(&layout),
 vertex:wgpu::VertexState {module:&shader,entry_point:Some("vs_main"),compilation_options:Default::default(),buffers:&[]},
 fragment:Some(wgpu::FragmentState {module:&shader,entry_point:Some("fs_main"),compilation_options:Default::default(),targets:&gbuffer_targets()}),
 primitive:Default::default(),depth_stencil:Some(depth_state()),multisample:Default::default(),multiview_mask:None,cache:None});
 Self {pipeline}
 }
}
impl GeometryPass for Screen {
 fn prepare(&mut self,_:&vfs_render::Gpu,_:&FrameView){}
 fn draw(&self,pass:&mut wgpu::RenderPass<'_>){pass.set_pipeline(&self.pipeline);pass.draw(0..3,0..1);}
}
#[test]
fn an_opaque_screen_hides_the_far_half_runway_lights() {
 let mut capture=Capture::new(WIDTH,HEIGHT).expect("a real adapter is REQUIRED for this probe");
 eprintln!("adapter {:?}",capture.gpu().adapter.get_info());
 let mut controller=None;
 capture.add_pass_with(|gpu,layout| {let pass=AirportPass::new(gpu,layout);controller=Some(pass.controller());Box::new(pass)});
 capture.add_pass_with(|gpu,layout| Box::new(Screen::new(gpu,layout)));
 let controller=controller.unwrap();controller.set_surface(Arc::new(Flat));
 let airport=find_airport("KJAC").unwrap();let r=airport.runways.iter().find(|r|r.id=="19").unwrap().clone();
 controller.set_airport(Some(airport),Some("19".into()));
 let [_,_,down]=ned_basis(r.lat,r.lon).map(DVec3::from_array);
 let threshold=DVec3::from(to_ecef(r.lat,r.lon,GROUND));
 let along=(DVec3::from(to_ecef(r.end_lat,r.end_lon,GROUND))-threshold).normalize();
 let eye=threshold-along*2000.0-down*2000.0*3f64.to_radians().tan();
 let middle=threshold+along*(0.5*r.length);let forward=(middle-eye).normalize();
 let up=(-down-forward*forward.dot(-down)).normalize();
 eprintln!("runway length {} middle forward depth {}",r.length,(middle-eye).dot(forward));
 let inputs=FrameInputs {eye_ecef:eye,forward:forward.as_vec3(),up:up.as_vec3(),fov_y:30f32.to_radians(),sun:(down*0.5+along).normalize().as_vec3(),exposure:Exposure::Manual(0.18*8192.0),dt:1.0/60.0};
 capture.frame(&inputs).unwrap();let pixels=capture.frame(&inputs).unwrap();
 let lit=(100..120).filter(|&y|(159..=161).any(|x|pixels[(y*320+x)*4..][..3].iter().any(|&c|c>60))).count();
 eprintln!("far half rows lit through a nearer opaque screen: {lit}");
 assert_eq!(lit,0,"centreline lights leaked through an opaque screen");
}
