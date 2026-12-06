import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptDir = dirname(fileURLToPath(import.meta.url));
const coreI18nDir = resolve(scriptDir, '../../../../crates/kitx9-sweep-core/i18n');
const outDir = resolve(scriptDir, '../src/i18n/shared');

const LANGUAGES = ['en', 'vi'];
const REQUIRED_SECTIONS = ['risk', 'category', 'plan_status', 'run_status'];

function unescapeTomlString(raw) {
  let out = '';
  for (let i = 0; i < raw.length; i += 1) {
    const ch = raw[i];
    if (ch !== '\\') {
      out += ch;
      continue;
    }
    i += 1;
    const esc = raw[i];
    if (esc === '"' || esc === '\\') {
      out += esc;
    } else if (esc === 'n') {
      out += '\n';
    } else if (esc === 't') {
      out += '\t';
    } else if (esc === 'r') {
      out += '\r';
    } else {
      throw new Error(`Unsupported TOML escape sequence: \\${esc ?? ''}`);
    }
  }
  return out;
}

function parseTomlSections(content, wantedSections, filePath) {
  const result = {};
  let current = null;

  const lines = content.split(/\r?\n/);
  for (let idx = 0; idx < lines.length; idx += 1) {
    const line = lines[idx].trim();
    if (!line || line.startsWith('#')) {
      continue;
    }

    const sectionMatch = line.match(/^\[([^\]]+)\]\s*(?:#.*)?$/);
    if (sectionMatch) {
      const name = sectionMatch[1].trim();
      current = wantedSections.includes(name) ? name : null;
      if (current && !(current in result)) {
        result[current] = {};
      }
      continue;
    }

    if (!current) {
      continue;
    }

    const kvMatch = line.match(/^([A-Za-z0-9_-]+)\s*=\s*"((?:[^"\\]|\\.)*)"\s*(?:#.*)?$/);
    if (!kvMatch) {
      throw new Error(`Could not parse line ${idx + 1} in ${filePath}: ${line}`);
    }
    result[current][kvMatch[1]] = unescapeTomlString(kvMatch[2]);
  }

  for (const section of wantedSections) {
    if (!result[section] || Object.keys(result[section]).length === 0) {
      throw new Error(`Missing or empty [${section}] section in ${filePath}`);
    }
  }
  return result;
}

function buildSharedCatalog(sections) {
  return {
    risk: sections.risk,
    category: sections.category,
    plan: {
      status: sections.plan_status,
    },
    runs: {
      status: sections.run_status,
    },
  };
}

async function main() {
  const checkOnly = process.argv.includes('--check');
  let drifted = false;

  await mkdir(outDir, { recursive: true });

  for (const lang of LANGUAGES) {
    const srcPath = resolve(coreI18nDir, `${lang}.toml`);
    const outPath = resolve(outDir, `${lang}.json`);

    const rawToml = await readFile(srcPath, 'utf8');
    const sections = parseTomlSections(rawToml, REQUIRED_SECTIONS, srcPath);
    const catalog = buildSharedCatalog(sections);
    const formatted = `${JSON.stringify(catalog, null, 2)}\n`;

    if (checkOnly) {
      let existing = null;
      try {
        existing = await readFile(outPath, 'utf8');
      } catch {
        existing = null;
      }
      if (existing !== formatted) {
        console.error(`Out of date: ${outPath}`);
        drifted = true;
      }
    } else {
      await writeFile(outPath, formatted, 'utf8');
      console.log(`Wrote ${outPath} from ${srcPath}.`);
    }
  }

  if (checkOnly) {
    if (drifted) {
      console.error('Run `pnpm --dir apps/desktop/ui gen:i18n` to regenerate shared desktop catalogs.');
      process.exit(1);
    }
    console.log('Shared desktop i18n catalogs are up to date.');
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
