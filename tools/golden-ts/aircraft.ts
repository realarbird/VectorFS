/** Rebuilds the native authored aircraft literal from the unmodified TypeScript definition. */
import { TRAINER } from '../../src/physics/aircraft';
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
const snake = (s: string) => s.replace(/[A-Z]/g, (c) => '_' + c.toLowerCase());
const strings = (s: string) => JSON.stringify(s) + '.to_owned()';
const structures: Record<string, string> = {
  engineLoss: 'EngineLoss',
  vSpeeds: 'VSpeeds',
  limits: 'ControlLimits',
};
function value(v: any, key: string, type?: string): string {
  if (typeof v === 'number')
    return key === 'version' ? String(v) : String(v) + (/[.eE]/.test(String(v)) ? '' : '.0');
  if (typeof v === 'boolean') return String(v);
  if (typeof v === 'string') {
    if (key === 'kind') return 'SurfaceKind::' + v[0].toUpperCase() + v.slice(1);
    if (key === 'status') return 'ProvenanceStatus::' + v[0].toUpperCase() + v.slice(1);
    return strings(v);
  }
  if (Array.isArray(v))
    return (
      (key === 'surfaces' || key === 'gear' ? 'vec!' : '') +
      '[' +
      v
        .map((x) =>
          value(x, '', key === 'surfaces' ? 'AeroSurface' : key === 'gear' ? 'GearDefinition' : undefined),
        )
        .join(',') +
      ']'
    );
  if (key === 'provenance')
    return (
      'BTreeMap::from([' +
      Object.entries(v)
        .map(([k, x]) => '(' + strings(k) + ',' + value(x, '', 'Provenance') + ')')
        .join(',') +
      '])'
    );
  return (
    (type ?? structures[key]) +
    '{' +
    Object.entries(v)
      .map(([k, x]) => snake(k) + ':' + value(x, k))
      .join(',') +
    '}'
  );
}
const text =
  '//! Original Trainer 180 definition, generated from the frozen TypeScript source.\nuse std::{sync::LazyLock,collections::BTreeMap};\nuse crate::types::*;\npub static TRAINER:LazyLock<AircraftDefinition>=LazyLock::new(||' +
  value(TRAINER, '', 'AircraftDefinition') +
  ');\npub fn trainer()->AircraftDefinition {TRAINER.clone()}\n';
writeFileSync(resolve(import.meta.dirname, '../../crates/vfs-sim/src/aircraft.rs'), text);
