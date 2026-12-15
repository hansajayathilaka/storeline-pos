// Bundle budget (architecture §5): < 500 KB gzip of JS + CSS, fonts excluded.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, extname } from 'node:path';
import { gzipSync } from 'node:zlib';
import { fileURLToPath } from 'node:url';

const BUDGET = 500 * 1024;
// `node scripts/check-budget.mjs dist-tauri` checks the desktop build; default is `dist`.
const outDir = process.argv[2] ?? 'dist';
const root = fileURLToPath(new URL(`../${outDir}`, import.meta.url));

function walk(dir) {
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    return statSync(p).isDirectory() ? walk(p) : [p];
  });
}

let total = 0;
for (const f of walk(root)) {
  if (!['.js', '.css', '.html'].includes(extname(f))) continue;
  total += gzipSync(readFileSync(f)).length;
}
const kb = (total / 1024).toFixed(1);
if (total > BUDGET) {
  console.error(`Bundle budget exceeded in ${outDir}: ${kb} KB gzip > 500 KB`);
  process.exit(1);
}
console.log(`Bundle budget OK (${outDir}): ${kb} KB gzip (limit 500 KB, fonts excluded)`);
