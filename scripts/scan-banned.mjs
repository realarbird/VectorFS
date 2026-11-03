// Fails the build if src/ contains placeholders, emojis, or colours banned by the design rules.
import { readdir, readFile } from 'node:fs/promises';
import { extname, join } from 'node:path';

const ROOT = 'src';
const EXTENSIONS = new Set(['.ts', '.tsx', '.css', '.html', '.glsl']);

const RULES = [
  { name: 'placeholder marker', pattern: /\b(TODO|FIXME|HACK|XXX|STUB)\b/ },
  {
    name: 'stub wording',
    pattern: /\b(not implemented|placeholder telemetry|mock(ed)? data|simplified stub)\b/i,
  },
  { name: 'emoji', pattern: /[\u{1F000}-\u{1FAFF}\u{2600}-\u{27BF}]|\u{FE0F}/u },
  {
    name: 'purple, magenta or neon cyan',
    pattern: /#(a855f7|8b5cf6|7c3aed|d946ef|ec4899|ff00ff|00ffff|22d3ee)\b/i,
  },
  { name: 'glow or glass effect', pattern: /\bbackdrop-filter\b|\bbox-shadow:\s*0 0\b/ },
  { name: 'gradient on a UI surface', pattern: /\b(linear|radial|conic)-gradient\(/ },
];

async function* walk(dir) {
  for (const entry of await readdir(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) yield* walk(path);
    else if (EXTENSIONS.has(extname(entry.name))) yield path;
  }
}

const failures = [];
for await (const path of walk(ROOT)) {
  const lines = (await readFile(path, 'utf8')).split('\n');
  lines.forEach((line, index) => {
    for (const rule of RULES) {
      if (rule.pattern.test(line)) failures.push(`${path}:${index + 1} ${rule.name}: ${line.trim()}`);
    }
  });
}

if (failures.length > 0) {
  console.error(failures.join('\n'));
  console.error(`\n${failures.length} banned pattern(s) found.`);
  process.exit(1);
}
console.log('Banned-pattern scan passed.');
