// Render the README desktop screenshots: the real Vue UI in headless Chromium
// with the Tauri IPC answered from realistic fixed demo data.
// Usage: node scripts/desktop-shots.mjs --dist <dir> --out <dir>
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
const { dist, out } = args;
if (!dist || !out) {
  console.error('usage: desktop-shots.mjs --dist <dir> --out <dir>');
  process.exit(2);
}

const GB = 1_000_000_000;
const MB = 1_000_000;
const NOW = Date.UTC(2026, 11, 8, 12, 0, 0);
const HOUR_MS = 3_600_000;
const DAY_MS = 86_400_000;
const HOME = '/Users/me';

function makeItem({
  id,
  rule,
  category,
  risk,
  path,
  bytes,
  title,
  consequence,
  reason,
  cost,
  needsTerminal = false,
  plannable = true,
  selected = true,
  lastUsedDays,
  exclusion,
}) {
  return {
    schema: 'kitx9-sweep/item@5',
    id,
    rule,
    category,
    risk,
    path,
    bytes_logical: bytes,
    bytes_reclaimable: bytes,
    estimate: true,
    plannable,
    selected,
    held_by: [],
    contains_protected: false,
    needs_terminal: needsTerminal,
    title,
    consequence,
    reason,
    cost,
    ...(lastUsedDays === undefined ? {} : { last_used_ms: NOW - lastUsedDays * DAY_MS }),
    ...(exclusion ? { exclusion } : {}),
  };
}

// A build folder inside a project. Rows are named by the project folder, so the
// paths are absolute: the Projects caption counts the project folders they are in.
function makeProjectItem({ id, rule, risk, folder, bytes, lastUsedDays, title, consequence, reason, cost }) {
  const recent = lastUsedDays < 14;
  return makeItem({
    id,
    rule,
    category: 'project_build',
    risk,
    path: `${HOME}/${folder}`,
    bytes,
    title,
    consequence,
    reason,
    cost,
    lastUsedDays,
    plannable: !recent,
    selected: !recent,
    exclusion: recent ? { code: 'min_age', message: 'Used in the last 14 days.' } : undefined,
  });
}

const projectItems = [
  makeProjectItem({
    id: 'project-ray-tracer-target',
    rule: 'projects.rust-target',
    risk: 'regenerable',
    folder: 'Developer/ray-tracer/target',
    bytes: 3.18 * GB,
    lastUsedDays: 41,
    title: 'Rust project build files',
    consequence: 'Rebuilds automatically the next time you build.',
    reason: 'Cargo target folders of Rust projects you have not touched for two weeks or more.',
    cost: 'The next cargo build compiles the whole project again, which can take a while.',
  }),
  makeProjectItem({
    id: 'project-storefront-node-modules',
    rule: 'projects.node-modules',
    risk: 'redownload',
    folder: 'Developer/storefront-web/node_modules',
    bytes: 1.46 * GB,
    lastUsedDays: 63,
    title: 'Project dependencies (Node.js)',
    consequence: 'Downloads again the next time you install packages.',
    reason: 'node_modules folders of Node.js projects you have not touched for two weeks or more.',
    cost: 'Each project needs an install before you can run or build it again.',
  }),
  makeProjectItem({
    id: 'project-weather-model-venv',
    rule: 'projects.python-venv',
    risk: 'redownload',
    folder: 'Work/weather-model/.venv',
    bytes: 870 * MB,
    lastUsedDays: 96,
    title: 'Python project environments',
    consequence: 'Needs to be created and installed again before you run the project.',
    reason: 'Virtual environment folders of Python projects you have not touched for two weeks or more.',
    cost: 'Recreate the environment and reinstall the packages.',
  }),
  makeProjectItem({
    id: 'project-recipe-app-node-modules',
    rule: 'projects.node-modules',
    risk: 'redownload',
    folder: 'Developer/recipe-app/node_modules',
    bytes: 620 * MB,
    lastUsedDays: 3,
    title: 'Project dependencies (Node.js)',
    consequence: 'Downloads again the next time you install packages.',
    reason: 'node_modules folders of Node.js projects you have not touched for two weeks or more.',
    cost: 'Each project needs an install before you can run or build it again.',
  }),
];

const scanItems = [
  ...projectItems,
  makeItem({
    id: 'xcode-derived-data',
    rule: 'xcode.derived_data',
    category: 'xcode',
    risk: 'regenerable',
    path: '~/Library/Developer/Xcode/DerivedData',
    bytes: 4.62 * GB,
    title: 'Xcode build files',
    consequence: 'Rebuilds automatically the next time you build.',
    reason: 'Temporary compiler output and indexes created by Xcode.',
    cost: 'The next Xcode build takes longer while indexes rebuild.',
  }),
  makeItem({
    id: 'xcode-archives',
    rule: 'xcode.archives',
    category: 'xcode',
    risk: 'user_data',
    path: '~/Library/Developer/Xcode/Archives',
    bytes: 1.85 * GB,
    title: 'Xcode archives',
    consequence: 'Saved app builds for release. Check before removing.',
    reason: 'Archived app bundles and debug symbols from past releases.',
    cost: 'Old release archives and dSYMs are lost if not backed up.',
    selected: false,
  }),
  makeItem({
    id: 'xcode-device-support',
    rule: 'xcode.device_support',
    category: 'xcode',
    risk: 'redownload',
    path: '~/Library/Developer/Xcode/iOS DeviceSupport',
    bytes: 1.14 * GB,
    title: 'Xcode device support',
    consequence: 'Downloaded again when you connect a device.',
    reason: 'Debug symbols copied from iOS devices.',
    cost: 'Xcode copies symbols again when you plug in a device.',
  }),
  makeItem({
    id: 'node-npm-cache',
    rule: 'node.npm_cache',
    category: 'node',
    risk: 'redownload',
    path: '~/.npm/_cacache',
    bytes: 2.38 * GB,
    title: 'npm package cache',
    consequence: 'Packages are fetched again on the next install.',
    reason: 'Downloaded npm tarballs kept for offline reuse.',
    cost: 'Future npm installs download packages from the registry again.',
  }),
  makeItem({
    id: 'node-pnpm-store',
    rule: 'node.pnpm_store',
    category: 'node',
    risk: 'redownload',
    path: '~/Library/pnpm/store',
    bytes: 1.12 * GB,
    title: 'pnpm package store',
    consequence: 'Cleaned by pnpm in Terminal; cannot be undone.',
    reason: 'Content-addressable store managed by pnpm.',
    cost: 'Requires running pnpm store prune in Terminal.',
    needsTerminal: true,
    selected: false,
  }),
  makeItem({
    id: 'rust-cargo-cache',
    rule: 'rust.cargo_registry_cache',
    category: 'rust',
    risk: 'redownload',
    path: '~/.cargo/registry/cache',
    bytes: 1.64 * GB,
    title: 'Cargo crate cache',
    consequence: 'Crates are downloaded again on the next build.',
    reason: 'Compressed crate archives downloaded by Cargo.',
    cost: 'Cargo downloads crates again on the next build.',
  }),
  makeItem({
    id: 'rust-cargo-src',
    rule: 'rust.cargo_registry_src',
    category: 'rust',
    risk: 'regenerable',
    path: '~/.cargo/registry/src',
    bytes: 890 * MB,
    title: 'Cargo extracted sources',
    consequence: 'Unpacked again automatically when Cargo builds.',
    reason: 'Unpacked Rust crate sources.',
    cost: 'Cargo unpacks sources again on the next build.',
  }),
  makeItem({
    id: 'python-pip-cache',
    rule: 'python.pip_cache',
    category: 'python',
    risk: 'redownload',
    path: '~/Library/Caches/pip',
    bytes: 940 * MB,
    title: 'pip download cache',
    consequence: 'Wheels are downloaded again on the next pip install.',
    reason: 'Cached Python wheels and HTTP responses.',
    cost: 'Future pip installs download wheels again.',
  }),
  makeItem({
    id: 'python-uv-cache',
    rule: 'python.uv_cache',
    category: 'python',
    risk: 'redownload',
    path: '~/.cache/uv',
    bytes: 620 * MB,
    title: 'uv package cache',
    consequence: 'Packages are fetched again when needed.',
    reason: 'Cached Python packages and build wheels for uv.',
    cost: 'Future uv installs fetch packages again.',
  }),
  // Demo paths: the assistant's real folder is not named here.
  makeItem({
    id: 'ai-assistant-old-chats',
    rule: 'ai-assistant.sessions-of-deleted-folders',
    category: 'ai_assistant',
    risk: 'user_data',
    path: '~/.assistant/projects/old-prototype',
    bytes: 1.96 * GB,
    title: 'Chats of deleted folders',
    consequence: 'You can no longer resume these old sessions.',
    reason: 'Chat history for folders that no longer exist.',
    cost: 'You lose the ability to resume these old sessions. Notes the assistant saved for the project are kept.',
    selected: false,
  }),
  makeItem({
    id: 'ai-assistant-old-versions',
    rule: 'ai-assistant.old-cli-versions',
    category: 'ai_assistant',
    risk: 'redownload',
    path: '~/.local/share/assistant/versions/1.4.0',
    bytes: 1.18 * GB,
    title: 'Old assistant versions',
    consequence: 'Downloaded again if you switch back to an old version.',
    reason: "Older downloaded versions of the assistant's command-line tool. The version in use and the newest one are kept.",
    cost: 'An old version is downloaded again if you ever need it.',
  }),
  makeItem({
    id: 'logs-crash-reports',
    rule: 'logs.macos_diagnostic_reports',
    category: 'logs',
    risk: 'regenerable',
    path: '~/Library/Logs/DiagnosticReports',
    bytes: 340 * MB,
    title: 'Old crash reports',
    consequence: 'Crash reports older than 14 days.',
    reason: 'Diagnostic logs saved by macOS after app crashes.',
    cost: 'Older crash logs will no longer be available for debugging.',
  }),
];

const sumBytes = (items) => items.reduce((sum, item) => sum + item.bytes_reclaimable, 0);
const totalScanBytes = sumBytes(scanItems);
// What the app ticks by default, so Cleaned and History agree with Results.
const tickedItems = scanItems.filter(
  (item) => item.selected && item.plannable && !item.needs_terminal && item.risk !== 'user_data',
);
const tickedBytes = sumBytes(tickedItems);

// The places the scan checks, in order, with what it found in all places up to
// and including each one.
const scanPlaces = [
  { label: 'npm package cache', category: 'node', found: 2.38 * GB },
  { label: 'Cargo crate cache', category: 'rust', found: 4.02 * GB },
  { label: 'pip download cache', category: 'python', found: 4.96 * GB },
  { label: 'Xcode build files', category: 'xcode', found: 9.58 * GB },
  { label: 'Xcode archives', category: 'xcode', found: 11.43 * GB },
  { label: 'Project builds', category: 'project_build', root: `${HOME}/Developer`, found: 16.69 * GB },
  { label: 'Project builds', category: 'project_build', root: `${HOME}/Work`, found: 17.56 * GB },
  { label: 'Chats of deleted folders', category: 'ai_assistant', found: 20.7 * GB },
  { label: 'Old crash reports', category: 'logs', found: totalScanBytes },
];
// Updates up to the first project folder, which is still being checked.
const scanProgress = scanPlaces.slice(0, 6).map((place, i) => ({
  done: i + 3,
  total: 13,
  current_label: place.label,
  ...(place.root ? { current_root: place.root } : {}),
  found_bytes: place.found,
  ...(i === 0
    ? { places: scanPlaces.map(({ label, category, root }) => ({ label, category, root })) }
    : {}),
}));

const demoData = {
  now: NOW,
  disk: {
    mount: '/',
    total_bytes: 500 * GB,
    free_bytes: 64.2 * GB,
  },
  scan: {
    schema: 'kitx9-sweep/scan@5',
    items: scanItems,
    totals: {
      items: scanItems.length,
      bytes_logical: totalScanBytes,
      bytes_reclaimable: totalScanBytes,
      estimate: true,
    },
    groups: [
      { category: 'project_build', title: 'Project build output', consequence: 'Build output in your projects; rebuilds the next time you build.' },
      { category: 'xcode', title: 'Xcode', consequence: 'Build files and device support rebuild or redownload.' },
      { category: 'node', title: 'Node.js', consequence: 'Package caches redownload on the next install.' },
      { category: 'rust', title: 'Rust', consequence: 'Cargo caches redownload or unpack on the next build.' },
      { category: 'python', title: 'Python', consequence: 'Cached wheels redownload on the next install.' },
      { category: 'ai_assistant', title: 'AI coding assistants', consequence: 'Leftovers of AI coding assistants; check old sessions before cleaning.' },
      { category: 'logs', title: 'Logs', consequence: 'Old diagnostic logs and crash reports.' },
    ],
  },
  scanProgress,
  // What the Details pane lists inside the "Check first" item (Xcode archives).
  largestInside: [
    ['2026-10-12', 640 * MB, true],
    ['2026-08-03', 610 * MB, true],
    ['2026-05-18', 420 * MB, true],
    ['2026-04-02', 180 * MB, true],
  ],
  overview: {
    latest_scan: {
      created_at: NOW - 3 * HOUR_MS,
      totals: { items: scanItems.length, bytes_logical: totalScanBytes, bytes_reclaimable: totalScanBytes, estimate: true },
    },
  },
  cleanResult: {
    run_id: 'run-1796731200000-a1b2',
    moved_bytes: tickedBytes,
    item_count: tickedItems.length,
    skipped: [],
    free_before: 64.2 * GB,
    free_after: 64.2 * GB,
  },
  runs: {
    schema: 'kitx9-sweep/runs@3',
    runs: [
      {
        id: 'run-1796724000000-a1b2',
        plan_hash: '8f3c2a1b4e5d6f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8',
        started_at: NOW - 2 * HOUR_MS,
        finished_at: NOW - 2 * HOUR_MS + 4200,
        status: 'completed',
        items: tickedItems.length,
        pending_trash: tickedBytes,
        freed: 0,
        approved_by: 'gui',
        approval_method: 'gui_confirm',
        undone: false,
      },
      {
        id: 'run-1796637600000-c3d4',
        plan_hash: '4b1e9c2d3a5f60718293a4b5c6d7e8f901a2b3c4d5e6f708192a3b4c5d6e7f80',
        started_at: NOW - 26 * HOUR_MS,
        finished_at: NOW - 26 * HOUR_MS + 1800,
        status: 'completed',
        items: 4,
        pending_trash: 1.84 * GB,
        freed: 0,
        approved_by: 'policy',
        approval_method: null,
        undone: false,
      },
      {
        id: 'run-1796299200000-e5f6',
        plan_hash: '9d4e7f1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6',
        started_at: NOW - 5 * DAY_MS,
        finished_at: NOW - 5 * DAY_MS + 2500,
        status: 'completed',
        items: 6,
        pending_trash: 0,
        freed: 3.42 * GB,
        approved_by: 'tty',
        approval_method: null,
        undone: false,
      },
    ],
  },
  doctor: {
    schema: 'kitx9-sweep/doctor@2',
    schema_version: 2,
    version: JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8')).version,
    os: 'macos',
    lang: 'en',
    lang_source: 'default',
    checks: [
      { code: 'full_disk_access', status: 'ok', message: 'Full Disk Access is granted.' },
      { code: 'local_snapshots', status: 'ok', message: 'No local APFS snapshots present on /.' },
      {
        code: 'state_dir_writable',
        status: 'ok',
        message: 'State directory is writable: ~/Library/Application Support/kitx9-sweep',
      },
      {
        code: 'home_volume_space',
        status: 'ok',
        message: 'Home volume has 64.2 GB free of 500 GB (87% used).',
      },
    ],
    state_dir: '~/Library/Application Support/kitx9-sweep',
    config_dir: '~/Library/Application Support/kitx9-sweep',
  },
};

const types = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.svg': 'image/svg+xml',
};
const server = createServer((req, res) => {
  const path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  // Checked before `normalize`, which turns "/" into a backslash on Windows.
  const rel = path === '/' ? 'index.html' : normalize(path).replace(/^(\.\.[/\\])+/, '');
  try {
    const file = join(dist, rel);
    res.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream' });
    res.end(readFileSync(file));
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const base = `http://127.0.0.1:${server.address().port}/`;

// Runs in the page before the app starts: answers every Tauri command from the
// demo data, and moves Date.now() to the demo day so relative dates in History
// are stable. The clock still runs: Vue ignores a bubbled event whose time
// equals the time its listener was attached, so a frozen one drops key presses.
function installMock({ d, home, holdScan }) {
  const realNow = Date.now;
  const offset = d.now - realNow();
  Date.now = () => realNow() + offset;

  const handlers = {
    get_language: () => 'en',
    get_home_dir: () => home,
    disk_space: () => d.disk,
    overview: () => d.overview,
    full_disk_access: () => 'granted',
    scan: () => d.scan,
    last_scan: () => d.scan,
    scan_stream: (a) => {
      if (holdScan) {
        return new Promise(() => {
          setTimeout(() => {
            for (const update of d.scanProgress) {
              a?.onProgress?.onmessage?.(update);
            }
          }, 20);
        });
      }
      return d.scan;
    },
    clean_selected: () => d.cleanResult,
    path_exists: () => true,
    largest_inside: (a) => ({
      complete: true,
      entries: d.largestInside.map(([name, bytes, isDir]) => ({
        path: `${a.path}/${name}`,
        name,
        bytes,
        is_dir: isDir,
      })),
    }),
    runs: () => d.runs,
    doctor: () => d.doctor,
    approval_status: () => ({ attempts_left: 3, locked: false }),
    get_settings: () => ({
      schema: 'kitx9-sweep/settings@1',
      project_roots: [`${home}/Developer`, `${home}/Work`],
      exclusions: [`${home}/Movies/Video Projects`, `${home}/Documents/Client archive`],
    }),
    detected_project_folders: () => [`${home}/Developer`],
    get_policy: () => ({
      state: 'off',
      message: 'Auto-approve is off: every plan waits for a human to type its code.',
    }),
    propose_policy: (a) => ({
      policy: { ...a.settings, schema: 'kitx9-sweep/policy@1', created_at: d.now, approved_by: 'gui' },
      current: null,
      widens: true,
      code: '7C2F',
    }),
    policy_gaps: () => [],
    undo: () => ({
      schema: 'kitx9-sweep/undo@1',
      run_id: d.cleanResult.run_id,
      restored_count: d.cleanResult.item_count,
      gone_count: 0,
      not_undoable_count: 0,
      skipped_count: 0,
      failed_count: 0,
      entries: [],
    }),
    purge: () => ({
      schema: 'kitx9-sweep/purge@1',
      purged_items: 0,
      freed_bytes: 0,
      skipped_young: 0,
      skipped_identity: 0,
    }),
    // The macOS layout (traffic-light inset, sheets from the toolbar). A
    // headless page cannot show the sidebar material, so the window is
    // reported opaque and the sidebar gets its solid fallback colour.
    window_look: () => ({ os: 'macos', translucent: false }),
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

async function runScanToResults(page) {
  await page.waitForSelector('[data-action="scan"]', { timeout: 15000 });
  await page.click('[data-action="scan"]');
  // Results open on the List view.
  await page.waitForSelector('[data-page="results"] [data-part="results-list"]', { timeout: 15000 });
}

const scenes = [
  {
    name: 'smart-scan',
    url: `${base}#/`,
    wait: '[data-part="disk-space"]',
  },
  {
    name: 'scanning',
    url: `${base}#/`,
    holdScan: true,
    wait: '[data-part="disk-space"]',
    act: async (page) => {
      await page.click('[data-action="scan"]');
      await page.waitForSelector('[data-view="scanning"] [data-category="projects"][data-state="scanning"]');
    },
  },
  {
    name: 'results-map',
    url: `${base}#/`,
    wait: '[data-part="disk-space"]',
    act: async (page) => {
      await runScanToResults(page);
      await page.getByRole('radio', { name: 'Map' }).click();
      await page.waitForSelector('[data-part="results-map"]');
    },
  },
  {
    name: 'results-list',
    url: `${base}#/`,
    wait: '[data-part="disk-space"]',
    act: async (page) => {
      await runScanToResults(page);
      await page.waitForSelector('[data-part="results-list"] [data-locked="true"]');
      await page.waitForSelector('[data-group="project_build"] [data-reason="recent"]');
      await page.getByText('in 2 code folders').waitFor();
    },
  },
  {
    name: 'clean-confirm',
    url: `${base}#/`,
    wait: '[data-part="disk-space"]',
    act: async (page) => {
      await runScanToResults(page);
      // Tick the "Check first" item (Xcode archives) so the confirmation sheet
      // shows the Check first warning.
      await page.waitForSelector('[data-item-id="xcode-archives"]');
      await page.locator('[data-item-id="xcode-archives"] input[type="checkbox"]').check();
      await page.click('[data-action="clean"]');
      await page.waitForSelector('[data-testid="check-first"]');
    },
  },
  {
    name: 'cleaned',
    url: `${base}#/`,
    wait: '[data-part="disk-space"]',
    act: async (page) => {
      await runScanToResults(page);
      // Only safe items are ticked, so Clean runs at once, with no sheet.
      await page.click('[data-action="clean"]');
      await page.waitForSelector('[data-view="cleaned"] [data-part="space-card"]');
    },
  },
  {
    name: 'history',
    url: `${base}#/history`,
    wait: '[data-part="history-row"]',
  },
  {
    name: 'settings',
    url: `${base}#/settings`,
    wait: '[data-section="exclusions"] [data-testid="folder-row"]',
    act: async (page) => {
      await page.waitForSelector('[data-testid="folder-detected"]');
    },
  },
  {
    name: 'doctor',
    url: `${base}#/advanced/doctor`,
    wait: 'text=All checks passed',
  },
];

const browser = await chromium.launch();

try {
  for (const scheme of ['light', 'dark']) {
    const context = await browser.newContext({
      viewport: { width: 1280, height: 860 },
      deviceScaleFactor: 1.5, // 1280 x 860 -> 1920 x 1290 crisp PNGs
      colorScheme: scheme,
      reducedMotion: 'reduce',
      locale: 'en-US',
      timezoneId: 'UTC',
    });
    for (const scene of scenes) {
      const page = await context.newPage();
      await page.addInitScript(installMock, { d: demoData, home: HOME, holdScan: Boolean(scene.holdScan) });
      await page.goto(scene.url);
      await page.waitForSelector(scene.wait, { timeout: 15000 });
      if (scene.act) await scene.act(page);
      await page.waitForTimeout(250);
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
