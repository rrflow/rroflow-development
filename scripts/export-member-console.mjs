// console/src is authored. Rust embeds only these generated, self-contained assets.

import assert from 'node:assert/strict';
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';

const root = new URL('../', import.meta.url),
  out = new URL('crates/rroflow-ingest/src/member-console/', root);
const manifest = JSON.parse(
  readFileSync(new URL('console/dist/.vite/manifest.json', root), 'utf8'),
);
const entry = manifest['index.html'];
assert.equal(entry.file, 'app.js');
assert.deepEqual(entry.css, ['index.css']);
// Screens loaded on demand, such as instance settings. The server embeds each one by name.
const chunks = (entry.dynamicImports ?? []).map((src) => manifest[src].file).sort();
const files = ['index.html', 'app.js', 'index.css', ...chunks];
assert.deepEqual(
  readdirSync(new URL('console/dist/', root))
    .filter((x) => x !== '.vite')
    .sort(),
  files.toSorted(),
);
const served = readFileSync(new URL('crates/rroflow-ingest/src/member_console.rs', root), 'utf8');
for (const chunk of chunks)
  assert.ok(
    served.includes(`include_str!("member-console/${chunk}")`),
    `member_console.rs must embed ${chunk} in CHUNKS`,
  );
// The first page load is app.js, index.css and index.html; a lazy screen has its own budget.
const budget = { 'app.js': 90000, 'index.css': 10000, 'index.html': 2048 };
if (!process.argv.includes('--check')) mkdirSync(out, { recursive: true });
for (const file of files) {
  const bytes = readFileSync(new URL(`console/dist/${file}`, root));
  assert.ok(gzipSync(bytes).length < (budget[file] ?? 20000), `${file} exceeds its loading budget`);
  const destination = new URL(file, out);
  if (process.argv.includes('--check'))
    assert.deepEqual(bytes, readFileSync(destination), `Stale ${file}; run console npm run export`);
  else writeFileSync(destination, bytes);
}
assert.deepEqual(readdirSync(out).sort(), files.toSorted(), 'orphaned embedded member assets');
console.log('Member console embedded assets are current.');
