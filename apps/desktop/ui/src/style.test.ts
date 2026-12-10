// @vitest-environment node
// @ts-expect-error The UI has no Node types; this test runs in Node.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

// Read from disk: the test runner replaces stylesheet imports with nothing.
const css: string = readFileSync(new URL('./style.css', import.meta.url), 'utf8');

/** The `--kx-*` declarations of the first block that starts with `selector`. */
function block(selector: string): Record<string, string> {
  const start = css.indexOf(`\n${selector} {`);
  expect(start, selector).toBeGreaterThanOrEqual(0);
  const body = css.slice(start, css.indexOf('\n}', start));
  return Object.fromEntries([...body.matchAll(/^\s*(--kx-[\w-]+):\s*([^;]+);/gm)].map((m) => [m[1], m[2].trim()]));
}

const light = block(':root');
const THEMES = { light, dark: { ...light, ...block(":root[data-theme='dark']") } };

type Rgb = number[];

function rgb(tokens: Record<string, string>, name: string): Rgb {
  const value = tokens[`--kx-${name}`];
  const alias = value?.match(/^var\(--kx-([\w-]+)\)$/);
  if (alias) {
    return rgb(tokens, alias[1]);
  }
  expect(value, `--kx-${name}`).toMatch(/^#[0-9a-f]{6}$/i);
  return [1, 3, 5].map((i) => parseInt(value.slice(i, i + 2), 16));
}

function luminance(color: Rgb): number {
  const [r, g, b] = color.map((v) => {
    const c = v / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG contrast ratio. */
function contrast(a: Rgb, b: Rgb): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** `color-mix(in srgb, a share, b)`. */
function mix(a: Rgb, b: Rgb, share: number): Rgb {
  return a.map((v, i) => v * share + b[i] * (1 - share));
}

const PAGE = ['bg', 'surface', 'surface-2'];

/** Text colour, then every background it is written on. */
const TEXT: [string, string[]][] = [
  ['text', [...PAGE, 'surface-3', 'sidebar', 'sheet', 'control', 'field', 'seg-on']],
  ['muted', [...PAGE, 'surface-3', 'sidebar', 'sheet']],
  ['subtle', [...PAGE, 'sidebar', 'sheet']],
  ['accent-strong', [...PAGE, 'accent-soft']],
  ['accent-fg', ['accent', 'accent-hover']],
  ['pending', [...PAGE, 'pending-soft']],
  ['danger', [...PAGE, 'danger-soft']],
  ['danger-fg', ['danger-solid', 'danger-hover']],
  ['ok', [...PAGE, 'ok-soft']],
  ['toast-fg', ['toast']],
  ['toast-action', ['toast']],
  ['toast-warn', ['toast']],
];

const RISKS = ['regenerable', 'redownload', 'user-data', 'protected'];
const MAP = ['blue', 'indigo', 'green', 'orange', 'pink', 'purple', 'teal', 'gray'];

describe.each(Object.entries(THEMES))('%s tokens', (_theme, tokens) => {
  it.each(TEXT)('%s reads on each of its backgrounds (4.5:1)', (text, backgrounds) => {
    for (const background of backgrounds) {
      const ratio = contrast(rgb(tokens, text), rgb(tokens, background));
      expect(ratio, `${text} on ${background}`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it.each(RISKS)('the %s risk icon stands out (3:1) and its pill label reads', (risk) => {
    const soft = `risk-${risk}-soft`;
    expect(contrast(rgb(tokens, `risk-${risk}`), rgb(tokens, 'surface'))).toBeGreaterThanOrEqual(3);
    expect(contrast(rgb(tokens, `risk-${risk}`), rgb(tokens, soft))).toBeGreaterThanOrEqual(3);
    expect(contrast(rgb(tokens, 'text'), rgb(tokens, soft))).toBeGreaterThanOrEqual(4.5);
  });

  it.each(MAP)('a label reads on the %s map tile', (color) => {
    const tile = mix(rgb(tokens, `map-${color}`), rgb(tokens, 'surface'), 0.38);
    expect(contrast(rgb(tokens, 'text'), tile)).toBeGreaterThanOrEqual(4.5);
  });
});
