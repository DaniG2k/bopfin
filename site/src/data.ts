export const GITHUB_URL = 'https://github.com/DaniG2k/bopfin';
export const INSTALL_COMMAND = 'curl -fsSL https://bopfin.com/install.sh | sh';

export interface FilmItem {
  id: string;
  title: string;
  year: number;
  genre: string;
  minutes: number;
  progress: number;
  mode: string;
  rating: string;
  tagline: string;
  kind: 'Movie' | 'Series';
}

export const FILMS: FilmItem[] = [
  {
    id: 'orbital',
    title: 'Orbital Drift',
    year: 2025,
    genre: 'Sci-Fi',
    minutes: 134,
    progress: 42,
    mode: 'Direct Play',
    rating: '8.7',
    tagline: 'A deep-space cartographer charts a silent signal past Jupiter’s outer ring.',
    kind: 'Movie',
  },
  {
    id: 'velvet',
    title: 'Midnight Express',
    year: 2024,
    genre: 'Neo-Noir',
    minutes: 118,
    progress: 68,
    mode: 'VA-API',
    rating: '8.4',
    tagline: 'One last sleeper train across rain-soaked Europe holds a missing reel of film.',
    kind: 'Movie',
  },
  {
    id: 'kyoto',
    title: 'Lantern District',
    year: 2026,
    genre: 'Drama · S1 E4',
    minutes: 52,
    progress: 81,
    mode: 'Direct Play',
    rating: '9.1',
    tagline: 'Three generations of vinyl pressers keep a hidden Kyoto listening bar alive.',
    kind: 'Series',
  },
  {
    id: 'solstice',
    title: 'Solaris Point',
    year: 2025,
    genre: 'Adventure',
    minutes: 112,
    progress: 24,
    mode: 'Direct Play',
    rating: '8.2',
    tagline: 'At the edge of the Arctic circle, a lighthouse crew waits for the sun to return.',
    kind: 'Movie',
  },
  {
    id: 'afterglow',
    title: 'Aurora Station',
    year: 2025,
    genre: 'Mystery · S2 E3',
    minutes: 47,
    progress: 55,
    mode: 'VA-API',
    rating: '8.9',
    tagline: 'Strange radio echoes sweep an alpine observatory on the longest night of winter.',
    kind: 'Series',
  },
];

export const PREVIEW_THEMES = [
  { id: 'bopfin', name: 'Airy Lilac' },
  { id: 'velvet-theater', name: 'Velvet Theater' },
  { id: 'nordic-fjord', name: 'Nordic Fjord' },
  { id: 'kyoto-sunset', name: 'Kyoto Sunset' },
  { id: 'emerald-lounge', name: 'Emerald Lounge' },
  { id: 'electric-indigo', name: 'Electric Indigo' },
] as const;

export const FEATURED_ALBUMS = [
  { title: 'Glass Harbor', artist: 'Maren Lind', codec: 'FLAC 24/96', art: 0, trackId: 12 },
  { title: 'Paper Sun', artist: 'Kaito Mori', codec: 'FLAC 16/44', art: 1, trackId: 47 },
  { title: 'Night Transit', artist: 'Sora Quartet', codec: 'ALAC 24/48', art: 2, trackId: 83 },
  { title: 'Velvet Echoes', artist: 'Nora Vale', codec: 'FLAC 24/96', art: 3, trackId: 129 },
];

// Illustrative 4K HDR → 1080p profiles, not readings from the visitor's hardware.
export const HARDWARE = [
  { name: 'macOS', api: 'VideoToolbox', streams: 4, cpu: 19, fps: 118 },
  { name: 'AMD', api: 'VA-API', streams: 3, cpu: 34, fps: 94 },
  { name: 'Intel', api: 'QSV', streams: 2, cpu: 62, fps: 57 },
  { name: 'NVIDIA', api: 'NVENC', streams: 5, cpu: 24, fps: 141 },
];

// Measured on the same 10,000 tagged MP3s. Values are in Bopfin, Emby, Jellyfin order.
interface BenchmarkItem {
  title: string;
  unit: string;
  values: [number, number, number];
  decimals: [number, number, number];
}

export const BENCHMARKS: BenchmarkItem[] = [
  { title: 'Scan 10,000 tracks', unit: 's', values: [0.85, 123.6, 260], decimals: [2, 1, 1] },
  { title: 'Fresh idle RAM', unit: 'MiB', values: [5.8, 110.8, 158.9], decimals: [1, 1, 1] },
  { title: 'Shuffle 10,000 tracks', unit: 'ms', values: [6.5, 49.4, 155.8], decimals: [1, 1, 1] },
  { title: 'Idle RAM after scan', unit: 'MiB', values: [34.3, 225.3, 329.8], decimals: [1, 1, 1] },
  { title: 'Cold start', unit: 'ms', values: [212, 1187, 3068], decimals: [0, 0, 0] },
  { title: 'Server install', unit: 'MB', values: [18.8, 184.8, 239.3], decimals: [1, 1, 1] },
];

export function measurement(stat: BenchmarkItem, lane: number, value = stat.values[lane]): string {
  const digits = stat.decimals[lane];
  return value.toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits }) + ' ' + stat.unit;
}

export const COMPARISON = [
  ...BENCHMARKS.map(stat => [stat.title, ...stat.values.map((_, lane) => measurement(stat, lane))]),
  ['Docker image', '832 MB', '1.35 GB', '2.49 GB'],
];
