// Render the README desktop screenshots: the real UI in headless Chromium with
// the Tauri IPC replaced by recorded engine output.
// Usage: node scripts/desktop-shots.mjs --dist <dir> --data <dir> --out <dir>
// <data> holds the JSON the CLI printed (see scripts/screenshots-desktop.sh).
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { extname, join, normalize } from 'node:path';
import { chromium } from 'playwright';

const args = Object.fromEntries(
  process.argv.slice(2).reduce((acc, a, i, all) => {
    if (a.startsWith('--')) acc.push([a.slice(2), all[i + 1]]);
    return acc;
  }, []),
);
const { dist, data: dataDir, out } = args;
if (!dist || !dataDir || !out) {
  console.error('usage: desktop-shots.mjs --dist <dir> --data <dir> --out <dir>');
  process.exit(2);
}

const read = (name) => JSON.parse(readFileSync(join(dataDir, `${name}.json`), 'utf8'));
const data = {
  scan: read('scan'),
  plan: read('plan'),
  pending: read('pending'),
  runs: read('runs'),
  run: read('run'),
  undo: read('undo'),
  doctor: read('doctor'),
};

const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml' };
const server = createServer((req, res) => {
  const rel = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname)).replace(/^(\.\.[/\\])+/, '');
  try {
    const file = join(dist, rel === '/' ? 'index.html' : rel);
    res.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream' });
    res.end(readFileSync(file));
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const base = `http://127.0.0.1:${server.address().port}/`;

// Runs in the page before the app starts: the commands the desktop backend
// registers, answered from the recorded output.
function installMock(d) {
  // Only the approve scene starts from an approved plan.
  const state = { approved: location.hash.startsWith('#/approve') };
  const plan = (status) => ({ ...d.plan, status });
  const handlers = {
    get_language: () => 'en',
    get_home_dir: () => null,
    scan: () => d.scan,
    explain: () => Promise.reject({ code: 'not_found', message: 'not recorded' }),
    create_plan: () => d.plan,
    list_plans: () => [plan('pending')],
    get_plan: () => plan(state.approved ? 'approved' : 'pending'),
    approval_status: () => ({ attempts_left: 3, locked: false }),
    approve: () => ({ by: 'gui', at: Date.now() }),
    apply: () => {
      state.approved = false;
      return d.pending;
    },
    runs: () => d.runs,
    doctor: () => d.doctor,
    run_detail: () => d.run,
    undo: () => d.undo,
    purge: () => ({ schema: 'kitx9-sweep/purge@1', purged: [], freed: 0, skipped: [] }),
  };
  let callbacks = 0;
  window.__TAURI_INTERNALS__ = {
    transformCallback: () => ++callbacks,
    unregisterCallback: () => {},
    invoke: async (cmd, a) => {
      if (cmd.startsWith('plugin:')) return callbacks;
      const h = handlers[cmd];
      if (!h) throw new Error(`unmocked command ${cmd}`);
      return h(a);
    },
  };
}

const browser = await chromium.launch();
const planUrl = `${base}#/plan?hash=${data.plan.plan_hash}`;
const approveUrl = `${base}#/approve?hash=${data.plan.plan_hash}`;

const scenes = [
  {
    name: 'scan',
    url: `${base}#/scan`,
    wait: 'section[data-group] li',
  },
  { name: 'plan', url: planUrl, wait: 'text=' + data.plan.confirmation_code },
  {
    name: 'approve',
    url: approveUrl,
    wait: '[data-testid="approved"]',
    act: async (page) => {
      await page.getByRole('button').filter({ hasText: /apply/i }).first().click();
      await page.waitForSelector('[data-testid="waiting"]');
      // One character per box; the page moves focus on by itself.
      for (const [i, ch] of [...data.plan.confirmation_code].entries()) {
        await page.fill(`[data-testid="code-input-${i}"]`, ch);
      }
    },
  },
  {
    name: 'runs',
    url: `${base}#/runs`,
    wait: 'table tbody tr',
    act: async (page) => {
      await page.locator('table tbody tr').first().click();
      await page.waitForSelector('text=' + data.run.id);
      // The runs table must fit its box without scrolling, with the drawer open.
      const clipped = await page.evaluate(() => {
        const box = document.querySelector('table').parentElement;
        return box.scrollWidth - box.clientWidth;
      });
      if (clipped > 0) throw new Error(`the runs table is ${clipped}px wider than its box`);
    },
  },
  { name: 'doctor', url: `${base}#/doctor`, wait: '[data-testid="doctor-check"]' },
];

try {
  for (const scheme of ['light', 'dark']) {
    const context = await browser.newContext({
      viewport: { width: 1600, height: 1000 },
      deviceScaleFactor: 1.125, // 1600 px * 1.125 = 1800 px wide
      colorScheme: scheme,
      locale: 'en-US',
      timezoneId: 'UTC',
    });
    for (const scene of scenes) {
      const page = await context.newPage();
      await page.addInitScript(installMock, data);
      await page.goto(scene.url);
      await page.waitForSelector(scene.wait, { timeout: 15000 });
      if (scene.act) await scene.act(page);
      await page.waitForTimeout(300);
      const file = join(out, `desktop-${scene.name}${scheme === 'dark' ? '-dark' : ''}.png`);
      await page.screenshot({ path: file });
      console.log(`wrote ${file}`);
      await page.close();
    }
    await context.close();
  }
} finally {
  await browser.close();
  server.close();
}
