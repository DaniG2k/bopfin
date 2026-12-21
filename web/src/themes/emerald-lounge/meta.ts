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
  id: 'emerald-lounge',
  name: 'Emerald Lounge',
  tagline: 'Sage linen & midnight forest jade',
  description: 'Sage linen and deep jade by day. After dark, warm brass glows against emerald glass in a quiet garden listening room.',
  preview: '/themes/emerald-lounge.svg',
  swatches: {
    light: {
      paper: '#f2f4e9',
      card: '#fffef6',
      primary: '#075b45',
      accent: '#298064',
      ink: '#142e26',
    },
    dark: {
      paper: '#081e1a',
      card: '#10332b',
      primary: '#87e3ba',
      accent: '#e7c27b',
      ink: '#f1f6e9',
    },
  },
};
