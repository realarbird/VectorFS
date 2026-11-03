/** Emits the unchanged OurAirports source literals; Rust computes native runway geometry. */
import { RAW_AIRPORTS } from '../../src/world/airportData';
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { resolve } from 'node:path';
const rustNumber=(n:number)=>String(n)+(/[.eE]/.test(String(n))?'':'.0');
const snake=(s:string)=>s.replace(/[A-Z]/g,c=>'_'+c.toLowerCase());
const quote=(s:string)=>JSON.stringify(s);
let source='//! Generated from original src/world/airportData.ts; OurAirports public-domain subset.\n';
source+='//! Source SHA256 '+createHash('sha256').update(readFileSync(resolve(import.meta.dirname,'../../src/world/airportData.ts'))).digest('hex')+'\n';
source+='use crate::airports::{Airport,RawRunway};\nuse vfs_core::math::DEG;\npub fn airports()->Vec<Airport>{vec![\n';
for(const a of RAW_AIRPORTS){
  source+='Airport{icao:'+quote(a.icao)+'.to_owned(),name:'+quote(a.name)+'.to_owned(),lat:'+rustNumber(a.lat)+'*DEG,lon:'+rustNumber(a.lon)+'*DEG,elevation:'+rustNumber(a.elevation)+',runways:vec![\n';
  for(const r of a.runways)source+='RawRunway{'+Object.entries(r).map(([k,v])=>snake(k)+':'+(typeof v==='string'?quote(v):rustNumber(v))).join(',')+'}.into(),\n';
  source+=']},\n';
}
source+=']}\n';
writeFileSync(resolve(import.meta.dirname,'../../crates/vfs-world/src/airport_data.rs'),source);
