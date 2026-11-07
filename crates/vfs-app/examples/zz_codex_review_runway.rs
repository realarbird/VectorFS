#[allow(dead_code)]
#[path="../src/flight.rs"]
mod flight;
use std::sync::Arc;
use vfs_core::types::TerrainSampler;
use vfs_sim::aircraft::trainer_with_systems;
use vfs_world::{SurfaceSnapshot,airports::airports,geoid::Geoid};
fn main()->anyhow::Result<()> {
    let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../public/assets/geoid-egm96-15.pgm");
    let geoid=Arc::new(Geoid::parse_pgm(&std::fs::read(path)?)?);
    let aircraft=trainer_with_systems();
    let wheels=aircraft.gear.iter().map(|g|g.position[2]+g.radius).fold(0.0,f64::max);
    let mut worst=(String::new(),0.0_f64);
    for a in airports() {
        let mut s=SurfaceSnapshot::new(geoid.clone());s.set_airport(&a)?;
        for r in &a.runways {
            let ic=flight::runway_start(&a,&r.id,&s,&aircraft)?;
            let surface=s.sample(ic.lat,ic.lon);
            let gap=ic.altitude_msl+s.geoid(ic.lat,ic.lon)-surface.height_ellipsoid-wheels;
            println!("{} {}: wheel-bottom gap {:.6} m, ready {}, type {:?}",a.icao,r.id,gap,s.ready(ic.lat,ic.lon),surface.quality);
            if gap.abs()>worst.1.abs() {worst=(format!("{} {}",a.icao,r.id),gap);}
        }
    }
    println!("Worst initial wheel-bottom surface gap: {} {:.6} m",worst.0,worst.1);
    Ok(())
}
