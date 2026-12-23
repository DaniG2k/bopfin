/** Preview artwork, bundled so nothing is loaded from another host. Sources are listed in public/art-credits.txt. */
type Images = Record<string, string>;

const posters: Images = import.meta.glob('./art/posters/*.webp', { eager: true, query: '?url', import: 'default' });
const stills: Images = import.meta.glob('./art/stills/*.webp', { eager: true, query: '?url', import: 'default' });
const sleeves: Images = import.meta.glob('./art/sleeves/*.webp', { eager: true, query: '?url', import: 'default' });
const thumbs: Images = import.meta.glob('./art/thumbs/*.webp', { eager: true, query: '?url', import: 'default' });

// Titles are always printed next to the artwork, so every image is decorative.
const image = (src: string, cls: string, width: number, height: number, attrs = ''): string =>
  `<img class="${cls}" src="${src}" width="${width}" height="${height}" alt="" draggable="false" ${attrs}>`;

export const poster = (id: string): string =>
  image(posters[`./art/posters/${id}.webp`], 'poster-art', 420, 630, 'loading="lazy"');

export const still = (id: string): string => image(stills[`./art/stills/${id}.webp`], 'hero-art', 1160, 689);

export const sleeve = (id: string): string => image(sleeves[`./art/sleeves/${id}.webp`], 'sleeve', 352, 352);

export const thumb = (id: string): string =>
  image(thumbs[`./art/thumbs/${id}.webp`], 'cover', 120, 120, 'loading="lazy"');
