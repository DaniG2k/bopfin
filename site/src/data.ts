export const GITHUB_URL = 'https://github.com/DaniG2k/bopfin';
export const INSTALL_COMMAND = 'curl -fsSL https://bopfin.com/install.sh | sh';

export const FILMS = [
  {
    title: 'Beyond the Ridge',
    year: 2025,
    genre: 'Adventure',
    minutes: 128,
    progress: 42,
    mode: 'Direct Play',
  },
  { title: 'Midnight Signal', year: 2024, genre: 'Mystery', minutes: 113, progress: 68, mode: 'VA-API' },
  { title: 'Amber Dunes', year: 2026, genre: 'Sci-fi', minutes: 105, progress: 24, mode: 'Direct Play' },
  {
    title: 'Quiet Tides',
    year: 2024,
    genre: 'Drama · S1 E4',
    minutes: 54,
    progress: 81,
    mode: 'Direct Play',
  },
  { title: 'Afterglow', year: 2025, genre: 'Fantasy · S2 E3', minutes: 47, progress: 55, mode: 'VA-API' },
];

// Illustrative 4K HDR → 1080p profiles, not readings from the visitor's hardware.
export const HARDWARE = [
  { name: 'macOS', api: 'VideoToolbox', streams: 4, cpu: 19, fps: 118 },
  { name: 'AMD', api: 'VA-API', streams: 3, cpu: 34, fps: 94 },
  { name: 'Intel', api: 'QSV', streams: 2, cpu: 62, fps: 57 },
  { name: 'NVIDIA', api: 'NVENC', streams: 5, cpu: 24, fps: 141 },
];

export interface BenchmarkItem {
  title: string;
  direction: 'lower' | 'higher';
  badge: string;
  values: [string, string];
  /** Target bar percentage [bopfin, jellyfin] */
  pct: [number, number];
  /** Race duration in ms [bopfin, jellyfin] so faster bar visibly wins the race */
  durationMs: [number, number];
  /** Numeric counter config [bopfin, jellyfin] */
  counter: [{ to: number; prefix?: string; suffix: string; decimals?: number }, { to: number; prefix?: string; suffix: string; decimals?: number }];
}

export const BENCHMARKS: BenchmarkItem[] = [
  {
    title: 'Idle RAM',
    direction: 'lower',
    badge: '60× lighter',
    values: ['~20 MB', '1,200 MB'],
    pct: [4, 100],
    durationMs: [520, 1750],
    counter: [
      { to: 20, prefix: '~', suffix: ' MB' },
      { to: 1200, suffix: ' MB' },
    ],
  },
  {
    title: '10k-track scan',
    direction: 'lower',
    badge: '933× faster',
    values: ['0.9 s', '14 min'],
    pct: [3, 100],
    durationMs: [450, 2100],
    counter: [
      { to: 0.9, suffix: ' s', decimals: 1 },
      { to: 14, suffix: ' min' },
    ],
  },
  {
    title: '50k shuffle · library coverage',
    direction: 'higher',
    badge: '100% of library',
    values: ['100% · 4 ms', '0.2% · Page 1 only'],
    pct: [100, 3],
    durationMs: [900, 1600],
    counter: [
      { to: 100, suffix: '% · 4 ms' },
      { to: 0.2, suffix: '% · Page 1 only', decimals: 1 },
    ],
  },
  {
    title: 'Binary size',
    direction: 'lower',
    badge: '25× smaller',
    values: ['~15 MB', '~380 MB'],
    pct: [5, 100],
    durationMs: [550, 1650],
    counter: [
      { to: 15, prefix: '~', suffix: ' MB' },
      { to: 380, prefix: '~', suffix: ' MB' },
    ],
  },
];

export const COMPARISON: [string, string, string, string][] = [
  ['Architecture', 'Single ~15 MB Rust binary', '.NET runtime', '.NET runtime'],
  ['Idle RAM', '~20 MB', '500 MB – 2 GB', '400 MB – 1.5 GB'],
  ['Music shuffle', '100% library-wide (Smart & Uniform)', 'First loaded page only', 'Queue-limited shuffle'],
  ['Hardware transcoding', 'Free (VA-API, QSV, NVENC, VideoToolbox)', 'Free', 'Paid Emby Premiere'],
  ['Web UI & design', 'Modern embedded cinema + music SPA', 'Dated legacy themes', 'Dated legacy themes'],
  ['Audio scanning', 'Native Rust lofty tagger', 'ffprobe per file', 'ffprobe per file'],
  ['Migration', 'Reuses .nfo, posters & .srt on port 8096', 'Native .nfo / art', 'Native .nfo / art'],
  ['License & pricing', '100% Free · MIT License', 'Free · GPLv2', 'Closed source + paid tier'],
];
