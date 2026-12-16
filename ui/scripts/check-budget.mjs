// Bundle budget (architecture §5): < 510 KB gzip of JS + CSS + HTML, fonts excluded.
// Raised from 500 KB for the F16 periods and year-end screen and the cash and bank tile (slice 17);
// see docs/02-architecture/architecture.md §5 for the reasoning.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, extname } from 'node:path';
import { gzipSync } from 'node:zlib';
import { fileURLToPath } from 'node:url';

const BUDGET = 510 * 1024;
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
  console.error(`Bundle budget exceeded in ${outDir}: ${kb} KB gzip > 510 KB`);
  process.exit(1);
}
console.log(`Bundle budget OK (${outDir}): ${kb} KB gzip (limit 510 KB, fonts excluded)`);
