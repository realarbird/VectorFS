//! MVT 2.1 field numbers/types transcribed from mvt-schema.proto (Mapbox, CC BY 3.0).
//! See the adjacent upstream schema and MVT-LICENSE. Children remain opaque until preflight.
#[derive(Clone, prost_derive::Message)]
pub(super) struct Layer {
    #[prost(string, optional, tag = "1")]
    pub name: Option<String>,
    #[prost(bytes = "vec", repeated, tag = "2")]
    pub features: Vec<Vec<u8>>,
    #[prost(string, repeated, tag = "3")]
    pub keys: Vec<String>,
    #[prost(bytes = "vec", repeated, tag = "4")]
    pub values: Vec<Vec<u8>>,
    #[prost(uint32, optional, tag = "5")]
    pub extent: Option<u32>,
    #[prost(uint32, optional, tag = "15")]
    pub version: Option<u32>,
}
#[derive(Clone, prost_derive::Message)]
pub(super) struct Feature {
    #[prost(uint64, optional, tag = "1")]
    pub id: Option<u64>,
    #[prost(uint32, repeated, packed = "true", tag = "2")]
    pub tags: Vec<u32>,
    #[prost(uint32, optional, tag = "3")]
    pub kind: Option<u32>,
    #[prost(uint32, repeated, packed = "true", tag = "4")]
    pub geometry: Vec<u32>,
}
#[derive(Clone, prost_derive::Message)]
pub(super) struct Value {
    #[prost(string, optional, tag = "1")]
    pub string: Option<String>,
    #[prost(float, optional, tag = "2")]
    pub float: Option<f32>,
    #[prost(double, optional, tag = "3")]
    pub double: Option<f64>,
    #[prost(int64, optional, tag = "4")]
    pub int: Option<i64>,
    #[prost(uint64, optional, tag = "5")]
    pub uint: Option<u64>,
    #[prost(sint64, optional, tag = "6")]
    pub sint: Option<i64>,
    #[prost(bool, optional, tag = "7")]
    pub boolean: Option<bool>,
}
