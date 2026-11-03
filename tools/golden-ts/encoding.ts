import { createHash } from 'node:crypto';
import { gzipSync } from 'node:zlib';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';

export const sha256 = (bytes: string | Uint8Array) => createHash('sha256').update(bytes).digest('hex');
export const runtime = {
  node: process.versions.node,
  v8: process.versions.v8,
  platform: process.platform,
  arch: process.arch,
};
export function bits(value: number): string {
  const data = new DataView(new ArrayBuffer(8));
  data.setFloat64(0, value, false);
  return data.getBigUint64(0, false).toString(16).padStart(16, '0');
}
export function fromBits(value: string): number {
  if (!/^[0-9a-f]{16}$/.test(value)) throw new Error('Invalid f64 bit string');
  const data = new DataView(new ArrayBuffer(8));
  data.setBigUint64(0, BigInt('0x' + value), false);
  return data.getFloat64(0, false);
}
const integerFields = new Set(['rng', 'version', 'sequence', 'turbulenceSeed', 'iterations']);
export function encode(value: unknown, field = ''): unknown {
  if (typeof value === 'number') return integerFields.has(field) ? value : bits(value);
  if (ArrayBuffer.isView(value)) return Array.from(value as unknown as ArrayLike<number>, (v) => bits(v));
  if (Array.isArray(value)) return value.map((v) => encode(v));
  if (value && typeof value === 'object')
    return Object.fromEntries(Object.entries(value).map(([key, v]) => [key, encode(v, key)]));
  return value;
}
export function writeJson(path: string, value: unknown) {
  mkdirSync(dirname(path), { recursive: true });
  const text = JSON.stringify(value, null, 2) + '\n';
  writeFileSync(path, text);
  return { sha256: sha256(text), bytes: Buffer.byteLength(text) };
}
export function writeRows(path: string, rows: unknown[]) {
  const text = rows.map((row) => JSON.stringify(row)).join('\n') + '\n';
  const zipped = gzipSync(text, { level: 9 });
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, zipped);
  return { sha256: sha256(zipped), decodedSha256: sha256(text), bytes: zipped.length, rows: rows.length };
}
