import { spawn } from 'node:child_process';

const children = [];

function start(label, script) {
  // Build the full command string and keep shell: true (required to run
  // npm.cmd on Windows). Passing the whole string with no separate args
  // avoids the DEP0190 deprecation warning. `script` is always an internal,
  // fixed value, so there is no injection risk.
  const child = spawn(`npm run ${script}`, {
    stdio: 'inherit',
    shell: true,
  });
  children.push(child);
  child.on('exit', (code) => {
    if (code !== 0) console.error(`[dev] ${label} exited with code ${code}`);
  });
  return child;
}

// Documentation watcher starts automatically during development.
start('docs:watch', 'docs:watch');

// Tauri dev starts here too. It will report an error until the Rust/Vite
// scaffold exists, but the docs watcher keeps running independently.
start('tauri dev', 'tauri dev');

function shutdown() {
  for (const child of children) child.kill();
  process.exit(0);
}

process.on('SIGINT', shutdown);
process.on('SIGTERM', shutdown);
