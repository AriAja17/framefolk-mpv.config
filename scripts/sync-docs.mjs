import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath, pathToFileURL } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '..');
const CANONICAL = path.join(ROOT, 'docs', 'canonical');
const GENERATED = path.join(ROOT, 'docs', 'generated');
const AUTO = '<!-- AUTO-GENERATED from docs/canonical/. Do not edit manually. -->';

function read(rel) {
  const p = path.join(ROOT, rel);
  return fs.existsSync(p) ? fs.readFileSync(p, 'utf8') : '';
}

function writeGenerated(rel, body) {
  const wantsHeader = !/\.json$/i.test(rel);
  // The public README must not reference internal canonical paths, so it
  // gets a shorter header than the internal generated documents.
  const header = rel === 'README.md' ? '<!-- AUTO-GENERATED. Do not edit manually. -->' : AUTO;
  const full = !wantsHeader ? body : (body.startsWith('<!--') ? body : `${header}\n${body}`);
  const p = path.join(ROOT, rel);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  if (fs.existsSync(p) && fs.readFileSync(p, 'utf8') === full) return false;
  fs.writeFileSync(p, full, 'utf8');
  return true;
}

function hash(text) {
  return crypto.createHash('sha256').update(text).digest('hex');
}

function scalars(md) {
  const out = {};
  for (const line of md.split(/\r?\n/)) {
    const m = line.match(/^-\s+([^:]+):\s*(.*)$/);
    if (m) out[m[1].trim()] = m[2].trim();
  }
  return out;
}

function section(md, title) {
  const lines = md.split(/\r?\n/);
  const start = lines.findIndex((l) => l.trim() === `## ${title}`);
  if (start < 0) return '';
  const out = [];
  for (let i = start + 1; i < lines.length; i++) {
    if (/^##\s/.test(lines[i])) break;
    out.push(lines[i]);
  }
  return out.join('\n').trim();
}

function firstHeading(md, fallback) {
  const m = md.match(/^#\s+(.+)$/m);
  return m ? m[1].trim() : fallback;
}

function escapeCell(v) {
  return String(v ?? '').replace(/\|/g, '\\|').replace(/\n/g, ' ').trim();
}

function parseLocalization(md) {
  const out = { id: {}, en: {} };
  for (const line of md.split(/\r?\n/)) {
    if (!line.trim().startsWith('|')) continue;
    const cells = line.split('|').map((c) => c.trim()).filter((c, i, arr) => !(i === 0 && c === '') && !(i === arr.length - 1 && c === ''));
    if (cells.length < 3) continue;
    const [key, id, en] = cells;
    if (!key || key === 'key' || /^-+$/.test(key)) continue;
    out.id[key] = id;
    out.en[key] = en;
  }
  return out;
}

function generateReadme(brand, product) {
  const developer = brand['Maker/developer'] || 'AriLabs';
  const repoUrl = brand['Repository URL'] || 'https://github.com/AriAja17/framefolk-mpv.config';
  return [
    `# ${brand.Name || 'Framefolk'}`,
    '',
    `> ${brand.Tagline || ''}`,
    '',
    brand.Description || '',
    '',
    `Developed by ${developer}.`,
    '',
    '## What it does',
    '',
    section(product, 'Summary') || 'A friendly setup companion for mpv.',
    '',
    '## Problem',
    '',
    section(product, 'Problem'),
    '',
    '## Features',
    '',
    section(product, 'Features') || section(product, 'Scope'),
    '',
    '## Safety guarantees',
    '',
    section(product, 'Safety guarantees'),
    '',
    '## Install (Windows x64)',
    '',
    section(product, 'Install'),
    '',
    '## Build from source',
    '',
    section(product, 'Build from source'),
    '',
    '## Project layout',
    '',
    section(product, 'Project layout'),
    '',
    '## Contributing',
    '',
    section(product, 'Contributing'),
    '',
    '## Non-goals',
    '',
    section(product, 'Non-goals'),
    '',
    '---',
    '',
    `Built by ${developer}. [Framefolk on GitHub](${repoUrl}).`,
    '',
  ].join('\n');
}

function generateChangelog(decisions) {
  const lines = decisions.split(/\r?\n/);
  const rows = [];
  let current = null;
  for (const line of lines) {
    if (/^###\s+ADR-/.test(line)) {
      current = { title: line.replace(/^###\s+/, '').trim(), date: '', status: '' };
      rows.push(current);
    } else if (current && /^-\s+Date:\s*/.test(line)) {
      current.date = line.replace(/^-\s+Date:\s*/, '').trim();
    } else if (current && /^-\s+Status:\s*/.test(line)) {
      current.status = line.replace(/^-\s+Status:\s*/, '').trim();
    }
  }
  const table = rows.length
    ? ['| ADR | Date | Status |', '|---|---|---|', ...rows.map((r) => `| ${escapeCell(r.title)} | ${escapeCell(r.date)} | ${escapeCell(r.status)} |`)].join('\n')
    : 'No decisions recorded yet.';
  return ['# Changelog', '', '## Unreleased', '', '- Initial documentation scaffold and locked decisions.', '', '## Decisions', '', table].join('\n');
}

function generateRulesDoc(rules) {
  const list = Array.isArray(rules?.rules) ? rules.rules : [];
  const rows = list.map((r) => {
    const when = Object.entries(r.when || {}).map(([k, v]) => `${k}=${v}`).join(', ');
    const options = Object.keys(r.options || {}).length;
    return `| ${escapeCell(r.id)} | ${escapeCell(r.description)} | ${escapeCell(when)} | ${options} |`;
  });
  return [
    '# Generated rules',
    '',
    'Source: [rules.yaml](../canonical/rules.yaml). Edit the source, then run `npm run docs:sync`.',
    '',
    '| ID | Description | When | Options |',
    '|---|---|---|---|',
    ...rows,
  ].join('\n');
}

function generateIndex(canonicalFiles) {
  const canonical = canonicalFiles.map((f) => {
    const body = read(`docs/canonical/${f}`);
    return `- [${f}](../canonical/${f}) — ${firstHeading(body, f)}`;
  });
  return [
    '# Documentation index',
    '',
    '## Canonical sources — edit these',
    '',
    ...canonical,
    '',
    '## Generated outputs — do not edit',
    '',
    '- [README.md](../../README.md)',
    '- [CHANGELOG.md](../../CHANGELOG.md)',
    '- [GENERATED_RULES.md](GENERATED_RULES.md)',
    '- [INDEX.md](INDEX.md)',
    '- [locales/id.json](../../locales/id.json)',
    '- [locales/en.json](../../locales/en.json)',
  ].join('\n');
}

function loadPreviousManifest() {
  const p = path.join(GENERATED, '.manifest.json');
  if (!fs.existsSync(p)) return null;
  try { return JSON.parse(fs.readFileSync(p, 'utf8')); } catch { return null; }
}

export function syncDocs() {
  if (!fs.existsSync(CANONICAL)) {
    throw new Error(`Canonical directory missing: ${CANONICAL}`);
  }
  fs.mkdirSync(GENERATED, { recursive: true });

  const canonicalFiles = fs.readdirSync(CANONICAL).filter((f) => fs.statSync(path.join(CANONICAL, f)).isFile()).sort();
  const brand = scalars(read('docs/canonical/BRAND.md'));
  const product = read('docs/canonical/PRODUCT.md');
  const decisions = read('docs/canonical/DECISIONS.md');
  const localization = parseLocalization(read('docs/canonical/LOCALIZATION.md'));

  let rules = {};
  try { rules = JSON.parse(read('docs/canonical/rules.yaml')); } catch (err) {
    throw new Error(`Cannot parse docs/canonical/rules.yaml: ${err.message}`);
  }

  const outputs = {
    'README.md': ['docs/canonical/BRAND.md', 'docs/canonical/PRODUCT.md'],
    'CHANGELOG.md': ['docs/canonical/DECISIONS.md'],
    'docs/generated/INDEX.md': canonicalFiles.map((f) => `docs/canonical/${f}`),
    'docs/generated/GENERATED_RULES.md': ['docs/canonical/rules.yaml'],
    'locales/id.json': ['docs/canonical/LOCALIZATION.md'],
    'locales/en.json': ['docs/canonical/LOCALIZATION.md'],
  };

  const previous = loadPreviousManifest();
  if (previous?.outputs) {
    for (const [output, sources] of Object.entries(previous.outputs)) {
      const stillHasSource = sources.some((s) => fs.existsSync(path.join(ROOT, s)));
      if (!stillHasSource) {
        const p = path.join(ROOT, output);
        if (fs.existsSync(p)) fs.unlinkSync(p);
      }
    }
  }

  const changed = [];

  // Keep the committed embedded copy in sync with the canonical rules.
  // src-tauri/rules.yaml is include_str!()-ed into the binary, so a stale copy
  // would make packaged builds silently use old rules.
  const rulesCanonical = read('docs/canonical/rules.yaml');
  const rulesVendored = path.join(ROOT, 'src-tauri', 'rules.yaml');
  if (rulesCanonical && fs.existsSync(path.dirname(rulesVendored))) {
    const previousRules = fs.existsSync(rulesVendored) ? fs.readFileSync(rulesVendored, 'utf8') : null;
    if (previousRules !== rulesCanonical) {
      fs.writeFileSync(rulesVendored, rulesCanonical, 'utf8');
      changed.push('src-tauri/rules.yaml');
    }
  }

  if (writeGenerated('README.md', generateReadme(brand, product))) changed.push('README.md');
  if (writeGenerated('CHANGELOG.md', generateChangelog(decisions))) changed.push('CHANGELOG.md');
  if (writeGenerated('docs/generated/INDEX.md', generateIndex(canonicalFiles))) changed.push('docs/generated/INDEX.md');
  if (writeGenerated('docs/generated/GENERATED_RULES.md', generateRulesDoc(rules))) changed.push('docs/generated/GENERATED_RULES.md');
  if (writeGenerated('locales/id.json', `${JSON.stringify(localization.id, null, 2)}\n`)) changed.push('locales/id.json');
  if (writeGenerated('locales/en.json', `${JSON.stringify(localization.en, null, 2)}\n`)) changed.push('locales/en.json');

  const sources = {};
  for (const f of canonicalFiles) sources[`docs/canonical/${f}`] = hash(read(`docs/canonical/${f}`));
  const hashes = {};
  for (const output of Object.keys(outputs)) {
    const p = path.join(ROOT, output);
    if (fs.existsSync(p)) hashes[output] = hash(fs.readFileSync(p, 'utf8'));
  }
  const manifest = JSON.stringify({ version: 1, sources, outputs, hashes }, null, 2) + '\n';
  const manifestPath = path.join(GENERATED, '.manifest.json');
  if (!fs.existsSync(manifestPath) || fs.readFileSync(manifestPath, 'utf8') !== manifest) {
    fs.writeFileSync(manifestPath, manifest, 'utf8');
    if (!changed.includes('docs/generated/.manifest.json')) changed.push('docs/generated/.manifest.json');
  }

  return changed;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const changed = syncDocs();
    console.log(changed.length ? `docs:sync — updated ${changed.length} file(s):` : 'docs:sync — already up to date.');
    for (const f of changed) console.log(`  - ${f}`);
  } catch (err) {
    console.error(`docs:sync failed: ${err.message}`);
    process.exit(1);
  }
}
