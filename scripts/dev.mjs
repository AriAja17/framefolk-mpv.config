import { spawn } from 'node:child_process';

const useShell = process.platform === 'win32';
const children = [];

function start(label, script) {
  const child = spawn('npm', ['run', script], {
    stdio: 'inherit',
    shell: useShell,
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
