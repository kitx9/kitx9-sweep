/**
 * The app's own icon set, drawn for this app on a 24 × 24 grid: line icons
 * stroked in `currentColor` with round caps and joins, kept inside the 2–22
 * live area. `Icon.vue` renders them and sets the stroke width per size.
 *
 * An icon is a list of parts. A string is a stroked path; an object can also
 * fill the path or fade it.
 */
import { circle, dot, poly, rect, turn, wheel, type Point } from './shapes';

export interface IconShape {
  d: string;
  /** Filled with the icon colour as well as stroked. */
  fill?: boolean;
  /** Opacity of this part, for a faint track. */
  opacity?: number;
}

export type IconPart = string | IconShape;

// A claw hammer drawn upright, then tilted so the head sits top right.
const HAMMER_HEAD: Point[] = [
  [8, 3],
  [19, 3],
  [19, 9],
  [8, 9],
  [4.5, 6.25],
];
const HAMMER_HANDLE: Point[] = [
  [10.75, 9],
  [10.75, 20],
  [11.1, 20.65],
  [12, 21],
  [12.9, 20.65],
  [13.25, 20],
  [13.25, 9],
];

// A broom drawn upright, then tilted so it sweeps toward the bottom left.
const BROOM_TILT = 38;
const BROOM_SHIFT: [number, number] = [0.4, -0.6];
const broom = (points: Point[], closed: boolean): string =>
  poly(turn(points, BROOM_TILT, ...BROOM_SHIFT), closed);

// The lid of an emptied trash can, lifted on its left end.
const lid = (points: Point[]): string => poly(turn(points, -14, 0, 0, 4.5, 7), false);

/** The vertical rib inside a container box at (x, y). */
const rib = (x: number, y: number): string => `M${x + 4.25} ${y + 2}v3.5`;

export const ICONS = {
  // Actions and marks
  check: ['M5 12.5l4.5 4.5L19 7.5'],
  close: ['M6.5 6.5l11 11M17.5 6.5l-11 11'],
  plus: ['M12 5v14M5 12h14'],
  minus: ['M5 12h14'],
  'chevron-right': ['M9.5 6l6 6-6 6'],
  'chevron-left': ['M14.5 6l-6 6 6 6'],
  'chevron-down': ['M6 9.5l6 6 6-6'],
  'chevron-up': ['M6 14.5l6-6 6 6'],
  'arrow-right': ['M4.5 12h15M13.5 6l6 6-6 6'],
  'arrow-left': ['M19.5 12h-15M10.5 6l-6 6 6 6'],
  'arrow-down': ['M12 4.5v15M6 13.5l6 6 6-6'],
  'arrow-up': ['M12 19.5v-15M6 10.5l6-6 6 6'],
  'arrow-up-right': ['M7 17L17 7M8.5 7H17v8.5'],
  'external-link': ['M10 6.5H6.5a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V14', 'M14 4.5h5.5V10M19.5 4.5L11 13'],
  search: [circle(10.5, 10.5, 6.5), 'M15.25 15.25L20 20'],
  sort: ['M7.5 19.5v-15M3.75 8.25L7.5 4.5l3.75 3.75', 'M16.5 4.5v15M12.75 15.75l3.75 3.75 3.75-3.75'],
  filter: ['M4 5.5h16l-6.25 7.25v5.5L10.25 20v-7.25z'],
  undo: ['M8.5 4.5L4 9l4.5 4.5', 'M4 9h10.5a5.25 5.25 0 0 1 0 10.5H10'],
  refresh: [
    'M4.5 12a7.5 7.5 0 0 1 14-3.75M18.5 4.25v4h-4',
    'M19.5 12a7.5 7.5 0 0 1-14 3.75M5.5 19.75v-4h4',
  ],
  rescan: ['M20 12a8 8 0 1 1-2.34-5.66M17.66 2.34v4h-4'],
  download: ['M12 4v11M7.5 10.5L12 15l4.5-4.5M5 19.5h14'],
  copy: [rect(8.5, 8.5, 11.5, 11.5, 2), 'M15.5 8.5V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v7.5a2 2 0 0 0 2 2h2.5'],
  stop: [rect(6.5, 6.5, 11, 11, 2)],
  ellipsis: [dot(6, 12), dot(12, 12), dot(18, 12)],
  trash: [
    'M4 6.5h16',
    'M9 6.5V5a1.5 1.5 0 0 1 1.5-1.5h3A1.5 1.5 0 0 1 15 5v1.5',
    'M6 6.5l.9 12.1a2 2 0 0 0 2 1.9h6.2a2 2 0 0 0 2-1.9L18 6.5',
    'M10 10.5v6M14 10.5v6',
  ],
  'trash-empty': [
    lid([
      [4.5, 7],
      [19.5, 7],
    ]),
    lid([
      [9.25, 7],
      [9.25, 5.25],
      [10.25, 4.25],
      [13.75, 4.25],
      [14.75, 5.25],
      [14.75, 7],
    ]),
    'M5.5 10h13',
    'M6.25 10l.65 8.6a2 2 0 0 0 2 1.9h6.2a2 2 0 0 0 2-1.9l.65-8.6',
  ],
  broom: [
    broom(
      [
        [12, 1.5],
        [12, 10.5],
      ],
      false,
    ),
    broom(
      [
        [9.75, 10.5],
        [14.25, 10.5],
        [14.25, 13],
        [9.75, 13],
      ],
      true,
    ),
    broom(
      [
        [10, 13],
        [7.5, 21],
        [16.5, 21],
        [14, 13],
      ],
      false,
    ),
    broom(
      [
        [10.75, 16],
        [10.25, 21],
      ],
      false,
    ),
    broom(
      [
        [13.25, 16],
        [13.75, 21],
      ],
      false,
    ),
  ],
  sparkles: [
    'M10 4Q11.2 10.8 18 12 11.2 13.2 10 20 8.8 13.2 2 12 8.8 10.8 10 4z',
    'M18.5 2.75Q18.95 5.05 21.25 5.5 18.95 5.95 18.5 8.25 18.05 5.95 15.75 5.5 18.05 5.05 18.5 2.75z',
  ],
  // A chat bubble holding a command prompt, its corner left open for a spark:
  // AI coding assistants.
  assistant: [
    'M12.5 5H6.5A2.5 2.5 0 0 0 4 7.5v7.75a2.5 2.5 0 0 0 2.5 2.5H7v3l4-3h6.5a2.5 2.5 0 0 0 2.5-2.5V12',
    'M7.75 9.25l2.5 2.25-2.5 2.25M12.75 13.75h3',
    'M18 2.5Q18.55 5.7 21.75 6.25 18.55 6.8 18 10 17.45 6.8 14.25 6.25 17.45 5.7 18 2.5z',
  ],

  // Status
  'check-circle': [circle(12, 12, 9), 'M8.25 12.25l2.5 2.5 5-5'],
  'x-circle': [circle(12, 12, 9), 'M9.25 9.25l5.5 5.5M14.75 9.25l-5.5 5.5'],
  'alert-circle': [circle(12, 12, 9), 'M12 7.5v5', dot(12, 16.25)],
  info: [circle(12, 12, 9), 'M12 11v5.25', dot(12, 7.75)],
  help: [circle(12, 12, 9), 'M9.6 9.5a2.5 2.5 0 1 1 3.4 2.33c-.6.25-1 .8-1 1.45v.47', dot(12, 16.75)],
  warning: [
    'M10.27 4.5a2 2 0 0 1 3.46 0l7.2 12.5A2 2 0 0 1 19.2 20H4.8a2 2 0 0 1-1.73-3l7.2-12.5z',
    'M12 9.5V14',
    dot(12, 16.9),
  ],
  ban: [circle(12, 12, 9), 'M5.65 5.65l12.7 12.7'],
  clock: [circle(12, 12, 9), 'M12 7v5l3.5 2'],
  history: ['M3.5 12a8.5 8.5 0 1 0 2.5-6M6 2.5V6h3.5', 'M12 7.5V12l3 2'],
  spinner: [{ d: circle(12, 12, 8.5), opacity: 0.25 }, 'M12 3.5a8.5 8.5 0 0 1 8.5 8.5'],
  lock: [rect(5, 10.5, 14, 10, 2.5), 'M8 10.5V8a4 4 0 0 1 8 0v2.5'],
  'lock-keyhole': [rect(5, 10.5, 14, 10, 2.5), 'M8 10.5V8a4 4 0 0 1 8 0v2.5', 'M12 14.25v2.5'],
  'shield-check': [
    'M12 3.25L5 6v5.5c0 4.25 2.9 7.6 7 9.25 4.1-1.65 7-5 7-9.25V6z',
    'M9 12l2.25 2.25L15.25 10',
  ],
  eye: [
    'M2.75 12C4.75 8 8 5.75 12 5.75S19.25 8 21.25 12C19.25 16 16 18.25 12 18.25S4.75 16 2.75 12z',
    circle(12, 12, 3),
  ],
  'cloud-download': [
    'M8.5 18.5H7A4.5 4.5 0 0 1 6.6 9.52 5.75 5.75 0 0 1 17.65 10.1 4.25 4.25 0 0 1 17 18.5h-1.5',
    'M12 12v8.5M9.5 18l2.5 2.5 2.5-2.5',
  ],

  // Views and layout
  list: ['M9 6.5h11M9 12h11M9 17.5h11', dot(4.5, 6.5), dot(4.5, 12), dot(4.5, 17.5)],
  'list-checks': [
    'M10.5 6.5h9.5M10.5 12h9.5M10.5 17.5h9.5',
    'M3.5 6.5l1.25 1.25L7 5.5M3.5 12l1.25 1.25L7 11M3.5 17.5l1.25 1.25L7 16.5',
  ],
  treemap: [rect(3.5, 4, 17, 16, 2.5), 'M11 4v16M11 13H3.5M11 10h9.5M15.75 10v10'],
  sidebar: [rect(3, 4.5, 18, 15, 2.5), 'M9.5 4.5v15'],
  inbox: [
    'M3.5 13.5L6 5.5h12l2.5 8v5a1.5 1.5 0 0 1-1.5 1.5H5a1.5 1.5 0 0 1-1.5-1.5z',
    'M3.5 13.5H8l1.25 2.5h5.5L16 13.5h4.5',
  ],
  scan: [circle(12, 12, 9), circle(12, 12, 4.75), 'M12 12l5.5-5.5', dot(12, 12)],
  'scan-search': [
    'M4 8.5V6a2 2 0 0 1 2-2h2.5M15.5 4H18a2 2 0 0 1 2 2v2.5M20 15.5V18a2 2 0 0 1-2 2h-2.5M8.5 20H6a2 2 0 0 1-2-2v-2.5',
    circle(11.25, 11.25, 3.5),
    'M13.75 13.75L16.5 16.5',
  ],
  pie: [circle(12, 12, 9), 'M12 3v9h9'],
  'hard-drive': [rect(2.75, 5.5, 18.5, 13, 2.5), 'M2.75 12.5h18.5', dot(6.5, 15.5), 'M14.5 15.5h3'],

  // App and settings
  gear: [wheel(12, 12, 9.5, 7.25, 8, 9, 14), circle(12, 12, 3)],
  cog: [wheel(12, 12, 9, 6.75, 6, 13, 19), circle(12, 12, 2.5)],
  sun: [
    circle(12, 12, 4),
    'M12 3.5v2M12 18.5v2M3.5 12h2M18.5 12h2',
    'M6 6l1.4 1.4M16.6 16.6L18 18M18 6l-1.4 1.4M7.4 16.6L6 18',
  ],
  moon: ['M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5z'],
  monitor: [rect(3, 4, 18, 12.5, 2), 'M8.5 20.5h7M12 16.5v4'],
  appearance: [circle(12, 12, 9), { d: 'M12 3a9 9 0 0 1 0 18z', fill: true }],
  globe: [
    circle(12, 12, 9),
    'M3 12h18',
    'M12 3c-2.5 2.6-3.75 5.6-3.75 9s1.25 6.4 3.75 9c2.5-2.6 3.75-5.6 3.75-9S14.5 5.6 12 3z',
  ],
  terminal: [rect(3, 4.5, 18, 15, 2.5), 'M7 9.5l3 2.5-3 2.5M12.5 15H17'],
  stethoscope: [
    'M5.5 3.5H5v5a4.5 4.5 0 0 0 9 0v-5h-.5',
    'M9.5 13v1.5a5 5 0 0 0 10 0v-2',
    circle(19.5, 10.5, 2),
  ],

  // Files and folders
  folder: [
    'M3.5 7a2 2 0 0 1 2-2h3.6a2 2 0 0 1 1.6.8l1.1 1.45h6.7a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z',
  ],
  'folder-code': [
    'M3.5 7a2 2 0 0 1 2-2h3.6a2 2 0 0 1 1.6.8l1.1 1.45h6.7a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z',
    'M10 11.25L8 13.25l2 2M14 11.25l2 2-2 2',
  ],
  'folder-open': [
    'M3.5 17V7a2 2 0 0 1 2-2h3.6a2 2 0 0 1 1.6.8l1.1 1.45h5.7a2 2 0 0 1 2 2v1.3',
    'M3.5 17.5l2.4-6a1.5 1.5 0 0 1 1.4-.95h13.2a1 1 0 0 1 .93 1.37l-2.5 6.2A1.5 1.5 0 0 1 17.55 19H5a1.5 1.5 0 0 1-1.5-1.5z',
  ],
  'file-text': [
    'M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z',
    'M14 3v3.5A1.5 1.5 0 0 0 15.5 8H19',
    'M9 9.5h2M9 13h6M9 16.5h6',
  ],
  code: ['M8.5 7L3.5 12l5 5M15.5 7l5 5-5 5'],
  braces: [
    'M8.5 4.5h-1a2 2 0 0 0-2 2V10l-2 2 2 2v3.5a2 2 0 0 0 2 2h1',
    'M15.5 4.5h1a2 2 0 0 1 2 2V10l2 2-2 2v3.5a2 2 0 0 1-2 2h-1',
  ],

  // Rule groups: what a scan finds
  hammer: [poly(turn(HAMMER_HEAD, 45, -2.25, 1.25)), poly(turn(HAMMER_HANDLE, 45, -2.25, 1.25), false)],
  package: ['M12 3l8 4.5v9L12 21l-8-4.5v-9z', 'M4 7.5l8 4.5 8-4.5M12 12v9', 'M8 5.25l8 4.5v3'],
  crate: [rect(4, 4, 16, 16, 2), 'M4 8.5h16M4 15.5h16', 'M7.5 15.5l9-7'],
  snake: [
    'M4 19.5h8.5a3.25 3.25 0 0 0 0-6.5h-3a3.25 3.25 0 0 1 0-6.5H14',
    'M14 6.5c0-1.6 1.35-2.75 3-2.75s3 1.15 3 2.75-1.35 2.75-3 2.75-3-1.15-3-2.75z',
    dot(17.6, 5.9),
    'M20 6.5h1.75',
  ],
  speed: ['M8.5 7l5 5-5 5M14 7l5 5-5 5', 'M2.75 9.5h3M2 12h4.5M2.75 14.5h3'],
  jar: [
    rect(7, 3, 10, 3, 1),
    'M8 6v1.5c-1.5 1-2.5 2.2-2.5 4v7a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2v-7c0-1.8-1-3-2.5-4V6',
    'M5.5 12.5h13M5.5 16.5h13',
  ],
  layers: ['M12 3.5L21 8l-9 4.5L3 8z', 'M3 12l9 4.5 9-4.5', 'M3 16l9 4.5 9-4.5'],
  containers: [
    rect(2.75, 12.5, 8.5, 7.5, 1.5),
    rib(2.75, 12.5),
    rect(12.75, 12.5, 8.5, 7.5, 1.5),
    rib(12.75, 12.5),
    rect(7.75, 3.75, 8.5, 7.5, 1.5),
    rib(7.75, 3.75),
  ],
  phone: [rect(7, 2.75, 10, 18.5, 2.5), 'M10.75 18h2.5'],
  browser: [rect(3, 4, 18, 16, 2.5), 'M3 8.75h18', dot(6, 6.4), dot(8.5, 6.4), 'M7 12.5h6M7 16h10'],
  apps: [rect(4, 4, 6.5, 6.5, 1.75), rect(13.5, 4, 6.5, 6.5, 1.75), rect(4, 13.5, 6.5, 6.5, 1.75), rect(13.5, 13.5, 6.5, 6.5, 1.75)],
  chip: [
    rect(6, 6, 12, 12, 2),
    rect(9.5, 9.5, 5, 5, 1),
    'M9.5 3v3M14.5 3v3M9.5 18v3M14.5 18v3M3 9.5h3M3 14.5h3M18 9.5h3M18 14.5h3',
  ],
  logs: [rect(4.5, 3, 15, 18, 2), 'M8 8h8M8 12h8M8 16h5'],
  hourglass: [
    'M6.5 3.5h11M6.5 20.5h11',
    'M7.5 3.5v2.25c0 2 1.5 3.5 4.5 6.25 3-2.75 4.5-4.25 4.5-6.25V3.5',
    'M7.5 20.5v-2.25c0-2 1.5-3.5 4.5-6.25 3 2.75 4.5 4.25 4.5 6.25v2.25',
  ],
  downloads: [
    'M12 3.5v11M7.5 10l4.5 4.5 4.5-4.5',
    'M4 14.5v3A2.5 2.5 0 0 0 6.5 20h11a2.5 2.5 0 0 0 2.5-2.5v-3',
  ],
  archive: [rect(3, 4, 18, 4.5, 1.5), 'M4.5 8.5V18a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2V8.5', 'M10 12h4'],
} as const satisfies Record<string, readonly IconPart[]>;

/** The name of one of the app's icons. */
export type IconName = keyof typeof ICONS;

/** Every icon name, in drawing order. */
export const ICON_NAMES = Object.keys(ICONS) as IconName[];

/** The parts of `name` as path shapes. */
export function iconShapes(name: IconName): IconShape[] {
  return (ICONS[name] as readonly IconPart[]).map((part) => (typeof part === 'string' ? { d: part } : part));
}
