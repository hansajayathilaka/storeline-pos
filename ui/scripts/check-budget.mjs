// Bundle budget (architecture §5): < 600 KB gzip of JS + CSS + HTML, fonts excluded.
// Raised from 575 KB (owner decision) for the F03 Makes, Categories and Vehicles screens and the item attribute
// work: the build went from 569.6 KB to 578.9 KB with the screens (about 9 KB gz).
// Raised from 570 KB for the F01 first-run Owner set-up (the set-up form, recovery code panel, strings and bridge
// mapping took the build from 566.4 KB to 569.6 KB, about 3.2 KB gz; a fresh install cannot sign in without it).
// Raised from 510 KB in the F10/F12 notes slice: the notes, write-off and card screens took the
// build from 510 KB to about 514 KB; the budget counts every chunk, so splitting does not help.
// Raised from 500 KB for the F16 periods and year-end screen and the cash and bank tile (slice 17);
// raised from 520 KB for the F14 template editor, decode dialog and label sources (about 7 KB gzip);
// raised from 524 KB for the F19 document template editor, print log and PDF preview (about 2 KB gzip);
// raised from 536 KB for the F16 manual vouchers and journal, the F17 tax screens and their strings (about 24 KB gzip).
// See docs/02-architecture/architecture.md §5 for the reasoning.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, extname } from 'node:path';
import { gzipSync } from 'node:zlib';
import { fileURLToPath } from 'node:url';

const BUDGET_KB = 600;
const BUDGET = BUDGET_KB * 1024;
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
const withSdk = [];
for (const f of walk(root)) {
  if (!['.js', '.css', '.html'].includes(extname(f))) continue;
  const content = readFileSync(f);
  total += gzipSync(content).length;
  // Only the prototype's comment store uses the Firebase SDK; a shipped app sends with plain fetch.
  if (content.includes('firebaseapp.com')) withSdk.push(f);
}
if (withSdk.length > 0) {
  console.error(`The prototype comment store is in the build (${withSdk.join(', ')})`);
  process.exit(1);
}
const kb = (total / 1024).toFixed(1);
if (total > BUDGET) {
  console.error(`Bundle budget exceeded in ${outDir}: ${kb} KB gzip > ${BUDGET_KB} KB`);
  process.exit(1);
}
console.log(`Bundle budget OK (${outDir}): ${kb} KB gzip (limit ${BUDGET_KB} KB, fonts excluded)`);
