export const GITHUB_URL = 'https://github.com/DaniG2k/bopfin';
export const INSTALL_COMMAND = 'curl -fsSL https://bopfin.com/install.sh | sh';

/** One title in the cinema preview. All are real, and `id` names its poster and still in ./art. */
export interface FilmItem {
  id: string;
  title: string;
  year: number;
  /** The line above the title: genres for a film, episode code and name for a show. */
  eyebrow: string;
  minutes: number;
  progress: number;
  rating?: number;
  pills: string[];
  overview: string;
}

export const FILMS: FilmItem[] = [
  {
    id: 'metropolis',
    title: 'Metropolis',
    year: 1927,
    eyebrow: 'Sci-Fi · Drama',
    minutes: 153,
    progress: 38,
    rating: 8.3,
    pills: ['1080p', 'HEVC'],
    overview: 'The son of the city’s master goes underground and meets the people who keep the lights on.',
  },
  {
    id: 'charade',
    title: 'Charade',
    year: 1963,
    eyebrow: 'Mystery · Comedy · Romance',
    minutes: 113,
    progress: 0,
    rating: 7.8,
    pills: ['1080p', 'H.264'],
    overview: 'Her husband is dead, the flat has been emptied, and three men at the funeral want their money.',
  },
  {
    id: 'nosferatu',
    title: 'Nosferatu',
    year: 1922,
    eyebrow: 'Horror',
    minutes: 94,
    progress: 71,
    rating: 7.8,
    pills: ['1080p', 'H.264'],
    overview: 'A clerk travels to the Carpathians to close a house sale. The buyer moves in across the street.',
  },
  {
    id: 'his-girl-friday',
    title: 'His Girl Friday',
    year: 1940,
    eyebrow: 'Comedy · Romance',
    minutes: 92,
    progress: 0,
    rating: 7.8,
    pills: ['1080p', 'HEVC'],
    overview: 'An editor has one day to stop his ex-wife, and best reporter, from catching the train to Albany.',
  },
  {
    id: 'the-general',
    title: 'The General',
    year: 1926,
    eyebrow: 'Comedy · Action',
    minutes: 78,
    progress: 0,
    rating: 8.1,
    pills: ['1080p', '5.1', 'H.264'],
    overview: 'Union spies steal his locomotive, so he borrows another one and goes after it alone.',
  },
  {
    id: 'sherlock-holmes',
    title: 'Sherlock Holmes',
    year: 1954,
    eyebrow: 'S1:E1 · The Case of the Cunningham Heritage',
    minutes: 27,
    progress: 54,
    pills: ['480p', 'H.264'],
    overview: 'Back from the war and short of money, Dr. Watson agrees to share rooms with a stranger in Baker Street.',
  },
  {
    id: 'carnival-of-souls',
    title: 'Carnival of Souls',
    year: 1962,
    eyebrow: 'Horror · Mystery',
    minutes: 78,
    progress: 0,
    rating: 7.0,
    pills: ['1080p', 'H.264'],
    overview: 'A church organist survives a car crash, takes a job in Utah and can’t stop looking at the empty pavilion.',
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

/** Catalog ids for the Recently Added shelf. Only these need the large sleeve in ./art/sleeves. */
export const FEATURED_ALBUMS = ['debussy', 'armstrong', 'satie', 'stravinsky', 'schubert', 'waller', 'scarlatti'];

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
