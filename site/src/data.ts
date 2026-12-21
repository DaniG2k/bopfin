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
  values: [string, string, string];
  /** Target bar percentage [bopfin, emby, jellyfin] */
  pct: [number, number, number];
  /** Race duration in ms [bopfin, emby, jellyfin] so faster bar visibly wins the race */
  durationMs: [number, number, number];
  /** Numeric counter config [bopfin, emby, jellyfin] */
  counter: [
    { to: number; prefix?: string; suffix: string; decimals?: number },
    { to: number; prefix?: string; suffix: string; decimals?: number },
    { to: number; prefix?: string; suffix: string; decimals?: number },
  ];
}

export const BENCHMARKS: BenchmarkItem[] = [
  {
    title: '10k-track audio scan',
    direction: 'lower',
    badge: '306× faster',
    values: ['0.85 s', '123.6 s', '260.0 s'],
    pct: [4, 48, 100],
    durationMs: [460, 1500, 2100],
    counter: [
      { to: 0.85, suffix: ' s', decimals: 2 },
      { to: 123.6, suffix: ' s', decimals: 1 },
      { to: 260.0, suffix: ' s', decimals: 1 },
    ],
  },
  {
    title: 'Idle RAM (post-10k scan)',
    direction: 'lower',
    badge: '9.6× lighter',
    values: ['34.3 MiB', '225.3 MiB', '329.8 MiB'],
    pct: [10, 68, 100],
    durationMs: [520, 1450, 1850],
    counter: [
      { to: 34.3, suffix: ' MiB', decimals: 1 },
      { to: 225.3, suffix: ' MiB', decimals: 1 },
      { to: 329.8, suffix: ' MiB', decimals: 1 },
    ],
  },
  {
    title: '10k-track shuffle latency',
    direction: 'lower',
    badge: '24× faster',
    values: ['6.5 ms', '49.4 ms', '155.8 ms'],
    pct: [5, 32, 100],
    durationMs: [480, 1200, 1750],
    counter: [
      { to: 6.5, suffix: ' ms', decimals: 1 },
      { to: 49.4, suffix: ' ms', decimals: 1 },
      { to: 155.8, suffix: ' ms', decimals: 1 },
    ],
  },
  {
    title: 'Cold start to ready',
    direction: 'lower',
    badge: '14.5× faster',
    values: ['212 ms', '1,187 ms', '3,068 ms'],
    pct: [7, 39, 100],
    durationMs: [480, 1300, 1850],
    counter: [
      { to: 212, suffix: ' ms' },
      { to: 1187, suffix: ' ms' },
      { to: 3068, suffix: ' ms' },
    ],
  },
  {
    title: 'Server install size',
    direction: 'lower',
    badge: '12.7× smaller',
    values: ['18.8 MB', '184.8 MB', '239.3 MB'],
    pct: [8, 77, 100],
    durationMs: [520, 1500, 1800],
    counter: [
      { to: 18.8, suffix: ' MB', decimals: 1 },
      { to: 184.8, suffix: ' MB', decimals: 1 },
      { to: 239.3, suffix: ' MB', decimals: 1 },
    ],
  },
  {
    title: 'Shuffle library coverage',
    direction: 'higher',
    badge: '100% of library',
    values: ['100% · full deck', '18% · queue cap', '2% · page 1'],
    pct: [100, 18, 4],
    durationMs: [880, 1400, 1650],
    counter: [
      { to: 100, suffix: '% · full deck' },
      { to: 18, suffix: '% · queue cap' },
      { to: 2, suffix: '% · page 1' },
    ],
  },
];

export const COMPARISON: [string, string, string, string][] = [
  ['Architecture', 'Single 18.8 MB Rust binary', '.NET runtime (239.3 MB)', '.NET runtime (184.8 MB)'],
  ['Fresh idle RAM', '5.8 MiB', '158.9 MiB', '110.8 MiB'],
  ['Idle RAM (10k tracks)', '34.3 MiB', '329.8 MiB', '225.3 MiB'],
  ['10k-track scan', '0.85 s', '260.0 s (4m 20s)', '123.6 s (2m 04s)'],
  ['Cold start time', '212 ms', '3,068 ms', '1,187 ms'],
  ['Music shuffle', '100% library-wide · 6.5 ms', '155.8 ms · page-limited UI', '49.4 ms · queue-limited'],
  ['Docker image (w/ FFmpeg)', '832 MB', '2.49 GB', '1.35 GB'],
  ['Hardware transcoding', 'Free (VA-API, QSV, NVENC, VideoToolbox)', 'Free', 'Paid Emby Premiere'],
  ['License & pricing', '100% Free · MIT License', 'Free · GPLv2', 'Closed source + paid tier'],
];
