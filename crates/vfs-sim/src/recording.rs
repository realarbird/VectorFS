//! Native recording v2, v3 (M3's systems) and v4 (M7's flight models): an inspectable JSON
//! header and a bounded exact-bit body.
//! Digests identify compatibility and corruption; they do not authenticate a recording.
use crate::{autopilot::Law, dynamics::PHYSICS_DT, error::SimError, types::*, validation::*};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const PHYSICS_MODEL_ID: &str = "vectorfs-native-m1-rk4-bristle-v1";
pub const SYSTEMS_PHYSICS_MODEL_ID: &str = crate::systems::MODEL_ID;
/// Recording v4's physics model: M7's ground model on M3's systems trainer.
pub const GROUND_PHYSICS_MODEL_ID: &str = crate::ground::live::MODEL_ID;
pub const MAX_TICKS: u32 = 120 * 3600;
/// The most distinct entries in each of a recording's terrain, material and edge lists.
pub const MAX_REFERENCES: usize = 65536;
const MAX_BODY: usize = 64 * 1024 * 1024;
/// The most values in a body. An event takes 18 bytes a value, so a flight reaches `MAX_BODY`
/// first (docs/design/recording-limits.md).
const MAX_VALUES: usize = 4_000_000;
const MAX_HEADER: usize = 16 * 1024;
const MAGIC: &[u8] = b"VECTORFS-RECORDING\n";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TerrainReference {
    pub tile_key: String,
    pub patch_hash: String,
    pub content_identity: String,
    pub quality: TerrainQuality,
    /// A deterministic lookup probe, not part of the distinct surface identity.
    pub latitude: f64,
    pub longitude: f64,
}
impl TerrainReference {
    pub fn identity(&self) -> (String, String, u8) {
        (self.tile_key.clone(), self.patch_hash.clone(), quality_code(self.quality))
    }
    pub fn matches(&self, terrain: &dyn TerrainSampler) -> bool {
        if !terrain.ready(self.latitude, self.longitude) {
            return false;
        }
        let sample = terrain.sample(self.latitude, self.longitude);
        sample.tile_key == self.tile_key
            && sample.patch_hash == self.patch_hash
            && sample.quality == self.quality
            && terrain.replay_identity(self.latitude, self.longitude).as_deref()
                == Some(self.content_identity.as_str())
    }
}
/// A contact material the world answered during capture (docs/design/m7-live-adapter.md,
/// section 6), kept at the first probe that got this answer in its tile. A tile can hold
/// several materials, so these sit beside the terrain references rather than in them. Only a
/// recording v4 carries any; v2 and v3 bodies have none and omit the list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MaterialReference {
    pub tile_key: String,
    pub sample: vfs_core::flight_model::ContactMaterialSample,
    /// A deterministic lookup probe, not part of the distinct identity.
    pub latitude: f64,
    pub longitude: f64,
}
impl MaterialReference {
    /// The distinct answer: tile, identity, material (by its stable code) and whether the world
    /// inferred it.
    pub fn identity(&self) -> (String, String, u8, bool) {
        (
            self.tile_key.clone(),
            self.sample.content_identity.clone(),
            material_code(self.sample.material),
            self.sample.inferred,
        )
    }
}
/// A change of contact material the world answered during capture (m7-replay-gate.md, revision
/// for step 2b), kept at the first probe that got this answer in its tile, without the
/// distance or gradient, which the world's content fixes. Only a recording v4 carries any.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EdgeReference {
    pub tile_key: String,
    pub content_identity: String,
    /// The material beyond the change.
    pub beyond: vfs_core::flight_model::GroundMaterial,
    /// A deterministic lookup probe, not part of the distinct identity.
    pub latitude: f64,
    pub longitude: f64,
}
impl EdgeReference {
    /// The distinct answer: tile, identity and the material beyond, by its stable code.
    pub fn identity(&self) -> (String, String, u8) {
        (self.tile_key.clone(), self.content_identity.clone(), material_code(self.beyond))
    }
}
/// A fixed number for each contact material, for identities and digests that mustn't follow
/// its `Debug` text.
pub fn material_code(material: vfs_core::flight_model::GroundMaterial) -> u8 {
    use vfs_core::flight_model::GroundMaterial;
    match material {
        GroundMaterial::Asphalt => 0,
        GroundMaterial::Concrete => 1,
        GroundMaterial::Grass => 2,
        GroundMaterial::Dirt => 3,
        GroundMaterial::Water => 4,
    }
}
fn quality_code(q: TerrainQuality) -> u8 {
    match q {
        TerrainQuality::Patched => 0,
        TerrainQuality::Dem => 1,
        TerrainQuality::Parent => 2,
        TerrainQuality::Stale => 3,
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InputEvent {
    pub tick: u32,
    pub controls: Controls,
    pub weather: Weather,
    pub autopilot: AutopilotCommand,
    /// Full replacement fault command, applied before this accepted tick. Absent preserves
    /// previous faults and the exact v2/v3 encoding of recordings without flight-time faults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub systems_faults: Option<vfs_core::systems::SystemsFaults>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordingBody {
    pub initial: SimulationState,
    pub initial_controls: Controls,
    pub initial_weather: Weather,
    pub initial_autopilot: AutopilotCommand,
    pub terrain: Vec<TerrainReference>,
    /// Contact materials the world answered, for recording v4 only. Absent when empty, so v2
    /// and v3 bodies keep their exact encoding.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<MaterialReference>,
    /// Changes of contact material the world answered, for recording v4 only. Absent when
    /// empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeReference>,
    pub events: Vec<InputEvent>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordingHeader {
    pub version: u32,
    pub physics_model: String,
    pub tick_rate: u32,
    pub physics_dt_bits: String,
    pub aircraft_digest: String,
    pub terrain_set_digest: String,
    pub body_digest: String,
    pub utc_bits: String,
    pub seed: u32,
    pub ticks: u32,
    pub duration_seconds: f64,
    /// The autopilot's law, by [`Law::number`]. Left out for the first, so that a recording from
    /// before there was a second, or a flight on the first, keeps its bytes.
    #[serde(default = "first_law", skip_serializing_if = "is_first_law")]
    pub autopilot_law: u32,
}
impl RecordingHeader {
    /// The law the autopilot flew by, if this version knows it.
    pub fn law(&self) -> Result<Law, SimError> {
        let recorded = self.autopilot_law;
        match Law::numbered(recorded) {
            Some(law) => Ok(law),
            None if recorded > Law::NEWEST.number() => Err(SimError::RecordingAutopilotNewer { recorded }),
            None => Err(SimError::InvalidRecording("no such autopilot law")),
        }
    }
}
fn first_law() -> u32 {
    Law::KeptAngle.number()
}
fn is_first_law(number: &u32) -> bool {
    *number == first_law()
}
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub header: RecordingHeader,
    pub body: RecordingBody,
}
fn bits(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}
pub fn from_bits(value: &str) -> Result<f64, SimError> {
    if value.len() != 16 || !value.bytes().all(|v| v.is_ascii_hexdigit()) {
        return Err(SimError::InvalidRecording("invalid binary64 header field"));
    }
    let value = f64::from_bits(
        u64::from_str_radix(value, 16).map_err(|_| SimError::InvalidRecording("invalid binary64 bits"))?,
    );
    if !value.is_finite() {
        return Err(SimError::InvalidRecording("non-finite header field"));
    }
    Ok(value)
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn definition_hash(aircraft: &AircraftDefinition) -> Result<String, SimError> {
    canonical_digest(aircraft)
}
fn canonical_digest(value: &impl Serialize) -> Result<String, SimError> {
    let mut bytes = Vec::new();
    encode(&serde_json::to_value(value)?, &mut bytes)?;
    Ok(digest(&bytes))
}
/// The terrain set digest: v2 and v3 over the terrain references alone, as they always have
/// been; v4 over the terrain references, the materials and the edges.
fn terrain_digest(version: u32, body: &RecordingBody) -> Result<String, SimError> {
    let identities: Vec<_> =
        body.terrain.iter().map(|r| (r.identity(), r.content_identity.as_str())).collect();
    if version != 4 {
        return canonical_digest(&identities);
    }
    let materials: Vec<_> = body.materials.iter().map(MaterialReference::identity).collect();
    let edges: Vec<_> = body.edges.iter().map(EdgeReference::identity).collect();
    canonical_digest(&(identities, materials, edges))
}
/// A probe's latitude and longitude, radians, and its tile key, as a reference may hold them.
fn checked_probe(tile_key: &str, latitude: f64, longitude: f64) -> bool {
    latitude.is_finite()
        && longitude.is_finite()
        && latitude.abs() <= std::f64::consts::FRAC_PI_2
        && longitude.abs() <= std::f64::consts::PI
        && !tile_key.is_empty()
        && tile_key.len() <= 512
}
fn identified(identity: &str) -> bool {
    identity.len() == 64 && identity.bytes().all(|v| v.is_ascii_hexdigit())
}
impl Recording {
    /// One flown on the autopilot's first law.
    pub fn new(
        aircraft: &AircraftDefinition,
        utc: f64,
        seed: u32,
        ticks: u32,
        body: RecordingBody,
    ) -> Result<Self, SimError> {
        Self::flown_on(Law::KeptAngle, aircraft, utc, seed, ticks, body)
    }
    pub(crate) fn flown_on(
        law: Law,
        aircraft: &AircraftDefinition,
        utc: f64,
        seed: u32,
        ticks: u32,
        body: RecordingBody,
    ) -> Result<Self, SimError> {
        let bytes = body_bytes(&body)?;
        let (version, physics_model) = if let Some(fm) = aircraft.flight_model.as_ref() {
            // The groups' ID, which admission uses; `validate` refuses groups that aren't admitted.
            let id = match (fm.ground.is_some(), fm.wind.is_some()) {
                (true, _) => crate::ground::live::model_id_of(fm),
                #[cfg(test)]
                (false, true) => crate::wind::field::WIND_MODEL_ID,
                _ => return Err(SimError::InvalidRecording("incompatible version, aircraft or duration")),
            };
            (4, id)
        } else if aircraft.systems.is_some() {
            (3, SYSTEMS_PHYSICS_MODEL_ID)
        } else {
            (2, PHYSICS_MODEL_ID)
        };
        let recording = Self {
            header: RecordingHeader {
                version,
                physics_model: physics_model.to_owned(),
                tick_rate: 120,
                physics_dt_bits: bits(PHYSICS_DT),
                aircraft_digest: definition_hash(aircraft)?,
                terrain_set_digest: terrain_digest(version, &body)?,
                body_digest: digest(&bytes),
                utc_bits: bits(utc),
                seed,
                ticks,
                duration_seconds: f64::from(ticks) * PHYSICS_DT,
                autopilot_law: law.number(),
            },
            body,
        };
        recording.validate(aircraft)?;
        Ok(recording)
    }
    /// Validate every field before the caller replaces any running simulation state.
    pub fn validate(&self, aircraft: &AircraftDefinition) -> Result<(), SimError> {
        let h = &self.header;
        h.law()?;
        if h.version == 3 && h.physics_model == "vectorfs-native-m3-systems-v1" {
            return Err(SimError::RecordingSystemsModelChanged {
                recorded: h.physics_model.clone(),
                supported: SYSTEMS_PHYSICS_MODEL_ID,
            });
        }
        if h.version == 2
            && (aircraft.systems.is_some()
                || self.body.initial.systems.is_some()
                || self.body.initial_controls.systems.is_some()
                || self
                    .body
                    .events
                    .iter()
                    .any(|event| event.controls.systems.is_some() || event.systems_faults.is_some()))
        {
            return Err(SimError::InvalidRecording("systems payloads require recording v3"));
        }
        // Recording v4 (the live adapter's step 3) is the first that may carry them.
        if h.version != 4 && !self.body.materials.is_empty() {
            return Err(SimError::InvalidRecording("contact materials require recording v4"));
        }
        // An initial state with ground memory but an aircraft without a flight model is left to
        // the state's validation, which refuses it as it always has.
        if h.version != 4 && (!self.body.edges.is_empty() || aircraft.flight_model.is_some()) {
            return Err(SimError::InvalidRecording("material edges and flight models require recording v4"));
        }
        let compatible = match h.version {
            2 => h.physics_model == PHYSICS_MODEL_ID && aircraft.systems.is_none(),
            3 => {
                h.physics_model == SYSTEMS_PHYSICS_MODEL_ID
                    && aircraft.systems.is_some()
                    && self.body.initial.systems.is_some()
            }
            // Admitted M7 installations by identity: ground-only (step 4), ground+wind (step 7a),
            // and with the strips where a test admits them (m7-strip-step6.md); standalone wind-only
            // stays cfg(test).
            4 => {
                let memory = self.body.initial.flight_model.as_ref();
                match aircraft.flight_model.as_ref() {
                    Some(model) if model.ground.is_some() => {
                        h.physics_model == crate::ground::live::model_id_of(model)
                            && crate::ground::live::checked_installation(aircraft).is_ok()
                            && self.body.initial.systems.is_some()
                            && memory.is_some_and(|f| {
                                f.ground.is_some()
                                    && f.wind.is_some() == model.wind.is_some()
                                    // The strips' memory without their group is left to the
                                    // state's validation below, which refuses it as it always has.
                                    && (f.strips.is_some() || model.strips.is_none())
                            })
                    }
                    #[cfg(test)]
                    Some(_) => {
                        h.physics_model == crate::wind::field::WIND_MODEL_ID
                            && crate::wind::field::checked_wind_installation(aircraft).is_ok()
                            && memory.is_some_and(|f| f.ground.is_none() && f.wind.is_some())
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        if !compatible
            || h.tick_rate != 120
            || from_bits(&h.physics_dt_bits)?.to_bits() != PHYSICS_DT.to_bits()
            || h.ticks > MAX_TICKS
            || h.aircraft_digest != definition_hash(aircraft)?
            || !h.duration_seconds.is_finite()
            || (h.duration_seconds - f64::from(h.ticks) * PHYSICS_DT).abs() > 1e-10
        {
            return Err(SimError::InvalidRecording("incompatible version, aircraft or duration"));
        }
        from_bits(&h.utc_bits)?;
        checked_state(&self.body.initial, aircraft)?;
        checked_controls(&self.body.initial_controls)?;
        crate::systems::checked_pair(&self.body.initial, &self.body.initial_controls, aircraft)?;
        checked_weather(&self.body.initial_weather)?;
        checked_autopilot(&self.body.initial_autopilot)?;
        let guided = std::iter::once(&self.body.initial_autopilot)
            .chain(self.body.events.iter().map(|event| &event.autopilot))
            .any(|command| command.guide.is_some());
        if guided && h.law()? != Law::FollowedAngle {
            return Err(SimError::InvalidRecording("a guide on an autopilot's law that takes none"));
        }
        if self.body.terrain.is_empty() || self.body.terrain.len() > MAX_REFERENCES {
            return Err(SimError::InvalidRecording("terrain set is empty or oversized"));
        }
        if self.body.materials.len() > MAX_REFERENCES || self.body.edges.len() > MAX_REFERENCES {
            return Err(SimError::InvalidRecording("contact material set is oversized"));
        }
        let mut last_identity = None;
        for reference in &self.body.materials {
            if !checked_probe(&reference.tile_key, reference.latitude, reference.longitude)
                || !identified(&reference.sample.content_identity)
            {
                return Err(SimError::InvalidRecording("invalid contact material reference"));
            }
            let identity = reference.identity();
            if last_identity.as_ref().is_some_and(|last| last >= &identity) {
                return Err(SimError::InvalidRecording("material identities must be distinct and sorted"));
            }
            last_identity = Some(identity);
        }
        let mut last_identity = None;
        for reference in &self.body.edges {
            if !checked_probe(&reference.tile_key, reference.latitude, reference.longitude)
                || !identified(&reference.content_identity)
            {
                return Err(SimError::InvalidRecording("invalid contact material edge reference"));
            }
            let identity = reference.identity();
            if last_identity.as_ref().is_some_and(|last| last >= &identity) {
                return Err(SimError::InvalidRecording("edge identities must be distinct and sorted"));
            }
            last_identity = Some(identity);
        }
        let mut last_identity = None;
        for reference in &self.body.terrain {
            if !checked_probe(&reference.tile_key, reference.latitude, reference.longitude)
                || reference.patch_hash.len() > 512
                || !identified(&reference.content_identity)
                || reference.quality == TerrainQuality::Stale
            {
                return Err(SimError::InvalidRecording("unavailable or invalid terrain reference"));
            }
            let identity = reference.identity();
            if last_identity.as_ref().is_some_and(|last| last >= &identity) {
                return Err(SimError::InvalidRecording("terrain identities must be distinct and sorted"));
            }
            last_identity = Some(identity);
        }
        if self.body.events.len() > h.ticks as usize + 1
            || self.body.events.first().is_none_or(|v| v.tick != 0)
        {
            return Err(SimError::InvalidRecording("missing initial event or oversized event list"));
        }
        let mut last_tick = None;
        for event in &self.body.events {
            if event.tick > h.ticks || last_tick.is_some_and(|last| event.tick <= last) {
                return Err(SimError::InvalidRecording("invalid event order"));
            }
            if let Some(faults) = event.systems_faults {
                let d = aircraft
                    .systems
                    .as_ref()
                    .ok_or(SimError::InvalidRecording("fault event requires systems"))?;
                if event.tick >= h.ticks {
                    return Err(SimError::InvalidRecording("fault event has no accepted tick"));
                }
                crate::systems::checked_faults(faults, d)?;
            }
            checked_controls(&event.controls)?;
            crate::systems::checked_pair(&self.body.initial, &event.controls, aircraft)?;
            checked_weather(&event.weather)?;
            checked_autopilot(&event.autopilot)?;
            last_tick = Some(event.tick);
        }
        if h.terrain_set_digest != terrain_digest(h.version, &self.body)? {
            return Err(SimError::InvalidRecording("terrain-set digest mismatch"));
        }
        if h.body_digest != digest(&body_bytes(&self.body)?) {
            return Err(SimError::InvalidRecording("body size or checksum mismatch"));
        }
        Ok(())
    }
    pub fn to_bytes(&self) -> Result<Vec<u8>, SimError> {
        let mut out = MAGIC.to_vec();
        let header = serde_json::to_vec(&self.header)?;
        if header.len() > MAX_HEADER {
            return Err(SimError::InvalidRecording("oversized header"));
        }
        out.extend(header);
        out.push(b'\n');
        out.extend(body_bytes(&self.body)?);
        Ok(out)
    }
    pub fn from_bytes(bytes: &[u8], aircraft: &AircraftDefinition) -> Result<Self, SimError> {
        let bytes = bytes
            .strip_prefix(MAGIC)
            .ok_or(SimError::InvalidRecording("v2 magic missing; web v1 recordings are unsupported"))?;
        let newline = bytes
            .iter()
            .take(MAX_HEADER + 1)
            .position(|v| *v == b'\n')
            .ok_or(SimError::InvalidRecording("missing or oversized header"))?;
        let header: RecordingHeader = serde_json::from_slice(&bytes[..newline])?;
        // Before the body, which a newer game may write another way too.
        header.law()?;
        let payload = &bytes[newline + 1..];
        if payload.len() > MAX_BODY {
            return Err(SimError::InvalidRecording("oversized body"));
        }
        let mut reader = Reader { bytes: payload, offset: 0, nodes: 0 };
        let value = reader.read(0)?;
        if reader.offset != payload.len() {
            return Err(SimError::InvalidRecording("trailing binary data"));
        }
        let recording = Self { header, body: serde_json::from_value(value)? };
        recording.validate(aircraft)?;
        Ok(recording)
    }
}
#[cfg(test)]
impl Recording {
    /// Test-only: the body digest recomputed after an edit, and the terrain set digest too when
    /// `terrain`, without validating, so a gate can present an edited recording.
    pub(crate) fn redigest(&mut self, terrain: bool) -> Result<(), SimError> {
        if terrain {
            self.header.terrain_set_digest = terrain_digest(self.header.version, &self.body)?;
        }
        let mut bytes = Vec::new();
        encode(&serde_json::to_value(&self.body)?, &mut bytes)?;
        self.header.body_digest = digest(&bytes);
        Ok(())
    }
}
/// The body encoded, if it's within the limits that reading it back has.
fn body_bytes(body: &RecordingBody) -> Result<Vec<u8>, SimError> {
    let value = serde_json::to_value(body)?;
    let mut bytes = Vec::new();
    encode(&value, &mut bytes)?;
    checked_size(bytes.len(), values(&value))?;
    Ok(bytes)
}
fn checked_size(bytes: usize, values: usize) -> Result<(), SimError> {
    if bytes > MAX_BODY || values > MAX_VALUES {
        return Err(SimError::InvalidRecording("oversized body"));
    }
    Ok(())
}
/// The values in `value` as the reader counts them: itself and everything in it.
fn values(value: &Value) -> usize {
    1 + match value {
        Value::Array(a) => a.iter().map(values).sum(),
        Value::Object(m) => m.values().map(values).sum(),
        _ => 0,
    }
}
fn length(n: usize, out: &mut Vec<u8>) -> Result<(), SimError> {
    out.extend(
        u32::try_from(n).map_err(|_| SimError::InvalidRecording("oversized collection"))?.to_le_bytes(),
    );
    Ok(())
}
fn string(value: &str, out: &mut Vec<u8>) -> Result<(), SimError> {
    length(value.len(), out)?;
    out.extend(value.as_bytes());
    Ok(())
}
fn encode(value: &Value, out: &mut Vec<u8>) -> Result<(), SimError> {
    match value {
        Value::Null => out.push(0),
        Value::Bool(false) => out.push(1),
        Value::Bool(true) => out.push(2),
        Value::Number(n) => {
            if n.is_f64() {
                out.push(5);
                out.extend(n.as_f64().ok_or(SimError::InvalidRecording("bad f64"))?.to_bits().to_le_bytes());
            } else if let Some(n) = n.as_u64() {
                out.push(3);
                out.extend(n.to_le_bytes());
            } else {
                out.push(4);
                out.extend(n.as_i64().ok_or(SimError::InvalidRecording("bad integer"))?.to_le_bytes());
            }
        }
        Value::String(s) => {
            out.push(6);
            string(s, out)?;
        }
        Value::Array(a) => {
            out.push(7);
            length(a.len(), out)?;
            for item in a {
                encode(item, out)?;
            }
        }
        Value::Object(m) => {
            out.push(8);
            length(m.len(), out)?;
            let sorted: BTreeMap<_, _> = m.iter().collect();
            for (key, value) in sorted {
                string(key, out)?;
                encode(value, out)?;
            }
        }
    }
    Ok(())
}
struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
    nodes: usize,
}
impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], SimError> {
        let end = self.offset.checked_add(N).ok_or(SimError::InvalidRecording("length overflow"))?;
        let slice =
            self.bytes.get(self.offset..end).ok_or(SimError::InvalidRecording("truncated binary body"))?;
        self.offset = end;
        slice.try_into().map_err(|_| SimError::InvalidRecording("binary width"))
    }
    fn count(&mut self) -> Result<usize, SimError> {
        let n = u32::from_le_bytes(self.take()?) as usize;
        if n > self.bytes.len().saturating_sub(self.offset) {
            return Err(SimError::InvalidRecording("invalid binary length"));
        }
        Ok(n)
    }
    fn string(&mut self) -> Result<String, SimError> {
        let n = self.count()?;
        let end = self.offset + n;
        let s = std::str::from_utf8(&self.bytes[self.offset..end])
            .map_err(|_| SimError::InvalidRecording("invalid UTF-8"))?
            .to_owned();
        self.offset = end;
        Ok(s)
    }
    fn read(&mut self, depth: u32) -> Result<Value, SimError> {
        self.nodes += 1;
        if depth > 32 || self.nodes > MAX_VALUES {
            return Err(SimError::InvalidRecording("binary structure exceeds limits"));
        }
        Ok(match self.take::<1>()?[0] {
            0 => Value::Null,
            1 => Value::Bool(false),
            2 => Value::Bool(true),
            3 => Value::Number(u64::from_le_bytes(self.take()?).into()),
            4 => Value::Number(i64::from_le_bytes(self.take()?).into()),
            5 => Value::Number(
                Number::from_f64(f64::from_bits(u64::from_le_bytes(self.take()?)))
                    .ok_or(SimError::InvalidRecording("non-finite binary float"))?,
            ),
            6 => Value::String(self.string()?),
            7 => {
                let n = self.count()?;
                let mut a = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    a.push(self.read(depth + 1)?);
                }
                Value::Array(a)
            }
            8 => {
                let n = self.count()?;
                let mut m = Map::new();
                let mut last = None;
                for _ in 0..n {
                    let key = self.string()?;
                    if last.as_ref().is_some_and(|s: &String| s >= &key) {
                        return Err(SimError::InvalidRecording("unsorted or duplicate binary key"));
                    }
                    last = Some(key.clone());
                    m.insert(key, self.read(depth + 1)?);
                }
                Value::Object(m)
            }
            _ => return Err(SimError::InvalidRecording("unknown binary type")),
        })
    }
}

/// docs/design/recording-limits.md, gates L1 and L2.
#[cfg(test)]
mod limits {
    use super::*;
    use crate::{
        aircraft::trainer_m7_ground_wind, engine::SimulationEngine, terrain::AnalyticTerrain,
        trim::InitialCondition, trim::create_state_with_systems,
    };
    use vfs_core::{math::DEG, systems::SystemsInitialCondition};

    const UTC: f64 = 1_793_545_200_000.0;
    const SEED: u32 = 172;

    #[test]
    fn l1_the_longest_recording_that_saves_loads() {
        let env = EnvironmentSnapshot {
            terrain: std::sync::Arc::new(AnalyticTerrain::new(40.0 * DEG, -75.0 * DEG, 0.0)),
            weather: Weather::default(),
            utc: UTC,
            turbulence_seed: SEED,
        };
        let parked = InitialCondition {
            lat: 40.0 * DEG,
            lon: -75.0 * DEG,
            altitude_msl: 1.32,
            fuel: Some(144.0),
            ..Default::default()
        };
        let a = trainer_m7_ground_wind();
        let running = SystemsInitialCondition::Running;
        let (state, c) = create_state_with_systems(&a, &env, &parked, 0.0, running).unwrap();
        let mut engine = SimulationEngine::from_state(env, state, c, a.clone()).unwrap();
        engine.paused = false;
        engine.step().unwrap();
        let body = engine.recording().unwrap().body;
        // A control that moves on every tick.
        let flown = |ticks: u32| {
            let mut body = body.clone();
            let event = body.events[0].clone();
            body.events = (0..ticks).map(|tick| InputEvent { tick, ..event.clone() }).collect();
            for event in &mut body.events {
                event.controls.elevator = f64::from(event.tick) * 1e-6;
            }
            Recording::new(&a, UTC, SEED, ticks, body)
        };
        let longest = flown(67_000).unwrap();
        let loaded = Recording::from_bytes(&longest.to_bytes().unwrap(), &a).unwrap();
        assert!(loaded == longest, "another recording came back");
        let longer = flown(68_000);
        assert!(matches!(longer, Err(SimError::InvalidRecording("oversized body"))), "68,000 events");
    }

    #[test]
    fn l2_what_is_saved_and_what_is_read_have_the_same_limits() {
        assert!(checked_size(MAX_BODY, MAX_VALUES).is_ok());
        for (bytes, values) in [(MAX_BODY + 1, 1), (1, MAX_VALUES + 1)] {
            let refused = checked_size(bytes, values);
            assert!(matches!(refused, Err(SimError::InvalidRecording("oversized body"))), "{bytes} {values}");
        }
        for (inside, taken) in [(MAX_VALUES - 1, true), (MAX_VALUES, false)] {
            let list = Value::Array(vec![Value::Null; inside]);
            assert_eq!(values(&list), inside + 1);
            let mut bytes = Vec::new();
            encode(&list, &mut bytes).unwrap();
            let read = Reader { bytes: &bytes, offset: 0, nodes: 0 }.read(0);
            assert_eq!(read.is_ok(), taken, "{inside} values in a list");
        }
        // Values counted inside objects, and inside what they hold.
        assert_eq!(values(&serde_json::json!({"a": [1, {"b": null}], "c": "d"})), 6);
    }
}
