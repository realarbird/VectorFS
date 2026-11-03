/** Extra V8 edge corpus; independent of the frozen flight scenarios and limits. */
import { writeJson, bits, runtime } from './encoding';
import { resolve } from 'node:path';
const values = [
  -Infinity,
  -Number.MAX_VALUE,
  -1e300,
  -1e20,
  -1e6,
  -2 * Math.PI,
  -Math.PI,
  -Math.PI / 2,
  -1,
  -0.7853981633974483,
  -0.5,
  -Number.MIN_VALUE,
  -0,
  0,
  Number.MIN_VALUE,
  1e-300,
  0.01,
  0.1,
  0.5,
  0.7853981633974483,
  1,
  Math.PI / 2,
  Math.PI,
  2 * Math.PI,
  1e6,
  1e20,
  1e300,
  Number.MAX_VALUE,
  Infinity,
  NaN,
];
let rng = 0x7319a42d;
const random = () => {
  rng ^= rng << 13;
  rng ^= rng >>> 17;
  rng ^= rng << 5;
  return (rng >>> 0) / 4294967296;
};
const rows: { operation: string; input: string[]; output: string }[] = [];
function record(operation: string, input: number[]) {
  const result = (Math as unknown as Record<string, (...args: number[]) => number>)[operation]!(...input);
  rows.push({ operation, input: input.map(bits), output: bits(result) });
}
for (const op of ['sin', 'cos', 'tan', 'asin', 'acos', 'atan', 'exp', 'log', 'sqrt'])
  for (const x of values) record(op, [x]);
for (const y of values) for (const x of values) record('atan2', [y, x]);
for (const x of [-Infinity, -10, -2, -1, -0, 0, 0.01, 0.5, 1, 2, 10, Infinity, NaN])
  for (const y of [
    -Infinity,
    -1075,
    -1024,
    -3,
    -2,
    -1.5,
    -1,
    -0.5,
    -0,
    0,
    0.5,
    1,
    1.5,
    2,
    3,
    5.255879812716677,
    1024,
    1075,
    Infinity,
    NaN,
  ])
    record('pow', [x, y]);
for (let i = 0; i < 512; i++) {
  const angle = (random() * 2 - 1) * 10 ** (random() * 600 - 300);
  for (const op of ['sin', 'cos', 'tan', 'atan']) record(op, [angle]);
  const unit = random() * 2 - 1;
  record('asin', [unit]);
  record('acos', [unit]);
  record('atan2', [angle, Math.sin(i) * 1e6]);
  record('exp', [(random() * 2 - 1) * 750]);
  record('log', [10 ** (random() * 600 - 300)]);
  record('pow', [10 ** (random() * 8 - 4), (random() * 2 - 1) * 10]);
}
writeJson(resolve(import.meta.dirname, '../../crates/vfs-core/tests/fdlibm-edges.json'), {
  schemaVersion: 1,
  runtime,
  seed: '7319a42d',
  vectors: rows,
});
console.log(rows.length + ' V8 edge vectors');
