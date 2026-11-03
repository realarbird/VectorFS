// Regenerates the pinned airport subset from original OurAirports CSV downloads.
// Usage: node src/world/tools/build-airports.mjs <airports.csv> <runways.csv> <egm96-15.pgm>
import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';

const ICAO = ['KBOS', 'KJFK', 'KLAX', 'EGLL', 'RJTT', 'KJAC'];
const FOOT = 0.3048;
const OUT_TS = 'src/world/airportData.ts';
const OUT_CSV = 'public/assets/airports-ourairports-subset.csv';

function parseCsv(text) {
  const rows = [];
  let row = [],
    field = '',
    quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c === '"' && text[i + 1] === '"') {
        field += '"';
        i++;
      } else if (c === '"') quoted = false;
      else field += c;
    } else if (c === '"') quoted = true;
    else if (c === ',') {
      row.push(field);
      field = '';
    } else if (c === '\n') {
      row.push(field);
      rows.push(row);
      row = [];
      field = '';
    } else if (c !== '\r') field += c;
  }
  if (field || row.length) {
    row.push(field);
    rows.push(row);
  }
  const header = rows.shift();
  return {
    header,
    rows,
    records: rows.map((r) => Object.fromEntries(header.map((h, i) => [h, r[i] ?? '']))),
  };
}

function parseGeoid(bytes) {
  let pos = 0,
    offset = 0,
    scale = 0;
  const numbers = [];
  while (numbers.length < 3) {
    let end = bytes.indexOf(10, pos);
    const line = bytes.toString('latin1', pos, end);
    pos = end + 1;
    if (line.startsWith('# Offset')) offset = Number(line.split(' ')[2]);
    else if (line.startsWith('# Scale')) scale = Number(line.split(' ')[2]);
    else if (!line.startsWith('#') && !line.startsWith('P5'))
      numbers.push(...line.trim().split(/\s+/).map(Number));
  }
  const [width, height] = numbers;
  return (latDeg, lonDeg) => {
    const fx = (((lonDeg % 360) + 360) % 360) / 0.25,
      fy = (90 - latDeg) / 0.25;
    const x0 = Math.floor(fx),
      y0 = Math.floor(fy),
      tx = fx - x0,
      ty = fy - y0;
    const at = (x, y) => offset + scale * bytes.readUInt16BE(pos + 2 * (y * width + (x % width)));
    const y1 = Math.min(height - 1, y0 + 1);
    return (
      (at(x0, y0) * (1 - tx) + at(x0 + 1, y0) * tx) * (1 - ty) +
      (at(x0, y1) * (1 - tx) + at(x0 + 1, y1) * tx) * ty
    );
  };
}

const groundDistance = (lat0, lon0, lat1, lon1) => {
  const a = 6378137,
    e2 = 0.00669437999014,
    mid = (((lat0 + lat1) / 2) * Math.PI) / 180;
  const w = 1 - e2 * Math.sin(mid) ** 2,
    n = a / Math.sqrt(w),
    m = (a * (1 - e2)) / w ** 1.5;
  return Math.hypot(
    (((lat1 - lat0) * Math.PI) / 180) * m,
    (((lon1 - lon0) * Math.PI) / 180) * n * Math.cos(mid),
  );
};

const [airportsPath, runwaysPath, geoidPath] = process.argv.slice(2);
const airportsRaw = await readFile(airportsPath),
  runwaysRaw = await readFile(runwaysPath);
const airports = parseCsv(airportsRaw.toString('utf8')),
  runways = parseCsv(runwaysRaw.toString('utf8'));
const geoid = parseGeoid(await readFile(geoidPath));
const sha = (b) => createHash('sha256').update(b).digest('hex');
const quote = (s) => (/[",\n]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s);

const output = [];
const subset = [
  `# OurAirports public-domain data. airports.csv sha256 ${sha(airportsRaw)}; runways.csv sha256 ${sha(runwaysRaw)}`,
];
subset.push(['icao', 'name', 'latitude_deg', 'longitude_deg', 'elevation_ft'].join(','));
const rwyLines = [runways.header.join(',')];
for (const icao of ICAO) {
  const a = airports.records.find((r) => r.ident === icao);
  if (!a) throw new Error(`Missing ${icao}`);
  subset.push([icao, quote(a.name), a.latitude_deg, a.longitude_deg, a.elevation_ft].join(','));
  const ends = [];
  for (const r of runways.records.filter((x) => x.airport_ident === icao && x.closed === '0')) {
    rwyLines.push(runways.header.map((h) => quote(r[h])).join(','));
    const [la0, lo0, la1, lo1] = [
      r.le_latitude_deg,
      r.le_longitude_deg,
      r.he_latitude_deg,
      r.he_longitude_deg,
    ].map(Number);
    const measured = groundDistance(la0, lo0, la1, lo1),
      declared = Number(r.length_ft) * FOOT;
    if (Math.abs(measured - declared) / declared > 0.03)
      console.warn(
        `${icao} ${r.le_ident}: endpoints ${measured.toFixed(0)} m, declared ${declared.toFixed(0)} m`,
      );
    const width = Number(r.width_ft) * FOOT;
    const e0 = Number(r.le_elevation_ft) * FOOT,
      e1 = Number(r.he_elevation_ft) * FOOT;
    const row = (id, a0, o0, h0, a1, o1, h1, disp) =>
      `    runway(${JSON.stringify(id)},${a0},${o0},${h0.toFixed(2)},${a1},${o1},${h1.toFixed(2)},${width.toFixed(2)},${(Number(disp || 0) * FOOT).toFixed(1)},${geoid(a0, o0).toFixed(2)}),`;
    ends.push(row(r.le_ident, la0, lo0, e0, la1, lo1, e1, r.le_displaced_threshold_ft));
    ends.push(row(r.he_ident, la1, lo1, e1, la0, lo0, e0, r.he_displaced_threshold_ft));
  }
  output.push(
    `  {icao:${JSON.stringify(icao)},name:${JSON.stringify(a.name)},lat:${a.latitude_deg},lon:${a.longitude_deg},elevation:${(Number(a.elevation_ft) * FOOT).toFixed(2)},runways:[\n${ends.join('\n')}\n  ]},`,
  );
}
await writeFile(
  OUT_TS,
  `// Generated by src/world/tools/build-airports.mjs from OurAirports public-domain CSV. Do not edit by hand.
// Fields: degrees, MSL metres; displaced threshold metres; EGM96 undulation metres.
// airports.csv sha256 ${sha(airportsRaw)}
// runways.csv sha256 ${sha(runwaysRaw)}
export interface RawRunway { id:string; lat:number; lon:number; elevation:number; endLat:number; endLon:number; endElevation:number; width:number; displaced:number; undulation:number }
export interface RawAirport { icao:string; name:string; lat:number; lon:number; elevation:number; runways:RawRunway[] }
const runway=(id:string,lat:number,lon:number,elevation:number,endLat:number,endLon:number,endElevation:number,width:number,displaced:number,undulation:number):RawRunway=>({id,lat,lon,elevation,endLat,endLon,endElevation,width,displaced,undulation});
export const RAW_AIRPORTS:RawAirport[]=[
${output.join('\n')}
];
`,
);
await writeFile(OUT_CSV, `${subset.join('\n')}\n\n${rwyLines.join('\n')}\n`);
console.log(`airports ${ICAO.length}, runway ends ${output.join('').split('runway(').length - 1}`);
