export interface ThemeMeta {
  id: string;
  name: string;
  tagline: string;
  description: string;
  preview: string;
  swatches: {
    light: { paper: string; card: string; primary: string; accent: string; ink: string };
    dark: { paper: string; card: string; primary: string; accent: string; ink: string };
  };
}

export const meta: ThemeMeta = {
  id: 'electric-indigo',
  name: 'Electric Indigo',
  tagline: 'Silver pearl & midnight studio cyan',
  description: 'Cobalt controls stand out against pearly silver in light mode. In the dark, cyan and violet glow through midnight navy glass.',
  preview: '/themes/electric-indigo.svg',
  swatches: {
    light: { paper: '#f2f5fb', card: '#ffffff', primary: '#244de3', accent: '#6552e8', ink: '#101832' },
    dark: { paper: '#070e21', card: '#121d38', primary: '#63e6ff', accent: '#ae9bff', ink: '#f3f7ff' },
  },
};
