import { mkdtemp, mkdir, rm, symlink, writeFile } from 'node:fs/promises';
import type { AddressInfo } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { CONTENT_SECURITY_POLICY, createAppServer, resolveStaticPath } from '../../server/index.mjs';

const tempDirs: string[] = [];

async function makeTempDir(): Promise<string> {
  const dir = await mkdtemp(join(tmpdir(), 'vectorfs-static-'));
  tempDirs.push(dir);
  return dir;
}

afterEach(async () => {
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir) await rm(dir, { recursive: true, force: true });
  }
});

describe('static path resolution and production HTTP server', () => {
  it('resolves valid paths inside root and rejects traversal, dotfiles, backslashes and malformed encodings', () => {
    const root = '/srv/vectorfs/dist';
    expect(resolveStaticPath(root, '/')).toBe(join(root, 'index.html'));
    expect(resolveStaticPath(root, '/cesium/')).toBe(join(root, 'cesium', 'index.html'));
    expect(resolveStaticPath(root, '/assets/app.js')).toBe(join(root, 'assets', 'app.js'));

    for (const unsafe of [
      'relative/path.js',
      '/../package.json',
      '/%2e%2e/package.json',
      '/assets/../../etc/passwd',
      '/.env',
      '/assets/.DS_Store',
      '/assets\\app.js',
      '/assets/\0app.js',
      '/%E0%A4%A',
    ]) {
      expect(resolveStaticPath(root, unsafe)).toBeUndefined();
    }
  });

  it('serves static files with security headers and ETags, routes /api/metar, and blocks symlink escapes', async () => {
    const sandbox = await makeTempDir();
    const root = join(sandbox, 'dist');
    const outside = join(sandbox, 'outside-secret.txt');
    await mkdir(join(root, 'assets'), { recursive: true });
    await writeFile(join(root, 'index.html'), '<!doctype html><title>VectorFS</title>');
    await writeFile(join(root, 'assets', 'sim.wasm'), Buffer.from([0x00, 0x61, 0x73, 0x6d]));
    await writeFile(join(root, '.hidden'), 'should not serve');
    await writeFile(outside, 'outside secret');
    await symlink(outside, join(root, 'escape.txt'));

    const server = await createAppServer({
      root,
      handleMetar: async (_req, res) => {
        const payload = JSON.stringify({
          raw: 'METAR KBOS 011654Z 27010KT 10SM CLR',
          fetchedAt: '2026-11-01T16:55:00.000Z',
          stale: false,
        });
        res.writeHead(200, {
          'content-type': 'application/json; charset=utf-8',
          'content-length': Buffer.byteLength(payload),
        });
        res.end(payload);
      },
    });

    await new Promise<void>((resolve, reject) => {
      const timer = setTimeout(() => {
        try {
          server.close();
        } catch {}
        reject(new Error('Server listen timed out'));
      }, 5000);
      server.once('error', (error) => {
        clearTimeout(timer);
        reject(error);
      });
      server.listen(0, '127.0.0.1', () => {
        clearTimeout(timer);
        resolve();
      });
    });
    try {
      const { port } = server.address() as AddressInfo;
      const base = `http://127.0.0.1:${port}`;

      const indexRes = await fetch(`${base}/`);
      expect(indexRes.status).toBe(200);
      expect(await indexRes.text()).toContain('VectorFS');
      expect(indexRes.headers.get('content-security-policy')).toBe(CONTENT_SECURITY_POLICY);
      expect(indexRes.headers.get('x-content-type-options')).toBe('nosniff');
      expect(indexRes.headers.get('cross-origin-opener-policy')).toBe('same-origin');

      const etag = indexRes.headers.get('etag');
      expect(etag).toBeTruthy();
      const notModified = await fetch(`${base}/`, { headers: { 'if-none-match': etag! } });
      expect(notModified.status).toBe(304);

      const wasmHead = await fetch(`${base}/assets/sim.wasm`, { method: 'HEAD' });
      expect(wasmHead.status).toBe(200);
      expect(wasmHead.headers.get('content-type')).toBe('application/wasm');
      expect(wasmHead.headers.get('content-length')).toBe('4');
      expect(await wasmHead.text()).toBe('');

      const metarRes = await fetch(`${base}/api/metar?station=KBOS`);
      expect(metarRes.status).toBe(200);
      expect(((await metarRes.json()) as { raw: string }).raw).toContain('KBOS');

      const symlinkEscape = await fetch(`${base}/escape.txt`);
      expect(symlinkEscape.status).toBe(404);

      const dotfileRes = await fetch(`${base}/.hidden`);
      expect(dotfileRes.status).toBe(404);

      const dirWithoutIndex = await fetch(`${base}/assets`);
      expect(dirWithoutIndex.status).toBe(404);

      const postStatic = await fetch(`${base}/index.html`, { method: 'POST' });
      expect(postStatic.status).toBe(405);
      expect(postStatic.headers.get('allow')).toBe('GET, HEAD');
    } finally {
      await new Promise<void>((resolve) => server.close(() => resolve()));
    }
  });
});
