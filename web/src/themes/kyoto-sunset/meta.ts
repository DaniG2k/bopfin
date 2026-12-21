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
  id: 'kyoto-sunset',
  name: 'Kyoto Sunset',
  tagline: 'Warm washi paper & lantern terracotta',
  description: 'Vermilion on sunlit washi paper fades to smoked cedar at dusk, with coral and amber accents that glow like paper lanterns.',
  preview: '/themes/kyoto-sunset.svg',
  swatches: {
    light: {
      paper: '#faf1e2',
      card: '#fffaf0',
      primary: '#b43e24',
      accent: '#d65e32',
      ink: '#37221e',
    },
    dark: {
      paper: '#201816',
      card: '#302320',
      primary: '#ff9475',
      accent: '#ffc183',
      ink: '#fff0da',
    },
  },
};
