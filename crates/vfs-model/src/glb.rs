//! Zero-`unsafe` glTF 2.0 binary (`.glb`) parser, embedded PNG texture decoder, tangent generator,
//! and hierarchical scene-node evaluator.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use serde::Deserialize;
use thiserror::Error;

use crate::joints::{JointKind, JointName, JointValues};

/// Maximum `.glb` file size accepted before reading (`256 MiB`).
pub const MAX_GLB_BYTES: u64 = 256 * 1024 * 1024;

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const GLB_VERSION_2: u32 = 2;
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"

const COMPONENT_UNSIGNED_BYTE: u32 = 5121;
const COMPONENT_UNSIGNED_SHORT: u32 = 5123;
const COMPONENT_UNSIGNED_INT: u32 = 5125;
const COMPONENT_FLOAT: u32 = 5126;

const MODE_TRIANGLES: u32 = 4;

#[derive(Debug, Error)]
pub enum ModelError {
    #[error("failed to read GLB file {path}: {source}")]
    Io { path: String, source: std::io::Error },
    #[error("GLB file {path} is {size} bytes, exceeding the {max}-byte (256 MiB) limit")]
    FileTooLarge { path: String, size: u64, max: u64 },
    #[error("invalid GLB header: {0}")]
    InvalidHeader(&'static str),
    #[error("invalid glTF JSON chunk: {0}")]
    Json(#[from] serde_json::Error),
    #[error("missing binary buffer chunk in GLB")]
    MissingBinaryChunk,
    #[error("glTF buffer view {0} out of bounds")]
    BufferViewOutOfBounds(usize),
    #[error("glTF accessor {0} out of bounds or unsupported format ({1})")]
    InvalidAccessor(usize, &'static str),
    #[error("glTF mesh '{0}' primitive is missing POSITION attribute")]
    MissingPositionAttribute(String),
    #[error("unsupported primitive topology mode {0} (only TRIANGLES=4 is supported)")]
    UnsupportedPrimitiveMode(u32),
    #[error("failed to decode embedded PNG image '{name}': {source}")]
    PngDecode { name: String, source: png::DecodingError },
    #[error("embedded PNG image '{name}' has invalid or excessive dimensions ({width}x{height})")]
    InvalidImageDimensions { name: String, width: u32, height: u32 },
    #[error("texture '{name}' ({width}x{height}) exceeds device max_texture_dimension_2d ({max_dimension})")]
    TextureTooLarge { name: String, width: u32, height: u32, max_dimension: u32 },
    #[error("GPU buffer '{label}' ({size} bytes) exceeds device max_buffer_size ({max_size})")]
    BufferTooLarge { label: String, size: u64, max_size: u64 },
    #[error("cycle or invalid node index {0} in glTF node hierarchy")]
    InvalidNodeHierarchy(usize),
    #[error("unsupported texture transform on material '{material}': {reason}")]
    UnsupportedTextureTransform { material: String, reason: &'static str },
}

/// GPU-ready vertex in local mesh coordinates (Model space: `+X` forward, `+Y` up, `+Z` right).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct ModelVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// `xyz`: unit tangent in local mesh space, `w`: bitangent handedness sign (`+1.0` or `-1.0`).
    pub tangent: [f32; 4],
}

/// Alpha rendering mode for a glTF material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlphaMode {
    Opaque = 0,
    Mask = 1,
    Blend = 2,
}

/// Parsed metallic-roughness PBR material factors and optional texture indices into [`GlbAsset::images`].
#[derive(Debug, Clone)]
pub struct ModelMaterial {
    pub name: String,
    pub base_color_factor: [f32; 4],
    pub metallic_factor: f32,
    pub roughness_factor: f32,
    pub emissive_factor: [f32; 3],
    pub normal_scale: f32,
    pub occlusion_strength: f32,
    pub alpha_mode: AlphaMode,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub base_color_image: Option<usize>,
    pub metallic_roughness_image: Option<usize>,
    pub occlusion_image: Option<usize>,
    pub normal_image: Option<usize>,
    pub emissive_image: Option<usize>,
}

impl Default for ModelMaterial {
    fn default() -> Self {
        Self {
            name: "default".to_owned(),
            base_color_factor: [1.0, 1.0, 1.0, 1.0],
            metallic_factor: 0.0,
            roughness_factor: 0.5,
            emissive_factor: [0.0, 0.0, 0.0],
            normal_scale: 1.0,
            occlusion_strength: 1.0,
            alpha_mode: AlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            base_color_image: None,
            metallic_roughness_image: None,
            occlusion_image: None,
            normal_image: None,
            emissive_image: None,
        }
    }
}

/// Decoded RGBA8 image embedded in the GLB binary chunk.
#[derive(Debug, Clone)]
pub struct DecodedImage {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
}

/// One indexed triangle primitive belonging to a [`ModelMesh`].
#[derive(Debug, Clone)]
pub struct ModelPrimitive {
    pub vertices: Vec<ModelVertex>,
    pub indices: Vec<u32>,
    pub material_index: usize,
}

#[derive(Debug, Clone)]
pub struct ModelMesh {
    pub name: String,
    pub primitives: Vec<ModelPrimitive>,
}

/// Articulation metadata attached to a node whose name matches a [`JointName`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodeJoint {
    pub name: JointName,
    pub axis: Vec3,
    pub kind: JointKind,
}

#[derive(Debug, Clone)]
pub struct ModelNode {
    pub name: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub mesh_index: Option<usize>,
    pub base_translation: Vec3,
    pub base_rotation: Quat,
    pub base_scale: Vec3,
    pub joint: Option<NodeJoint>,
}

/// Parsed CPU representation of a glTF 2.0 `.glb` asset.
#[derive(Debug, Clone)]
pub struct GlbAsset {
    pub name: String,
    pub nodes: Vec<ModelNode>,
    /// Topological node order (parents always precede children).
    pub topological_order: Vec<usize>,
    pub meshes: Vec<ModelMesh>,
    pub materials: Vec<ModelMaterial>,
    pub images: Vec<DecodedImage>,
    /// Map from [`JointName`] to node index in `self.nodes`.
    pub joints: BTreeMap<JointName, usize>,
}

impl GlbAsset {
    /// Reads and parses a `.glb` file from disk, refusing files over [`MAX_GLB_BYTES`] (`256 MiB`)
    /// before reading.
    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self, ModelError> {
        let path_ref = path.as_ref();
        let path_display = path_ref.display().to_string();
        let file = fs::File::open(path_ref)
            .map_err(|source| ModelError::Io { path: path_display.clone(), source })?;
        let metadata =
            file.metadata().map_err(|source| ModelError::Io { path: path_display.clone(), source })?;
        if metadata.len() > MAX_GLB_BYTES {
            return Err(ModelError::FileTooLarge {
                path: path_display,
                size: metadata.len(),
                max: MAX_GLB_BYTES,
            });
        }
        let cap = usize::try_from(metadata.len()).unwrap_or(0).min(MAX_GLB_BYTES as usize);
        let mut bytes = Vec::with_capacity(cap);
        file.take(MAX_GLB_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|source| ModelError::Io { path: path_display.clone(), source })?;
        if bytes.len() as u64 > MAX_GLB_BYTES {
            return Err(ModelError::FileTooLarge {
                path: path_display,
                size: bytes.len() as u64,
                max: MAX_GLB_BYTES,
            });
        }
        let mut asset = Self::from_slice(&bytes)?;
        if let Some(file_name) = path_ref.file_name().and_then(|n| n.to_str()).filter(|s| !s.is_empty()) {
            asset.name = file_name.to_owned();
        } else if !path_display.is_empty() {
            asset.name = path_display;
        }
        Ok(asset)
    }

    /// Parses a `.glb` byte slice in memory.
    pub fn from_slice(bytes: &[u8]) -> Result<Self, ModelError> {
        if bytes.len() as u64 > MAX_GLB_BYTES {
            return Err(ModelError::FileTooLarge {
                path: "<memory>".to_owned(),
                size: bytes.len() as u64,
                max: MAX_GLB_BYTES,
            });
        }
        if bytes.len() < 20 {
            return Err(ModelError::InvalidHeader("file shorter than 20 bytes"));
        }
        let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let total_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        if magic != GLB_MAGIC {
            return Err(ModelError::InvalidHeader("magic is not 'glTF'"));
        }
        if version != GLB_VERSION_2 {
            return Err(ModelError::InvalidHeader("unsupported glTF version (expected 2)"));
        }
        if total_len > bytes.len() {
            return Err(ModelError::InvalidHeader("declared GLB length exceeds byte slice"));
        }

        let mut offset = 12usize;
        let mut json_slice: Option<&[u8]> = None;
        let mut bin_slice: Option<&[u8]> = None;

        while offset + 8 <= total_len {
            let chunk_len =
                u32::from_le_bytes([bytes[offset], bytes[offset + 1], bytes[offset + 2], bytes[offset + 3]])
                    as usize;
            let chunk_type = u32::from_le_bytes([
                bytes[offset + 4],
                bytes[offset + 5],
                bytes[offset + 6],
                bytes[offset + 7],
            ]);
            offset += 8;
            let chunk_end =
                offset.checked_add(chunk_len).ok_or(ModelError::InvalidHeader("chunk length overflow"))?;
            if chunk_end > total_len {
                return Err(ModelError::InvalidHeader("chunk extends past end of GLB"));
            }
            let data = &bytes[offset..chunk_end];
            match chunk_type {
                CHUNK_JSON if json_slice.is_none() => json_slice = Some(data),
                CHUNK_BIN if bin_slice.is_none() => bin_slice = Some(data),
                _ => {}
            }
            offset = chunk_end;
        }

        let json_bytes = json_slice.ok_or(ModelError::InvalidHeader("missing JSON chunk"))?;
        let root: RawGltf = serde_json::from_slice(json_bytes)?;
        let bin = bin_slice.unwrap_or(&[]);
        if !root.buffer_views.is_empty() && bin.is_empty() {
            return Err(ModelError::MissingBinaryChunk);
        }

        let images = decode_images(&root, bin)?;
        let materials = parse_materials(&root)?;
        let meshes = parse_meshes(&root, bin)?;
        let (nodes, topological_order, joints) = parse_nodes(&root)?;
        let name = root
            .scene
            .and_then(|s| root.scenes.get(s))
            .or_else(|| root.scenes.first())
            .and_then(|s| s.name.as_deref())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| meshes.first().map(|m| m.name.clone()))
            .unwrap_or_else(|| "glb".to_owned());

        Ok(Self { name, nodes, topological_order, meshes, materials, images, joints })
    }

    /// The middle of the bounds of every mesh on a node whose name starts with `prefix`, in Model
    /// space with the joints at rest, or `None` if there is none: where a lamp's lens is drawn.
    pub fn centre_of(&self, prefix: &str) -> Option<Vec3> {
        let matrices = self.evaluate_node_matrices(&JointValues::default());
        let mut bounds: Option<(Vec3, Vec3)> = None;
        for (index, node) in self.nodes.iter().enumerate() {
            if !node.name.starts_with(prefix) {
                continue;
            }
            let Some(mesh) = node.mesh_index.and_then(|mesh| self.meshes.get(mesh)) else { continue };
            for vertex in mesh.primitives.iter().flat_map(|primitive| &primitive.vertices) {
                let p = matrices[index].transform_point3(Vec3::from(vertex.position));
                bounds = Some(bounds.map_or((p, p), |(lo, hi)| (lo.min(p), hi.max(p))));
            }
        }
        bounds.map(|(lo, hi)| (lo + hi) * 0.5)
    }

    /// Evaluates every node's transform in Model space (`+X` forward, `+Y` up, `+Z` right) for the
    /// given [`JointValues`].
    pub fn evaluate_node_matrices(&self, joints: &JointValues) -> Vec<Mat4> {
        let mut world = vec![Mat4::IDENTITY; self.nodes.len()];
        for &node_idx in &self.topological_order {
            let node = &self.nodes[node_idx];
            let mut translation = node.base_translation;
            let mut rotation = node.base_rotation;
            let scale = node.base_scale;

            if let Some(joint) = &node.joint {
                let raw_val = joints.get(joint.name);
                let value = if raw_val.is_finite() { raw_val } else { 0.0 };
                match joint.kind {
                    JointKind::Revolute => {
                        rotation *= Quat::from_axis_angle(joint.axis, value);
                    }
                    JointKind::Prismatic { max_travel_m } => {
                        translation += joint.axis * value.clamp(-max_travel_m, max_travel_m);
                    }
                    JointKind::Compound => {
                        rotation *= Quat::from_axis_angle(joint.axis, value);
                        let pitch_offset = joints.yoke_pitch_offset();
                        if pitch_offset.is_finite() {
                            translation.x += pitch_offset;
                        }
                    }
                }
            } else if let Some(part) = joints.part(&node.name).filter(|part| part.amount.is_finite()) {
                if part.slide {
                    translation += part.axis * part.amount;
                } else {
                    rotation = Quat::from_axis_angle(part.axis, part.amount) * rotation;
                }
            }

            let local = Mat4::from_scale_rotation_translation(scale, rotation, translation);
            world[node_idx] = match node.parent {
                Some(parent_idx) => world[parent_idx] * local,
                None => local,
            };
        }
        world
    }

    /// Total triangle count across all mesh nodes in the asset.
    pub fn total_triangles(&self) -> usize {
        self.nodes
            .iter()
            .filter_map(|n| n.mesh_index)
            .flat_map(|m_idx| &self.meshes[m_idx].primitives)
            .map(|p| p.indices.len() / 3)
            .sum()
    }

    /// Canonical [`JointName`]s not present in this asset's node hierarchy, in [`JointName::ALL`] order.
    pub fn missing_joints(&self) -> Vec<JointName> {
        JointName::ALL.into_iter().filter(|joint| !self.joints.contains_key(joint)).collect()
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGltf {
    #[serde(default)]
    scene: Option<usize>,
    #[serde(default)]
    scenes: Vec<RawScene>,
    #[serde(default)]
    nodes: Vec<RawNode>,
    #[serde(default)]
    meshes: Vec<RawMesh>,
    #[serde(default)]
    materials: Vec<RawMaterial>,
    #[serde(default)]
    textures: Vec<RawTexture>,
    #[serde(default)]
    images: Vec<RawImage>,
    #[serde(default)]
    accessors: Vec<RawAccessor>,
    #[serde(default)]
    buffer_views: Vec<RawBufferView>,
}

#[derive(Debug, Deserialize)]
struct RawScene {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    nodes: Vec<usize>,
}

#[derive(Debug, Deserialize)]
struct RawNode {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    children: Vec<usize>,
    #[serde(default)]
    mesh: Option<usize>,
    #[serde(default)]
    translation: Option<[f32; 3]>,
    #[serde(default)]
    rotation: Option<[f32; 4]>,
    #[serde(default)]
    scale: Option<[f32; 3]>,
    #[serde(default)]
    matrix: Option<[f32; 16]>,
    #[serde(default)]
    extras: Option<RawNodeExtras>,
}

#[derive(Debug, Deserialize)]
struct RawNodeExtras {
    #[serde(default)]
    vfs_axis: Option<[f32; 3]>,
    #[serde(default)]
    vfs_joint_kind: Option<String>,
    #[serde(default)]
    vfs_travel_m: Option<f32>,
}

#[derive(Debug, Deserialize)]
struct RawMesh {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    primitives: Vec<RawPrimitive>,
}

#[derive(Debug, Deserialize)]
struct RawPrimitive {
    attributes: BTreeMap<String, usize>,
    #[serde(default)]
    indices: Option<usize>,
    #[serde(default)]
    material: Option<usize>,
    #[serde(default)]
    mode: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMaterial {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    pbr_metallic_roughness: Option<RawPbrMetallicRoughness>,
    #[serde(default)]
    normal_texture: Option<RawTextureInfo>,
    #[serde(default)]
    occlusion_texture: Option<RawTextureInfo>,
    #[serde(default)]
    emissive_texture: Option<RawTextureInfo>,
    #[serde(default)]
    emissive_factor: Option<[f32; 3]>,
    #[serde(default)]
    alpha_mode: Option<String>,
    #[serde(default)]
    alpha_cutoff: Option<f32>,
    #[serde(default)]
    double_sided: Option<bool>,
    #[serde(default)]
    extensions: Option<RawMaterialExtensions>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPbrMetallicRoughness {
    #[serde(default)]
    base_color_factor: Option<[f32; 4]>,
    #[serde(default)]
    base_color_texture: Option<RawTextureInfo>,
    #[serde(default)]
    metallic_factor: Option<f32>,
    #[serde(default)]
    roughness_factor: Option<f32>,
    #[serde(default)]
    metallic_roughness_texture: Option<RawTextureInfo>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTextureInfo {
    index: usize,
    #[serde(default)]
    tex_coord: Option<i64>,
    #[serde(default)]
    scale: Option<f32>,
    #[serde(default)]
    strength: Option<f32>,
    #[serde(default)]
    extensions: Option<RawTextureInfoExtensions>,
}

#[derive(Debug, Deserialize)]
struct RawTextureInfoExtensions {
    #[serde(rename = "KHR_texture_transform", default)]
    texture_transform: Option<RawTextureTransform>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTextureTransform {
    #[serde(default)]
    offset: Option<[f32; 2]>,
    #[serde(default)]
    rotation: Option<f32>,
    #[serde(default)]
    scale: Option<[f32; 2]>,
    #[serde(default)]
    tex_coord: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct EffectiveUvTransform {
    offset: [f32; 2],
    rotation: f32,
    scale: [f32; 2],
}

impl Default for EffectiveUvTransform {
    fn default() -> Self {
        Self { offset: [0.0, 0.0], rotation: 0.0, scale: [1.0, 1.0] }
    }
}

impl EffectiveUvTransform {
    fn from_texture_info(material: &str, info: &RawTextureInfo) -> Result<Self, ModelError> {
        if info.tex_coord.is_some_and(|tc| tc != 0) {
            return Err(ModelError::UnsupportedTextureTransform {
                material: material.to_owned(),
                reason: "textureInfo texCoord must be 0 (only TEXCOORD_0 is supported)",
            });
        }
        let Some(ext) = info.extensions.as_ref().and_then(|e| e.texture_transform) else {
            return Ok(Self::default());
        };
        if ext.tex_coord.is_some_and(|tc| tc != 0) {
            return Err(ModelError::UnsupportedTextureTransform {
                material: material.to_owned(),
                reason: "KHR_texture_transform texCoord must be 0 (only TEXCOORD_0 is supported)",
            });
        }
        let offset = ext.offset.unwrap_or([0.0, 0.0]);
        let rotation = ext.rotation.unwrap_or(0.0);
        let scale = ext.scale.unwrap_or([1.0, 1.0]);
        if !offset[0].is_finite()
            || !offset[1].is_finite()
            || !rotation.is_finite()
            || !scale[0].is_finite()
            || !scale[1].is_finite()
        {
            return Err(ModelError::UnsupportedTextureTransform {
                material: material.to_owned(),
                reason: "KHR_texture_transform parameters must be finite",
            });
        }
        Ok(Self { offset, rotation, scale })
    }

    fn is_identity(self) -> bool {
        self == Self::default()
    }

    fn matches(self, other: Self) -> bool {
        self == other
    }

    /// Applies the Khronos `KHR_texture_transform` 2D affine matrix (`T * R * S`) to `uv`.
    fn apply(self, uv: [f32; 2]) -> [f32; 2] {
        let sx = uv[0] * self.scale[0];
        let sy = uv[1] * self.scale[1];
        let (rx, ry) = if self.rotation != 0.0 {
            let (s, c) = self.rotation.sin_cos();
            (sx * c - sy * s, sx * s + sy * c)
        } else {
            (sx, sy)
        };
        [rx + self.offset[0], ry + self.offset[1]]
    }
}

fn material_uv_transform(idx: usize, raw: &RawMaterial) -> Result<Option<EffectiveUvTransform>, ModelError> {
    let mat_label = raw.name.clone().unwrap_or_else(|| format!("material_{idx}"));
    let pbr = raw.pbr_metallic_roughness.as_ref();
    let slots = [
        pbr.and_then(|p| p.base_color_texture.as_ref()),
        pbr.and_then(|p| p.metallic_roughness_texture.as_ref()),
        raw.normal_texture.as_ref(),
        raw.occlusion_texture.as_ref(),
        raw.emissive_texture.as_ref(),
    ];
    let mut shared: Option<EffectiveUvTransform> = None;
    for info in slots.into_iter().flatten() {
        let current = EffectiveUvTransform::from_texture_info(&mat_label, info)?;
        if let Some(prev) = shared {
            if !prev.matches(current) {
                return Err(ModelError::UnsupportedTextureTransform {
                    material: mat_label,
                    reason: "all textureInfo slots on a material must share the same effective UV transform",
                });
            }
        } else {
            shared = Some(current);
        }
    }
    Ok(shared.filter(|t| !t.is_identity()))
}

#[derive(Debug, Deserialize)]
struct RawMaterialExtensions {
    #[serde(rename = "KHR_materials_emissive_strength", default)]
    emissive_strength: Option<RawEmissiveStrength>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEmissiveStrength {
    #[serde(default)]
    emissive_strength: Option<f32>,
}

#[derive(Debug, Deserialize)]
struct RawTexture {
    #[serde(default)]
    source: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawImage {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    buffer_view: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAccessor {
    #[serde(default)]
    buffer_view: Option<usize>,
    #[serde(default)]
    byte_offset: usize,
    component_type: u32,
    count: usize,
    #[serde(rename = "type")]
    accessor_type: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawBufferView {
    #[serde(default)]
    byte_offset: usize,
    byte_length: usize,
    #[serde(default)]
    byte_stride: Option<usize>,
}

fn decode_images(root: &RawGltf, bin: &[u8]) -> Result<Vec<DecodedImage>, ModelError> {
    let mut out = Vec::with_capacity(root.images.len());
    for (idx, img) in root.images.iter().enumerate() {
        let name = img.name.clone().unwrap_or_else(|| format!("image_{idx}"));
        let Some(bv_idx) = img.buffer_view else {
            out.push(DecodedImage { name, width: 1, height: 1, rgba8: vec![255, 255, 255, 255] });
            continue;
        };
        let bv = root.buffer_views.get(bv_idx).ok_or(ModelError::BufferViewOutOfBounds(bv_idx))?;
        let end =
            bv.byte_offset.checked_add(bv.byte_length).ok_or(ModelError::BufferViewOutOfBounds(bv_idx))?;
        if end > bin.len() {
            return Err(ModelError::BufferViewOutOfBounds(bv_idx));
        }
        let png_bytes = &bin[bv.byte_offset..end];
        let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader =
            decoder.read_info().map_err(|source| ModelError::PngDecode { name: name.clone(), source })?;
        let (width, height) = reader.info().size();
        if width == 0 || height == 0 {
            return Err(ModelError::InvalidImageDimensions { name, width, height });
        }
        let pixel_count = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| ModelError::InvalidImageDimensions { name: name.clone(), width, height })?;
        let rgba_bytes = pixel_count
            .checked_mul(4)
            .filter(|&len| len <= MAX_GLB_BYTES as usize)
            .ok_or_else(|| ModelError::InvalidImageDimensions { name: name.clone(), width, height })?;
        let buf_len = reader
            .output_buffer_size()
            .filter(|&len| len <= MAX_GLB_BYTES as usize)
            .ok_or_else(|| ModelError::InvalidImageDimensions { name: name.clone(), width, height })?;
        let mut raw = vec![0u8; buf_len];
        let info = reader
            .next_frame(&mut raw)
            .map_err(|source| ModelError::PngDecode { name: name.clone(), source })?;
        let pixels = raw.get(..info.buffer_size()).ok_or_else(|| ModelError::InvalidImageDimensions {
            name: name.clone(),
            width: info.width,
            height: info.height,
        })?;
        let mut rgba8 = Vec::with_capacity(rgba_bytes);
        match info.color_type {
            png::ColorType::Rgba => {
                let src = pixels.get(..rgba_bytes).ok_or_else(|| ModelError::InvalidImageDimensions {
                    name: name.clone(),
                    width: info.width,
                    height: info.height,
                })?;
                rgba8.extend_from_slice(src);
            }
            png::ColorType::Rgb => {
                let rgb_chunks = pixels.as_chunks::<3>().0;
                if rgb_chunks.len() < pixel_count {
                    return Err(ModelError::InvalidImageDimensions {
                        name,
                        width: info.width,
                        height: info.height,
                    });
                }
                for chunk in rgb_chunks.iter().take(pixel_count) {
                    rgba8.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
                }
            }
            png::ColorType::Grayscale => {
                if pixels.len() < pixel_count {
                    return Err(ModelError::InvalidImageDimensions {
                        name,
                        width: info.width,
                        height: info.height,
                    });
                }
                for &g in pixels.iter().take(pixel_count) {
                    rgba8.extend_from_slice(&[g, g, g, 255]);
                }
            }
            png::ColorType::GrayscaleAlpha => {
                let ga_chunks = pixels.as_chunks::<2>().0;
                if ga_chunks.len() < pixel_count {
                    return Err(ModelError::InvalidImageDimensions {
                        name,
                        width: info.width,
                        height: info.height,
                    });
                }
                for chunk in ga_chunks.iter().take(pixel_count) {
                    rgba8.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
                }
            }
            png::ColorType::Indexed => {
                rgba8.resize(rgba_bytes, 255);
            }
        }
        out.push(DecodedImage { name, width: info.width, height: info.height, rgba8 });
    }
    Ok(out)
}

fn parse_materials(root: &RawGltf) -> Result<Vec<ModelMaterial>, ModelError> {
    if root.materials.is_empty() {
        return Ok(vec![ModelMaterial::default()]);
    }
    let resolve_image = |tex_info: &Option<RawTextureInfo>| -> Option<usize> {
        let info = tex_info.as_ref()?;
        let tex = root.textures.get(info.index)?;
        let src = tex.source?;
        (src < root.images.len()).then_some(src)
    };

    let mut out = Vec::with_capacity(root.materials.len() + 1);
    for (idx, raw) in root.materials.iter().enumerate() {
        let _ = material_uv_transform(idx, raw)?;
        let name = raw.name.clone().unwrap_or_else(|| format!("material_{idx}"));
        let pbr = raw.pbr_metallic_roughness.as_ref();
        let base_color_factor = pbr.and_then(|p| p.base_color_factor).unwrap_or([1.0, 1.0, 1.0, 1.0]);
        let metallic_factor = pbr.and_then(|p| p.metallic_factor).unwrap_or(1.0);
        let roughness_factor = pbr.and_then(|p| p.roughness_factor).unwrap_or(1.0);
        let base_color_image = pbr.and_then(|p| resolve_image(&p.base_color_texture));
        let metallic_roughness_image = pbr.and_then(|p| resolve_image(&p.metallic_roughness_texture));
        let occlusion_image = resolve_image(&raw.occlusion_texture);
        let normal_image = resolve_image(&raw.normal_texture);
        let emissive_image = resolve_image(&raw.emissive_texture);

        let normal_scale = raw
            .normal_texture
            .as_ref()
            .and_then(|t| t.scale)
            .unwrap_or(if normal_image.is_some() { 1.0 } else { 0.0 });
        let occlusion_strength = raw
            .occlusion_texture
            .as_ref()
            .and_then(|t| t.strength)
            .unwrap_or(if occlusion_image.is_some() { 1.0 } else { 0.0 });

        let emissive_strength = raw
            .extensions
            .as_ref()
            .and_then(|e| e.emissive_strength.as_ref())
            .and_then(|s| s.emissive_strength)
            .unwrap_or(1.0);
        let raw_emissive = raw.emissive_factor.unwrap_or([0.0, 0.0, 0.0]);
        let emissive_factor = [
            raw_emissive[0] * emissive_strength,
            raw_emissive[1] * emissive_strength,
            raw_emissive[2] * emissive_strength,
        ];

        let alpha_mode = match raw.alpha_mode.as_deref() {
            Some("MASK") => AlphaMode::Mask,
            Some("BLEND") => AlphaMode::Blend,
            _ => AlphaMode::Opaque,
        };
        let alpha_cutoff = raw.alpha_cutoff.unwrap_or(0.5);
        let double_sided = raw.double_sided.unwrap_or(false);

        out.push(ModelMaterial {
            name,
            base_color_factor,
            metallic_factor,
            roughness_factor,
            emissive_factor,
            normal_scale,
            occlusion_strength,
            alpha_mode,
            alpha_cutoff,
            double_sided,
            base_color_image,
            metallic_roughness_image,
            occlusion_image,
            normal_image,
            emissive_image,
        });
    }
    // Append a fallback default material at the end for primitives without a material index
    out.push(ModelMaterial::default());
    Ok(out)
}

fn parse_meshes(root: &RawGltf, bin: &[u8]) -> Result<Vec<ModelMesh>, ModelError> {
    let fallback_mat = root.materials.len();
    let mut meshes = Vec::with_capacity(root.meshes.len());

    for (mesh_idx, raw_mesh) in root.meshes.iter().enumerate() {
        let name = raw_mesh.name.clone().unwrap_or_else(|| format!("mesh_{mesh_idx}"));
        let mut primitives = Vec::with_capacity(raw_mesh.primitives.len());

        for prim in &raw_mesh.primitives {
            let mode = prim.mode.unwrap_or(MODE_TRIANGLES);
            if mode != MODE_TRIANGLES {
                return Err(ModelError::UnsupportedPrimitiveMode(mode));
            }
            let pos_acc = *prim
                .attributes
                .get("POSITION")
                .ok_or_else(|| ModelError::MissingPositionAttribute(name.clone()))?;
            let positions = read_vec3_accessor(root, bin, pos_acc)?;
            let count = positions.len();

            let normals = match prim.attributes.get("NORMAL") {
                Some(&acc) => read_vec3_accessor(root, bin, acc)?,
                None => vec![[0.0, 1.0, 0.0]; count],
            };
            let mut uvs = match prim.attributes.get("TEXCOORD_0") {
                Some(&acc) => read_vec2_accessor(root, bin, acc)?,
                None => vec![[0.0, 0.0]; count],
            };
            if let Some((mat_idx, raw_mat)) =
                prim.material.and_then(|m| root.materials.get(m).map(|raw| (m, raw)))
                && let Some(uv_transform) = material_uv_transform(mat_idx, raw_mat)?
            {
                for uv in &mut uvs {
                    *uv = uv_transform.apply(*uv);
                }
            }
            let indices = match prim.indices {
                Some(acc) => read_indices_accessor(root, bin, acc)?,
                None => (0..count as u32).collect(),
            };
            let tangents = match prim.attributes.get("TANGENT") {
                Some(&acc) => read_vec4_accessor(root, bin, acc)?,
                None => compute_tangents(&positions, &normals, &uvs, &indices),
            };

            let mut vertices = Vec::with_capacity(count);
            for (i, &position) in positions.iter().enumerate() {
                vertices.push(ModelVertex {
                    position,
                    normal: normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]),
                    uv: uvs.get(i).copied().unwrap_or([0.0, 0.0]),
                    tangent: tangents.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]),
                });
            }

            let material_index = prim.material.filter(|&m| m < root.materials.len()).unwrap_or(fallback_mat);
            primitives.push(ModelPrimitive { vertices, indices, material_index });
        }

        meshes.push(ModelMesh { name, primitives });
    }

    Ok(meshes)
}

fn accessor_slice<'a>(
    root: &RawGltf,
    bin: &'a [u8],
    acc_idx: usize,
    elem_size: usize,
) -> Result<(&'a [u8], usize, usize), ModelError> {
    let acc = root
        .accessors
        .get(acc_idx)
        .ok_or(ModelError::InvalidAccessor(acc_idx, "accessor index out of bounds"))?;
    let bv_idx = acc
        .buffer_view
        .ok_or(ModelError::InvalidAccessor(acc_idx, "sparse/empty bufferView not supported"))?;
    let bv = root.buffer_views.get(bv_idx).ok_or(ModelError::BufferViewOutOfBounds(bv_idx))?;
    let stride = bv.byte_stride.unwrap_or(elem_size);
    if stride < elem_size {
        return Err(ModelError::InvalidAccessor(acc_idx, "byteStride smaller than element size"));
    }
    let start = bv
        .byte_offset
        .checked_add(acc.byte_offset)
        .ok_or(ModelError::InvalidAccessor(acc_idx, "byte offset overflow"))?;
    let required = if acc.count == 0 {
        0
    } else {
        (acc.count - 1)
            .checked_mul(stride)
            .and_then(|v| v.checked_add(elem_size))
            .ok_or(ModelError::InvalidAccessor(acc_idx, "accessor byte length overflow"))?
    };
    let end =
        start.checked_add(required).ok_or(ModelError::InvalidAccessor(acc_idx, "accessor slice overflow"))?;
    let bv_end =
        bv.byte_offset.checked_add(bv.byte_length).ok_or(ModelError::BufferViewOutOfBounds(bv_idx))?;
    if end > bv_end || end > bin.len() {
        return Err(ModelError::InvalidAccessor(acc_idx, "accessor exceeds bufferView bounds"));
    }
    Ok((&bin[start..end], acc.count, stride))
}

fn read_f32_le(bytes: &[u8]) -> f32 {
    f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn read_vec2_accessor(root: &RawGltf, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 2]>, ModelError> {
    let acc =
        root.accessors.get(acc_idx).ok_or(ModelError::InvalidAccessor(acc_idx, "index out of bounds"))?;
    if acc.component_type != COMPONENT_FLOAT || acc.accessor_type != "VEC2" {
        return Err(ModelError::InvalidAccessor(acc_idx, "expected FLOAT VEC2"));
    }
    let (slice, count, stride) = accessor_slice(root, bin, acc_idx, 8)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = i * stride;
        out.push([read_f32_le(&slice[base..base + 4]), read_f32_le(&slice[base + 4..base + 8])]);
    }
    Ok(out)
}

fn read_vec3_accessor(root: &RawGltf, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 3]>, ModelError> {
    let acc =
        root.accessors.get(acc_idx).ok_or(ModelError::InvalidAccessor(acc_idx, "index out of bounds"))?;
    if acc.component_type != COMPONENT_FLOAT || acc.accessor_type != "VEC3" {
        return Err(ModelError::InvalidAccessor(acc_idx, "expected FLOAT VEC3"));
    }
    let (slice, count, stride) = accessor_slice(root, bin, acc_idx, 12)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = i * stride;
        out.push([
            read_f32_le(&slice[base..base + 4]),
            read_f32_le(&slice[base + 4..base + 8]),
            read_f32_le(&slice[base + 8..base + 12]),
        ]);
    }
    Ok(out)
}

fn read_vec4_accessor(root: &RawGltf, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 4]>, ModelError> {
    let acc =
        root.accessors.get(acc_idx).ok_or(ModelError::InvalidAccessor(acc_idx, "index out of bounds"))?;
    if acc.component_type != COMPONENT_FLOAT || acc.accessor_type != "VEC4" {
        return Err(ModelError::InvalidAccessor(acc_idx, "expected FLOAT VEC4"));
    }
    let (slice, count, stride) = accessor_slice(root, bin, acc_idx, 16)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = i * stride;
        out.push([
            read_f32_le(&slice[base..base + 4]),
            read_f32_le(&slice[base + 4..base + 8]),
            read_f32_le(&slice[base + 8..base + 12]),
            read_f32_le(&slice[base + 12..base + 16]),
        ]);
    }
    Ok(out)
}

fn read_indices_accessor(root: &RawGltf, bin: &[u8], acc_idx: usize) -> Result<Vec<u32>, ModelError> {
    let acc =
        root.accessors.get(acc_idx).ok_or(ModelError::InvalidAccessor(acc_idx, "index out of bounds"))?;
    if acc.accessor_type != "SCALAR" {
        return Err(ModelError::InvalidAccessor(acc_idx, "expected SCALAR indices"));
    }
    match acc.component_type {
        COMPONENT_UNSIGNED_BYTE => {
            let (slice, count, stride) = accessor_slice(root, bin, acc_idx, 1)?;
            Ok((0..count).map(|i| slice[i * stride] as u32).collect())
        }
        COMPONENT_UNSIGNED_SHORT => {
            let (slice, count, stride) = accessor_slice(root, bin, acc_idx, 2)?;
            Ok((0..count)
                .map(|i| {
                    let b = i * stride;
                    u16::from_le_bytes([slice[b], slice[b + 1]]) as u32
                })
                .collect())
        }
        COMPONENT_UNSIGNED_INT => {
            let (slice, count, stride) = accessor_slice(root, bin, acc_idx, 4)?;
            Ok((0..count)
                .map(|i| {
                    let b = i * stride;
                    u32::from_le_bytes([slice[b], slice[b + 1], slice[b + 2], slice[b + 3]])
                })
                .collect())
        }
        _ => Err(ModelError::InvalidAccessor(acc_idx, "unsupported index componentType")),
    }
}

/// Computes smooth per-vertex tangent vectors `[tx, ty, tz, handedness]` from triangle UV gradients.
fn compute_tangents(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
    uvs: &[[f32; 2]],
    indices: &[u32],
) -> Vec<[f32; 4]> {
    let count = positions.len();
    let mut tan1 = vec![Vec3::ZERO; count];
    let mut tan2 = vec![Vec3::ZERO; count];

    for tri in indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= count || i1 >= count || i2 >= count {
            continue;
        }
        let p0 = Vec3::from_array(positions[i0]);
        let p1 = Vec3::from_array(positions[i1]);
        let p2 = Vec3::from_array(positions[i2]);
        let uv0 = Vec2::from_array(uvs.get(i0).copied().unwrap_or([0.0, 0.0]));
        let uv1 = Vec2::from_array(uvs.get(i1).copied().unwrap_or([0.0, 0.0]));
        let uv2 = Vec2::from_array(uvs.get(i2).copied().unwrap_or([0.0, 0.0]));

        let dp1 = p1 - p0;
        let dp2 = p2 - p0;
        let duv1 = uv1 - uv0;
        let duv2 = uv2 - uv0;

        let det = duv1.x * duv2.y - duv1.y * duv2.x;
        if det.abs() > 1e-8 {
            let inv_det = 1.0 / det;
            let sdir = (dp1 * duv2.y - dp2 * duv1.y) * inv_det;
            let tdir = (dp2 * duv1.x - dp1 * duv2.x) * inv_det;
            tan1[i0] += sdir;
            tan1[i1] += sdir;
            tan1[i2] += sdir;
            tan2[i0] += tdir;
            tan2[i1] += tdir;
            tan2[i2] += tdir;
        }
    }

    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let n = Vec3::from_array(normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]))
            .try_normalize()
            .unwrap_or(Vec3::Y);
        let t_raw = tan1[i];
        let ortho = (t_raw - n * n.dot(t_raw)).try_normalize().unwrap_or_else(|| {
            let fallback = if n.x.abs() < 0.85 { Vec3::X } else { Vec3::Y };
            n.cross(fallback).normalize_or_zero()
        });
        let handedness = if n.cross(ortho).dot(tan2[i]) < 0.0 { -1.0 } else { 1.0 };
        out.push(Vec4::from((ortho, handedness)).to_array());
    }
    out
}

type ParsedNodeGraph = (Vec<ModelNode>, Vec<usize>, BTreeMap<JointName, usize>);

fn parse_nodes(root: &RawGltf) -> Result<ParsedNodeGraph, ModelError> {
    let n_count = root.nodes.len();
    let mut parents = vec![None; n_count];
    for (parent_idx, raw) in root.nodes.iter().enumerate() {
        for &child_idx in &raw.children {
            if child_idx >= n_count || parents[child_idx].is_some() {
                return Err(ModelError::InvalidNodeHierarchy(child_idx));
            }
            parents[child_idx] = Some(parent_idx);
        }
    }

    let mut nodes = Vec::with_capacity(n_count);
    let mut joints = BTreeMap::new();

    for (idx, raw) in root.nodes.iter().enumerate() {
        let name = raw.name.clone().unwrap_or_else(|| format!("node_{idx}"));
        let safe_quat = |q: Quat| {
            if q.is_finite() && q.length_squared() > 1e-12 { q.normalize() } else { Quat::IDENTITY }
        };
        let (base_scale, base_rotation, base_translation) = if let Some(mat_arr) = raw.matrix {
            if !mat_arr.iter().all(|v| v.is_finite()) {
                return Err(ModelError::InvalidNodeHierarchy(idx));
            }
            let m = Mat4::from_cols_array(&mat_arr);
            if m.determinant().abs() <= 1e-8 {
                return Err(ModelError::InvalidNodeHierarchy(idx));
            }
            let (s, r, t) = m.to_scale_rotation_translation();
            (s, safe_quat(r), t)
        } else {
            let t = raw.translation.map(Vec3::from_array).unwrap_or(Vec3::ZERO);
            let r = raw
                .rotation
                .map(|q| safe_quat(Quat::from_xyzw(q[0], q[1], q[2], q[3])))
                .unwrap_or(Quat::IDENTITY);
            let s = raw.scale.map(Vec3::from_array).unwrap_or(Vec3::ONE);
            if !t.is_finite() || !s.is_finite() {
                return Err(ModelError::InvalidNodeHierarchy(idx));
            }
            (s, r, t)
        };

        let joint = JointName::from_node_name(&name).map(|joint_name| {
            let axis = raw
                .extras
                .as_ref()
                .and_then(|e| e.vfs_axis)
                .map(Vec3::from_array)
                .and_then(|v| v.try_normalize())
                .unwrap_or_else(|| joint_name.default_axis());
            let kind = match raw.extras.as_ref().and_then(|e| e.vfs_joint_kind.as_deref()) {
                Some("prismatic") => {
                    let max_travel_m = raw.extras.as_ref().and_then(|e| e.vfs_travel_m).unwrap_or(0.22);
                    JointKind::Prismatic { max_travel_m }
                }
                Some("compound") => JointKind::Compound,
                Some("revolute") => JointKind::Revolute,
                _ => joint_name.default_kind(),
            };
            joints.insert(joint_name, idx);
            NodeJoint { name: joint_name, axis, kind }
        });

        let mesh_index = raw.mesh.filter(|&m| m < root.meshes.len());
        nodes.push(ModelNode {
            name,
            parent: parents[idx],
            children: raw.children.clone(),
            mesh_index,
            base_translation,
            base_rotation,
            base_scale,
            joint,
        });
    }

    let mut topological_order = Vec::with_capacity(n_count);
    let mut visited = vec![false; n_count];
    let scene_roots: Vec<usize> = root
        .scene
        .and_then(|s| root.scenes.get(s))
        .or_else(|| root.scenes.first())
        .map(|s| s.nodes.clone())
        .unwrap_or_else(|| (0..n_count).filter(|&i| parents[i].is_none()).collect());

    let mut stack: Vec<usize> = scene_roots.into_iter().rev().collect();
    while let Some(curr) = stack.pop() {
        if curr >= n_count {
            return Err(ModelError::InvalidNodeHierarchy(curr));
        }
        if visited[curr] {
            continue;
        }
        visited[curr] = true;
        topological_order.push(curr);
        for &child in nodes[curr].children.iter().rev() {
            stack.push(child);
        }
    }
    // Visit any remaining unparented root nodes
    for idx in 0..n_count {
        if !visited[idx] && parents[idx].is_none() {
            stack.push(idx);
            while let Some(curr) = stack.pop() {
                if visited[curr] {
                    continue;
                }
                visited[curr] = true;
                topological_order.push(curr);
                for &child in nodes[curr].children.iter().rev() {
                    stack.push(child);
                }
            }
        }
    }
    if topological_order.len() != n_count {
        return Err(ModelError::InvalidNodeHierarchy(0));
    }

    Ok((nodes, topological_order, joints))
}
