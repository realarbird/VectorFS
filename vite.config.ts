import { cp, stat } from 'node:fs/promises';
import { createReadStream } from 'node:fs';
import { extname, join, normalize, resolve } from 'node:path';
import { defineConfig, type Plugin } from 'vite';
import { handleMetar } from './server/metar.mjs';

const CESIUM_SOURCE = resolve('node_modules/cesium/Build/Cesium');
const CESIUM_DIRS = ['Workers', 'ThirdParty', 'Assets', 'Widgets'] as const;
const CESIUM_BASE = 'cesium';

const MIME: Record<string, string> = {
  '.js': 'text/javascript',
  '.wasm': 'application/wasm',
  '.json': 'application/json',
  '.css': 'text/css',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.xml': 'application/xml',
};

/** Serves Cesium's runtime assets in dev and copies them into the build output. */
function cesiumAssets(): Plugin {
  let outDir = 'dist';
  return {
    name: 'vectorfs:cesium-assets',
    configResolved(config) {
      outDir = config.build.outDir;
    },
    configureServer(server) {
      server.middlewares.use('/api/metar', (req, res) => {
        void handleMetar(req, res);
      });
      server.middlewares.use(`/${CESIUM_BASE}`, (req, res, next) => {
        let path: string;
        try {
          path = normalize(decodeURIComponent((req.url ?? '/').split('?')[0] ?? '/'));
        } catch {
          next();
          return;
        }
        if (!CESIUM_DIRS.some((dir) => path.startsWith('/' + dir + '/'))) {
          next();
          return;
        }
        const file = join(CESIUM_SOURCE, path);
        if (!file.startsWith(CESIUM_SOURCE)) {
          next();
          return;
        }
        stat(file).then(
          (info) => {
            if (!info.isFile()) {
              next();
              return;
            }
            res.setHeader('Content-Type', MIME[extname(file)] ?? 'application/octet-stream');
            createReadStream(file).pipe(res);
          },
          () => next(),
        );
      });
    },
    async closeBundle() {
      await Promise.all(
        CESIUM_DIRS.map((dir) =>
          cp(join(CESIUM_SOURCE, dir), join(outDir, CESIUM_BASE, dir), { recursive: true }),
        ),
      );
    },
  };
}

export default defineConfig({
  base: './',
  define: { CESIUM_BASE_URL: JSON.stringify(`./${CESIUM_BASE}`) },
  plugins: [cesiumAssets()],
  worker: { format: 'es' },
  build: {
    target: 'es2023',
    chunkSizeWarningLimit: 6000,
    sourcemap: true,
  },
  server: {
    port: 5173,
    watch: {
      ignored: ['**/src-tauri/**', '**/android/**', '**/.cache/**', '**/artifacts/**'],
    },
  },
});
