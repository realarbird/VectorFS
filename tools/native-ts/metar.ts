/** Records the original METAR decoder, including the four tests/systems.test.ts cases.
 * Adds a new fixture only; never regenerates frozen physics or terrain corpora.
 */
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { parseMetar } from '../../src/world/metar';
import { standardWeather, type Weather } from '../../src/physics/types';

interface Input {
  name: string;
  raw: string;
  now: string;
  stationElevationMsl: number;
  base: Weather;
}
const input = (name: string, raw: string, now = '2026-11-01T15:00:00Z', stationElevationMsl = 0,
  base = standardWeather()): Input => ({ name, raw, now, stationElevationMsl, base });
const cases: Input[] = [
  input('source-units-gusts-clouds-pressure-time', 'METAR KBOS 011455Z 27012G20KT 10SM FEW020 BKN060 18/10 A2992'),
  input('source-mixed-miles-negative-temperature-month-rollover', 'KBOS 312355Z VRB03KT 1 1/2SM OVC005 M02/M05 Q1000', '2026-11-01T00:20:00Z'),
  input('source-cavok-mps', 'EGLL 011450Z 22004MPS CAVOK 10/04 Q1020'),
  input('source-high-field-temperature', 'KJAC 011450Z 22004KT 10SM CLR 10/04 Q1020', '2026-11-01T15:00:00Z', 1966),
  input('source-invalid', 'invalid'),
  input('no-wind-preserves-base', 'KBOS 011400Z Q1004', '2026-11-01T15:00:00Z', 0,
    { ...standardWeather(), windDirection: 31, windSpeed: 7, gust: 9, turbulence: 0.3, temperatureDelta: 12, visibility: 4200 }),
  input('variable-wind-preserves-direction', 'KBOS 011455Z VRB03KT P6SM SCT120 12/02 Q1010', '2026-11-01T15:00:00Z', 0,
    { ...standardWeather(), windDirection: 42 }),
  input('mps-gust-and-metric-visibility', 'EGLL 011400Z 180010G025MPS 2500 SCT010 OVC020 M00/M00 Q0999'),
  input('negative-zero-dewpoint', 'KBOS 011455Z 00000KT 9999 FEW000 M00/M00 A3001'),
  input('q-overrides-a', 'KBOS 011455Z 09008KT 3/4SM VV002 02/M03 A2980 Q1008'),
  input('source-missing-dewpoint-boundary-behavior', 'KBOS 011455Z 27004KT 10SM CLR 10/// Q1013'),
  input('year-rollover', 'KBOS 312355Z 27004KT 9999 CLR M03/M10 Q1013', '2027-01-01T00:20:00Z'),
  input('leap-month-rollover', 'KBOS 292355Z 27004KT 9999 CLR M03/M10 Q1013', '2024-03-01T00:20:00Z'),
  input('stale-boundary', 'KBOS 011330Z 27004KT 10SM CLR 10/04 Q1013'),
  input('stale-boundary-plus-ms', 'KBOS 011330Z 27004KT 10SM CLR 10/04 Q1013', '2026-11-01T15:00:00.001Z'),
  input('allowed-next-day-observation', 'KBOS 020010Z 27004KT 10SM CLR 10/04 Q1013', '2026-11-01T23:50:00Z'),
  input('metric-9999', 'EGLL 011450Z 22004MPS 9999 BKN060 10/04 Q1020'),
  input('uppercase-and-trim', '  metar kbos 011455z 27012g20kt 10sm few020 bkn060 18/10 a2992  '),
  input('cloud-base-source-ceiling', 'KBOS 011455Z 27004KT 10SM FEW200 10/04 Q1013'),
  input('cavok-retains-source-cloud-base', 'KBOS 011455Z 27004KT CAVOK BKN005 10/04 Q1013'),
  input('missing-station-time', 'METAR KBOS 27010KT'),
  ...[-1000, -430, 11000, 12000, 20000, 32000, 47000, 71000, 86000, 100000].map(altitude =>
    input(`isa-temperature-${altitude}`, 'KJAC 011450Z 22004KT 10SM CLR 10/04 Q1020', '2026-11-01T15:00:00Z', altitude)),
];
const bits = (value: number) => {
  const data = new DataView(new ArrayBuffer(8));
  data.setFloat64(0, value, false);
  return data.getBigUint64(0, false).toString(16).padStart(16, '0');
};
function numericBits(value: unknown, path = '', out: Record<string, string> = {}): Record<string, string> {
  if (typeof value === 'number') out[path] = bits(value);
  else if (value && typeof value === 'object') {
    for (const [key, child] of Object.entries(value)) numericBits(child, path ? `${path}.${key}` : key, out);
  }
  return out;
}
const sourcePath = resolve(import.meta.dirname, '../../src/world/metar.ts');
const recorded = cases.map(item => {
  try {
    const expected = parseMetar(item.raw, item.base, new Date(item.now), item.stationElevationMsl);
    return { ...item, nowMs: new Date(item.now).getTime(), expected, numericBits: numericBits(expected) };
  } catch {
    return { ...item, nowMs: new Date(item.now).getTime(), expectedError: true };
  }
});
const fixture = {
  schemaVersion: 1,
  source: 'src/world/metar.ts',
  sourceSha256: createHash('sha256').update(readFileSync(sourcePath)).digest('hex'),
  oracle: { node: process.version, v8: process.versions.v8, arch: process.arch },
  cases: recorded,
};
writeFileSync(resolve(import.meta.dirname, '../../crates/vfs-world/tests/fixtures/metar.json'), `${JSON.stringify(fixture, null, 2)}\n`);
