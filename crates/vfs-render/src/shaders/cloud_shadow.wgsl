// The cloud layer's shadow map, shared by the cloud pass that draws it and the resolve that reads
// it. Matches `ShadowUniform` in clouds.rs. The map lies on the layer's base, centred under the
// eye: each texel holds how much sunlight gets through the layer above it.
struct CloudShadow {
    // xyz: the map's east and north in ECEF axes; w: the eye's place along each from the map's
    // centre, metres. The centre snaps to whole texels on a plane fixed nearby, so the map's
    // texels stay put in the world as the eye moves.
    east: vec4f,
    north: vec4f,
    // xyz: up at the eye in ECEF axes; w: the eye's height above the ellipsoid, metres.
    up: vec4f,
    // x: the layer's base and y: its top, metres above the ellipsoid; z: the map's reach from its
    // centre to an edge, metres, 0 when there is no layer; w: the layer's coverage, 0 to 1.
    layer: vec4f,
    // The glow map (glow.rs), on the same plane, centred on its origin. xy: the eye's place along
    // its east and north from that centre, metres; z: its reach to an edge, metres, 0 when no lamp
    // is lit or there is no layer; w: the level whose texels are as wide as the light's spread on
    // the layer's base.
    glow: vec4f,
}

// Of the light on a thick cloud layer's top, the share that leaves its base as diffuse light:
// an estimate of the right order for a kilometre or more of cumulus or stratus.
const CLOUD_DIFFUSE: f32 = 0.3;
// The glow map holds lux; the frame's unit of irradiance is NITS_PER_UNIT lux.
const GLOW_UNIT: f32 = 1.0 / 128000.0;
