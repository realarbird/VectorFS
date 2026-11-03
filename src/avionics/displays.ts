import { clamp, DEG, FOOT, KNOT, wrap360, wrapPi } from '../physics/math';
import { distanceBearing } from '../physics/geodesy';
import type { SimulationSnapshot, Weather } from '../physics/types';
import type { Airport, Runway } from '../world/airports';
import { TRAINER } from '../physics/aircraft';
const C = {
  panel: '#0B0D10',
  line: '#2A303C',
  white: '#F0F2F5',
  muted: '#87929F',
  green: '#4ADE80',
  cyan: '#65D6ED',
  amber: '#EAB308',
  red: '#EF4444',
};
function context(canvas: HTMLCanvasElement, width: number, height: number) {
  const dpr = Math.min(devicePixelRatio || 1, 2),
    w = Math.max(1, canvas.clientWidth),
    h = Math.max(1, canvas.clientHeight);
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  const c = canvas.getContext('2d')!;
  c.setTransform(1, 0, 0, 1, 0, 0);
  c.clearRect(0, 0, canvas.width, canvas.height);
  c.fillStyle = C.panel;
  c.fillRect(0, 0, canvas.width, canvas.height);
  const scale = Math.min(canvas.width / width, canvas.height / height);
  c.setTransform(
    scale,
    0,
    0,
    scale,
    (canvas.width - width * scale) / 2,
    (canvas.height - height * scale) / 2,
  );
  c.font = '11px "IBM Plex Mono", monospace';
  c.textBaseline = 'middle';
  c.lineWidth = 1;
  return c;
}
function line(
  c: CanvasRenderingContext2D,
  x: number,
  y: number,
  x2: number,
  y2: number,
  color = C.white,
  width = 1,
) {
  c.strokeStyle = color;
  c.lineWidth = width;
  c.beginPath();
  c.moveTo(x, y);
  c.lineTo(x2, y2);
  c.stroke();
}
function text(
  c: CanvasRenderingContext2D,
  t: string,
  x: number,
  y: number,
  size = 11,
  color = C.white,
  align: CanvasTextAlign = 'left',
) {
  c.font = `${size}px "IBM Plex Mono", monospace`;
  c.textAlign = align;
  c.fillStyle = color;
  c.fillText(t, x, y);
}
function box(
  c: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  fill = C.panel,
  border = C.line,
) {
  c.fillStyle = fill;
  c.fillRect(x, y, w, h);
  c.strokeStyle = border;
  c.lineWidth = 1;
  c.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1);
}
function waiting(c: CanvasRenderingContext2D, w: number, h: number) {
  text(c, 'AWAITING SENSOR DATA', w / 2, h / 2, 12, C.muted, 'center');
}
export function drawPFD(canvas: HTMLCanvasElement, snapshot: SimulationSnapshot | undefined, qnh: number) {
  const c = context(canvas, 460, 320);
  if (!snapshot) {
    waiting(c, 460, 320);
    return;
  }
  const s = snapshot.sensors,
    ap = snapshot.autopilot,
    kias = s.ias / KNOT,
    feet = s.altitudeIndicated / FOOT,
    fpm = (s.verticalSpeed / FOOT) * 60;
  box(c, 0, 0, 460, 26);
  line(c, 150, 0, 150, 26, C.line);
  line(c, 310, 0, 310, 26, C.line);
  text(
    c,
    ap.enabled ? (ap.headingHold ? 'HDG' : 'ROL') : 'MANUAL',
    75,
    13,
    12,
    ap.enabled ? C.green : C.white,
    'center',
  );
  text(
    c,
    ap.enabled
      ? ap.verticalMode === 'altitude'
        ? 'ALT'
        : ap.verticalMode === 'verticalSpeed'
          ? 'VS'
          : 'PIT'
      : 'PFD',
    230,
    13,
    12,
    ap.enabled ? C.green : C.white,
    'center',
  );
  text(
    c,
    ap.enabled && ap.throttleHold ? 'AT ASSIST' : 'TRIM',
    385,
    13,
    12,
    ap.enabled && ap.throttleHold ? C.green : C.white,
    'center',
  );
  c.save();
  c.beginPath();
  c.rect(81, 33, 286, 230);
  c.clip();
  c.translate(224, 155);
  c.rotate(-s.roll);
  c.translate(0, (s.pitch / DEG) * 3.4);
  c.fillStyle = '#275985';
  c.fillRect(-520, -1000, 1040, 1000);
  c.fillStyle = '#57452F';
  c.fillRect(-520, 0, 1040, 1000);
  line(c, -520, 0, 520, 0, C.white, 2);
  for (let angle = -90; angle <= 90; angle += 5) {
    if (angle === 0) continue;
    const y = -angle * 3.4,
      w = angle % 10 === 0 ? 53 : 26;
    line(c, -w, y, w, y, C.white, 1);
    if (angle % 10 === 0) {
      text(c, String(Math.abs(angle)), -w - 8, y, 10, C.white, 'right');
      text(c, String(Math.abs(angle)), w + 8, y, 10);
    }
  }
  c.restore();
  c.save();
  c.translate(224, 155);
  c.strokeStyle = C.white;
  c.lineWidth = 1;
  c.beginPath();
  c.arc(0, 0, 102, -150 * DEG, -30 * DEG);
  c.stroke();
  for (const bank of [-60, -45, -30, -20, -10, 0, 10, 20, 30, 45, 60]) {
    const a = (-90 + bank) * DEG;
    line(
      c,
      Math.cos(a) * 102,
      Math.sin(a) * 102,
      Math.cos(a) * (Math.abs(bank) % 30 === 0 ? 91 : 96),
      Math.sin(a) * (Math.abs(bank) % 30 === 0 ? 91 : 96),
    );
  }
  c.rotate(-s.roll);
  c.beginPath();
  c.moveTo(0, -101);
  c.lineTo(-5, -111);
  c.lineTo(5, -111);
  c.closePath();
  c.fillStyle = C.white;
  c.fill();
  c.restore();
  line(c, 178, 155, 205, 155, C.amber, 3);
  line(c, 205, 155, 205, 162, C.amber, 3);
  line(c, 243, 155, 270, 155, C.amber, 3);
  line(c, 243, 155, 243, 162, C.amber, 3);
  box(c, 221, 152, 6, 6, C.amber, C.amber);
  const tapeY = 44,
    tapeH = 215,
    center = 155;
  box(c, 7, tapeY, 66, tapeH, '#171D25');
  for (let k = Math.floor((kias - 45) / 10) * 10; k < kias + 50; k += 10) {
    if (k < 0) continue;
    const y = center + (kias - k) * 2.5;
    if (y < tapeY + 5 || y > tapeY + tapeH - 4) continue;
    line(c, 55, y, 72, y);
    text(c, String(k), 49, y, 12, C.white, 'right');
    line(c, 64, y - 12.5, 72, y - 12.5);
  }
  const speedBand = (low: number, high: number, color: string) => {
    const top = clamp(center + (kias - high) * 2.5, tapeY, tapeY + tapeH),
      bottom = clamp(center + (kias - low) * 2.5, tapeY, tapeY + tapeH);
    c.fillStyle = color;
    c.fillRect(69, top, 4, bottom - top);
  };
  speedBand(TRAINER.vSpeeds.stallClean / KNOT, 129, C.green);
  speedBand(129, 163, C.amber);
  speedBand(163, 300, C.red);
  box(c, 2, 140, 70, 31, C.panel, C.white);
  text(c, kias.toFixed(0).padStart(3, ' '), 61, 155, 23, C.white, 'right');
  text(c, 'KIAS', 40, 248, 9, C.muted, 'center');
  text(
    c,
    ap.airspeed / KNOT < 1000 ? `${Math.round(ap.airspeed / KNOT)} KT` : '---',
    39,
    34,
    11,
    C.cyan,
    'center',
  );
  box(c, 386, tapeY, 67, tapeH, '#171D25');
  for (let alt = Math.floor((feet - 450) / 100) * 100; alt < feet + 450; alt += 100) {
    const y = center + (feet - alt) * 0.27;
    if (y < tapeY + 5 || y > tapeY + tapeH - 4) continue;
    line(c, 387, y, 399, y);
    text(c, String(alt), 449, y, 11, C.white, 'right');
    line(c, 387, y - 13.5, 393, y - 13.5);
  }
  box(c, 384, 140, 74, 31, C.panel, C.white);
  text(c, Math.round(feet).toLocaleString('en-US'), 451, 155, 20, C.white, 'right');
  text(c, `${Math.round(ap.altitude / FOOT).toLocaleString('en-US')}`, 420, 34, 11, C.cyan, 'center');
  line(c, 376, 67, 376, 240, C.muted);
  for (const rate of [-2000, -1000, 0, 1000, 2000]) {
    const y = 155 - rate / 25;
    line(c, 371, y, 381, y, C.white);
  }
  const vy = 155 - clamp(fpm, -2200, 2200) / 25;
  c.fillStyle = C.white;
  c.beginPath();
  c.moveTo(367, vy);
  c.lineTo(374, vy - 4);
  c.lineTo(374, vy + 4);
  c.fill();
  text(c, `${fpm >= 0 ? '+' : ''}${Math.round(fpm / 10) * 10}`, 373, 270, 10, C.white, 'right');
  text(c, 'FPM', 382, 281, 8, C.muted, 'right');
  line(c, 198, 246, 250, 246);
  line(c, 215, 240, 215, 252);
  line(c, 233, 240, 233, 252);
  c.beginPath();
  c.arc(224 + clamp(s.slip, -0.25, 0.25) * 90, 246, 5, 0, Math.PI * 2);
  c.fillStyle = C.white;
  c.fill();
  box(c, 82, 267, 285, 29);
  const hdg = s.heading;
  for (let d = -40; d <= 40; d += 5) {
    const direction = wrap360(Math.round(hdg / 5) * 5 + d),
      delta = wrapPi((direction - hdg) * DEG) / DEG,
      x = 224 + delta * 3.4;
    if (x < 85 || x > 364) continue;
    line(c, x, 268, x, direction % 10 === 0 ? 276 : 272);
    if (direction % 10 === 0)
      text(
        c,
        ({ 0: 'N', 90: 'E', 180: 'S', 270: 'W' } as Record<number, string>)[direction] ??
          String(direction / 10).padStart(2, '0'),
        x,
        286,
        9,
        C.white,
        'center',
      );
  }
  box(c, 201, 268, 46, 27);
  text(c, Math.round(hdg).toString().padStart(3, '0'), 224, 281, 16, C.white, 'center');
  text(c, `${s.mach.toFixed(3)} M`, 7, 280, 10);
  text(c, `TAS ${Math.round(s.tas / KNOT)}`, 7, 295, 10, C.muted);
  text(c, `RA ${Math.max(0, Math.round(s.agl / FOOT))}`, 83, 309, 11, C.white);
  text(c, 'HDG TRUE', 224, 309, 9, C.muted, 'center');
  text(c, `${qnh.toFixed(1)} HPA`, 453, 309, 10, C.cyan, 'right');
  if (s.stall > 0.02) {
    box(c, 174, 214, 100, 22, '#3A2013', C.amber);
    text(c, 'STALL', 224, 225, 13, C.amber, 'center');
  }
  if (!s.valid) {
    box(c, 150, 129, 150, 40, C.panel, C.red);
    text(c, 'ADC / AHRS', 225, 149, 15, C.red, 'center');
  }
}
export function drawND(
  canvas: HTMLCanvasElement,
  snapshot: SimulationSnapshot | undefined,
  airports: readonly Airport[],
  runway: Runway,
  weather: Weather,
  history: SimulationSnapshot[],
) {
  const c = context(canvas, 350, 320);
  if (!snapshot) {
    waiting(c, 350, 320);
    return;
  }
  const s = snapshot.sensors,
    cx = 175,
    cy = 171,
    radius = 119,
    range = 10 * 1852;
  text(c, 'GPS', 10, 15, 11, C.green);
  text(c, `TRK ${Math.round(s.track).toString().padStart(3, '0')} TRUE`, 175, 15, 11, C.white, 'center');
  text(c, '10 NM', 340, 15, 10, C.cyan, 'right');
  c.save();
  c.beginPath();
  c.arc(cx, cy, radius + 5, 0, Math.PI * 2);
  c.clip();
  for (const r of [radius * 0.5, radius]) {
    c.strokeStyle = C.line;
    c.setLineDash(r === radius ? [] : [3, 4]);
    c.beginPath();
    c.arc(cx, cy, r, 0, Math.PI * 2);
    c.stroke();
  }
  c.setLineDash([]);
  const project = (lat: number, lon: number) => {
    const [distance, bearing] = distanceBearing(s.location, { lat, lon, altitude: 0 }),
      angle = bearing - s.heading * DEG;
    return [
      cx + ((Math.sin(angle) * distance) / range) * radius,
      cy - ((Math.cos(angle) * distance) / range) * radius,
    ];
  };
  c.beginPath();
  c.strokeStyle = '#79838E';
  c.lineWidth = 1;
  let first = true;
  for (const sample of history.slice(-1800)) {
    const [x, y] = project(sample.sensors.location.lat, sample.sensors.location.lon);
    if (first) {
      c.moveTo(x, y);
      first = false;
    } else c.lineTo(x, y);
  }
  c.stroke();
  for (const airport of airports) {
    const [x, y] = project(airport.lat, airport.lon);
    if (Math.hypot(x - cx, y - cy) > radius) continue;
    line(c, x - 4, y, x + 4, y, C.white);
    line(c, x, y - 4, x, y + 4, C.white);
    text(c, airport.icao, x + 7, y - 6, 10);
  }
  const [x0, y0] = project(runway.lat, runway.lon),
    [x1, y1] = project(runway.endLat, runway.endLon);
  line(c, x0, y0, x1, y1, C.cyan, 4);
  const [rd, rb] = distanceBearing(s.location, { lat: runway.lat, lon: runway.lon, altitude: 0 });
  const dh = wrapPi((s.track - s.heading) * DEG);
  line(
    c,
    cx,
    cy,
    cx + ((Math.sin(dh) * s.groundSpeed * 120) / range) * radius,
    cy - ((Math.cos(dh) * s.groundSpeed * 120) / range) * radius,
    C.green,
    1,
  );
  c.restore();
  for (let bearing = 0; bearing < 360; bearing += 10) {
    const a = (bearing - s.heading - 90) * DEG,
      r = radius;
    line(
      c,
      cx + Math.cos(a) * r,
      cy + Math.sin(a) * r,
      cx + Math.cos(a) * (r - 6),
      cy + Math.sin(a) * (r - 6),
    );
    if (bearing % 30 === 0)
      text(
        c,
        ({ 0: 'N', 90: 'E', 180: 'S', 270: 'W' } as Record<number, string>)[bearing] ??
          String(bearing / 10).padStart(2, '0'),
        cx + Math.cos(a) * (r - 17),
        cy + Math.sin(a) * (r - 17),
        11,
        C.white,
        'center',
      );
  }
  c.fillStyle = C.amber;
  c.beginPath();
  c.moveTo(cx, cy - 12);
  c.lineTo(cx - 7, cy + 9);
  c.lineTo(cx, cy + 5);
  c.lineTo(cx + 7, cy + 9);
  c.closePath();
  c.fill();
  text(c, `GS ${Math.round(s.groundSpeed / KNOT)}`, 10, 40, 11);
  text(c, `TAS ${Math.round(s.tas / KNOT)}`, 10, 56, 10, C.muted);
  text(
    c,
    `${Math.round(weather.windDirection).toString().padStart(3, '0')}/${Math.round(weather.windSpeed / KNOT)} KT`,
    340,
    40,
    10,
    C.white,
    'right',
  );
  text(c, `RWY ${runway.id}`, 10, 302, 11, C.cyan);
  text(c, `${(rd / 1852).toFixed(1)} NM`, 340, 285, 12, C.white, 'right');
  text(
    c,
    `BRG ${Math.round(wrap360(rb / DEG))
      .toString()
      .padStart(3, '0')}`,
    340,
    302,
    10,
    C.muted,
    'right',
  );
}
export function drawEngine(canvas: HTMLCanvasElement, snapshot: SimulationSnapshot | undefined) {
  const c = context(canvas, 170, 320);
  if (!snapshot) {
    waiting(c, 170, 320);
    return;
  }
  const s = snapshot.sensors;
  text(c, 'POWERPLANT', 85, 15, 10, C.muted, 'center');
  const cx = 85,
    cy = 100,
    r = 57;
  for (let n = 0; n <= 3000; n += 100) {
    const a = (-220 + (n / 3000) * 260) * DEG,
      color = n >= 2700 ? C.red : n >= 2100 ? C.green : C.white;
    line(
      c,
      cx + Math.cos(a) * r,
      cy + Math.sin(a) * r,
      cx + Math.cos(a) * (r - (n % 500 === 0 ? 9 : 4)),
      cy + Math.sin(a) * (r - (n % 500 === 0 ? 9 : 4)),
      color,
      2,
    );
    if (n % 1000 === 0)
      text(
        c,
        String(n / 100),
        cx + Math.cos(a) * (r - 20),
        cy + Math.sin(a) * (r - 20),
        10,
        C.muted,
        'center',
      );
  }
  const a = (-220 + (clamp(s.rpm, 0, 3000) / 3000) * 260) * DEG;
  line(c, cx, cy, cx + Math.cos(a) * (r - 12), cy + Math.sin(a) * (r - 12), C.white, 2);
  text(c, String(Math.round(s.rpm)), cx, 143, 23, s.rpm > 2700 ? C.red : C.white, 'center');
  text(c, 'RPM', cx, 163, 10, C.muted, 'center');
  const rows: [string, string, string][] = [
    ['FUEL', `${(s.fuel / 2.721554).toFixed(1)}`, 'US GAL'],
    ['FLOW', `${((s.fuelFlow * 3600) / 2.721554).toFixed(1)}`, 'GPH'],
    ['THR', `${Math.round(s.throttle * 100)}`, '%'],
    ['FLAPS', `${Math.round(s.flaps * 30)}`, 'DEG'],
    ['TRIM', `${Math.round(s.trim * 100)}`, '%'],
  ];
  rows.forEach(([label, value, unit], i) => {
    const y = 191 + i * 25;
    line(c, 12, y - 12, 158, y - 12, C.line);
    text(c, label, 12, y, 9, C.muted);
    text(c, value, 128, y, 14, C.white, 'right');
    text(c, unit, 158, y, 8, C.muted, 'right');
  });
}
export function drawEngineering(canvas: HTMLCanvasElement, history: SimulationSnapshot[]) {
  const c = context(canvas, 800, 160);
  text(c, 'ALTITUDE HISTORY / MSL', 10, 12, 10, C.muted);
  const points = history.slice(-1200);
  if (points.length < 2) return;
  let min = Math.min(...points.map((p) => p.sensors.msl)),
    max = Math.max(...points.map((p) => p.sensors.msl));
  if (max - min < 20) {
    min -= 10;
    max += 10;
  }
  for (let i = 0; i < 4; i++) {
    const y = 30 + i * 35;
    line(c, 65, y, 790, y, C.line);
    text(c, `${Math.round((max - ((max - min) * i) / 3) / FOOT)}`, 55, y, 9, C.muted, 'right');
  }
  c.strokeStyle = C.green;
  c.beginPath();
  const t0 = points[0].state.time,
    t1 = points[points.length - 1].state.time;
  points.forEach((p, i) => {
    const x = 65 + ((p.state.time - t0) / Math.max(0.01, t1 - t0)) * 725,
      y = 135 - ((p.sensors.msl - min) / (max - min)) * 105;
    if (i === 0) c.moveTo(x, y);
    else c.lineTo(x, y);
  });
  c.stroke();
  text(c, `${Math.round(t0)} S`, 65, 151, 9, C.muted);
  text(c, `${Math.round(t1)} S`, 790, 151, 9, C.muted, 'right');
}
