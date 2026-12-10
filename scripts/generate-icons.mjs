#!/usr/bin/env node
// Regenerate Tauri app icons from `assets/brand/framefolk-logo.png`.
//
// This script is kept as a thin convenience wrapper; it delegates to the
// Tauri CLI icon generator (`tauri icon`), which is already a dependency.
// `npm run icons:generate` runs `tauri icon assets/brand/framefolk-logo.png`.
import { spawnSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '..');
const SOURCE = 'assets/brand/framefolk-logo.png';

const result = spawnSync('npx', ['tauri', 'icon', SOURCE], {
  cwd: ROOT,
  stdio: 'inherit',
  shell: process.platform === 'win32',
});

if (result.error) {
  console.error(result.error.message);
  process.exit(1);
}
process.exit(result.status ?? 1);
