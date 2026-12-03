import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { syncDocs } from './sync-docs.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '..');
const CANONICAL = path.join(ROOT, 'docs', 'canonical');

let timer = null;
function schedule() {
  if (timer) clearTimeout(timer);
  timer = setTimeout(() => {
    timer = null;
    try {
      const changed = syncDocs();
      console.log(changed.length ? `[docs:watch] updated ${changed.length} file(s)` : '[docs:watch] no changes');
    } catch (err) {
      console.error(`[docs:watch] ${err.message}`);
    }
  }, 200);
}

if (!fs.existsSync(CANONICAL)) {
  console.error(`[docs:watch] missing ${CANONICAL}`);
  process.exit(1);
}

console.log(`[docs:watch] watching ${CANONICAL}`);
fs.watch(CANONICAL, { persistent: true }, schedule);
