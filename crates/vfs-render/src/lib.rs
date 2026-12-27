//! wgpu device, frame graph and every render pass: terrain, sky, clouds, water, PBR and post.

mod atmosphere;
mod capture;
mod cloud_noise;
mod clouds;
mod forward_light;
mod frame;
mod glow;
mod gpu;
mod ground;
mod hot;
mod lamp_pools;
mod lamps;
mod occlusion;
mod pace;
mod post;
mod precipitation;
mod reflections;
mod renderer;
mod shadow;
mod snow_map;
mod stand_in;
mod stars;
mod taa;
mod timing;

pub use capture::{CAPTURE_FORMAT, Capture};
pub use clouds::{CloudAbove, CloudLayer};
pub use frame::{
    CascadeViews, DEPTH_COMPARE, DEPTH_FORMAT, FOG_WGSL, FORWARD_WGSL, FrameView, GBUFFER_ALBEDO,
    GBUFFER_EMISSIVE, GBUFFER_MOTION, GBUFFER_NORMAL, GeometryPass, NITS_PER_UNIT, OverlayPass, VIEW_WGSL,
    decal_depth_state, decal_layout, decal_target, depth_state, forward_layout, gbuffer_targets,
    lamp_light_layout, lamp_light_target, transparent_depth_state, transparent_target, wet_decal_layout,
    wet_decal_targets,
};
pub use glam;
pub use gpu::{Gpu, NoAdapter, Presenter, smoke_test};
pub use ground::ReferenceGround;
pub use hot::{Hot, Reloads, Shader, Source, embedded};
pub use lamp_pools::{
    GROUND_REFLECTANCE, LAMP_POOLS_WGSL, POOL_REACH, PoolLamp, Uplight, lamp_pipelines, lamp_pool_constants,
    lamp_spread, peak_candela,
};
pub use lamps::{Hood, Lamp, MAX_LAMPS, SPRITE_PROFILE};
pub use pace::{Pace, allowance};
pub use post::Exposure;
pub use renderer::{CLOCK_WRAP_S, FrameInputs, HDR_FORMAT, MIN_RENDER_SCALE, PassSlot, Renderer};
pub use shadow::{
    CASCADE_SIZE, CASCADE_SPLITS, SHADOW_FORMAT, SHADOW_SIZE, ShadowFocus, ShadowTarget, cascade,
};
pub use snow_map::{SNOW_MAP_WGSL, SnowGrid, view_layout};
