// Production server: static dist files plus the same-origin METAR endpoint. Node built-ins only.
import { createReadStream } from 'node:fs';
import { realpath, stat } from 'node:fs/promises';
import { createServer } from 'node:http';
import { dirname, extname, join, resolve, sep } from 'node:path';
import { pipeline } from 'node:stream/promises';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { handleMetar as defaultHandleMetar } from './metar.mjs';

const REMOTE_TILES =
  'https://server.arcgisonline.com https://gibs.earthdata.nasa.gov https://elevation-tiles-prod.s3.amazonaws.com';

export const CONTENT_SECURITY_POLICY = [
  "default-src 'self'",
  "base-uri 'self'",
  "object-src 'none'",
  "frame-ancestors 'none'",
  "script-src 'self' 'wasm-unsafe-eval' blob:",
  "worker-src 'self' blob:",
  "style-src 'self' 'unsafe-inline'",
  `img-src 'self' data: blob: ${REMOTE_TILES}`,
  `connect-src 'self' data: blob: ${REMOTE_TILES}`,
  "font-src 'self' data:",
  "media-src 'self' blob:",
].join('; ');

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.map': 'application/json; charset=utf-8',
  '.xml': 'application/xml; charset=utf-8',
  '.txt': 'text/plain; charset=utf-8',
  '.csv': 'text/csv; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.ktx2': 'image/ktx2',
  '.ico': 'image/x-icon',
  '.wasm': 'application/wasm',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.ttf': 'font/ttf',
  '.ogg': 'audio/ogg',
  '.mp3': 'audio/mpeg',
  '.wav': 'audio/wav',
  '.glb': 'model/gltf-binary',
  '.gltf': 'model/gltf+json',
};

const SECURITY_HEADERS = {
  'content-security-policy': CONTENT_SECURITY_POLICY,
  'x-content-type-options': 'nosniff',
  'referrer-policy': 'no-referrer',
  'cross-origin-opener-policy': 'same-origin',
};

/** Maps a raw request path to a path inside root, or undefined when it must not be served. */
export function resolveStaticPath(root, requestPath) {
  let decoded;
  try {
    decoded = decodeURIComponent(requestPath);
  } catch {
    return undefined;
  }
  if (!decoded.startsWith('/') || decoded.includes('\0') || decoded.includes('\\')) return undefined;
  const segments = decoded.split('/').filter((part) => part !== '');
  if (segments.some((part) => part.startsWith('.'))) return undefined;
  const file = decoded.endsWith('/') ? join(root, ...segments, 'index.html') : join(root, ...segments);
  return file === root || file.startsWith(root + sep) ? file : undefined;
}

function plain(req, res, status, message, headers = {}) {
  res.writeHead(status, {
    ...SECURITY_HEADERS,
    'content-type': 'text/plain; charset=utf-8',
    'content-length': Buffer.byteLength(message),
    'cache-control': 'no-store',
    ...headers,
  });
  res.end(req.method === 'HEAD' ? undefined : message);
}

async function serveFile(root, req, res, pathname) {
  const candidate = resolveStaticPath(root, pathname);
  if (!candidate) return plain(req, res, 404, 'Not found');
  let file;
  let info;
  try {
    file = await realpath(candidate);
    if (!file.startsWith(root + sep)) return plain(req, res, 404, 'Not found');
    info = await stat(file);
  } catch {
    return plain(req, res, 404, 'Not found');
  }
  if (!info.isFile()) return plain(req, res, 404, 'Not found');
  const etag = `W/"${info.size.toString(16)}-${Math.trunc(info.mtimeMs).toString(16)}"`;
  const headers = { ...SECURITY_HEADERS, etag, 'cache-control': 'no-cache' };
  if (req.headers['if-none-match'] === etag) {
    res.writeHead(304, headers);
    res.end();
    return undefined;
  }
  res.writeHead(200, {
    ...headers,
    'content-type': MIME[extname(file).toLowerCase()] ?? 'application/octet-stream',
    'content-length': info.size,
  });
  if (req.method === 'HEAD') {
    res.end();
    return undefined;
  }
  try {
    await pipeline(createReadStream(file), res);
  } catch (error) {
    if (error.code !== 'ERR_STREAM_PREMATURE_CLOSE') console.error('[static]', error);
    res.destroy();
  }
  return undefined;
}

export async function createAppServer({
  root = resolve(dirname(fileURLToPath(import.meta.url)), '../dist'),
  handleMetar = defaultHandleMetar,
} = {}) {
  const realRoot = await realpath(root);
  return createServer((req, res) => {
    let pathname;
    try {
      pathname = new URL(req.url ?? '/', 'http://localhost').pathname;
    } catch {
      plain(req, res, 400, 'Bad request');
      return;
    }
    if (pathname === '/api/metar') {
      void handleMetar(req, res);
      return;
    }
    if (req.method !== 'GET' && req.method !== 'HEAD') {
      plain(req, res, 405, 'Method not allowed', { allow: 'GET, HEAD' });
      return;
    }
    serveFile(realRoot, req, res, pathname).catch((error) => {
      console.error('[static]', error);
      if (res.headersSent) res.destroy();
      else plain(req, res, 500, 'Server error');
    });
  });
}

const entry = process.argv[1] ? pathToFileURL(resolve(process.argv[1])).href : '';
if (import.meta.url === entry) {
  const port = Number(process.env.PORT ?? 8080);
  const host = process.env.HOST ?? '127.0.0.1';
  const server = await createAppServer();
  server.listen(port, host, () => console.log(`VectorFS listening on http://${host}:${port}`));
  for (const signal of ['SIGINT', 'SIGTERM']) {
    process.once(signal, () => {
      server.close(() => process.exit(0));
      server.closeAllConnections();
    });
  }
}
