import { inflateSync } from 'node:zlib';

/** PNG decoder for the RGB, RGBA and indexed 8-bit Terrarium fixtures. No browser colour conversion. */
export function decodePng(bytes: Uint8Array): Uint8ClampedArray {
  const input = Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (!input.subarray(0, 8).equals(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10])))
    throw new Error('Invalid PNG signature');
  let width = 0,
    height = 0,
    color = -1,
    palette: Buffer<ArrayBufferLike> = Buffer.alloc(0);
  const chunks: Buffer[] = [];
  for (let at = 8; at + 12 <= input.length;) {
    const size = input.readUInt32BE(at),
      name = input.toString('ascii', at + 4, at + 8);
    if (at + size + 12 > input.length) throw new Error('Truncated PNG chunk');
    const data = input.subarray(at + 8, at + 8 + size);
    if (name === 'IHDR') {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      color = data[9]!;
      if (data[8] !== 8 || data[10] !== 0 || data[11] !== 0 || data[12] !== 0)
        throw new Error('Fixture PNG requires non-interlaced 8-bit encoding');
    } else if (name === 'IDAT') chunks.push(data);
    else if (name === 'PLTE') palette = data;
    at += size + 12;
    if (name === 'IEND') break;
  }
  const channels = color === 2 ? 3 : color === 6 ? 4 : color === 3 ? 1 : 0;
  if (width !== 256 || height !== 256 || !channels) throw new Error('Unexpected Terrarium PNG format');
  const raw = inflateSync(Buffer.concat(chunks)),
    stride = width * channels;
  if (raw.length !== height * (stride + 1)) throw new Error('Invalid PNG scanline length');
  const decoded = new Uint8Array(height * stride);
  const paeth = (a: number, b: number, c: number) => {
    const p = a + b - c,
      da = Math.abs(p - a),
      db = Math.abs(p - b),
      dc = Math.abs(p - c);
    return da <= db && da <= dc ? a : db <= dc ? b : c;
  };
  for (let y = 0; y < height; y++) {
    const type = raw[y * (stride + 1)]!;
    if (type > 4) throw new Error('Unknown PNG filter');
    for (let x = 0; x < stride; x++) {
      const i = y * stride + x,
        left = x >= channels ? decoded[i - channels]! : 0;
      const above = y ? decoded[i - stride]! : 0,
        corner = y && x >= channels ? decoded[i - stride - channels]! : 0;
      const prediction =
        type === 0
          ? 0
          : type === 1
            ? left
            : type === 2
              ? above
              : type === 3
                ? Math.floor((left + above) / 2)
                : paeth(left, above, corner);
      decoded[i] = (raw[y * (stride + 1) + x + 1]! + prediction) & 255;
    }
  }
  const rgba = new Uint8ClampedArray(width * height * 4);
  for (let i = 0; i < width * height; i++) {
    const src = i * channels,
      out = i * 4;
    if (color === 3) {
      const index = decoded[src]! * 3;
      if (index + 2 >= palette.length) throw new Error('Invalid palette index');
      rgba[out] = palette[index]!;
      rgba[out + 1] = palette[index + 1]!;
      rgba[out + 2] = palette[index + 2]!;
    } else {
      rgba[out] = decoded[src]!;
      rgba[out + 1] = decoded[src + 1]!;
      rgba[out + 2] = decoded[src + 2]!;
    }
    rgba[out + 3] = color === 6 ? decoded[src + 3]! : 255;
  }
  return rgba;
}
export function heightBytes(rgba: Uint8ClampedArray): Buffer {
  const result = Buffer.alloc(256 * 256 * 4);
  for (let i = 0; i < 256 * 256; i++)
    result.writeFloatLE(rgba[i * 4]! * 256 + rgba[i * 4 + 1]! + rgba[i * 4 + 2]! / 256 - 32768, i * 4);
  return result;
}
