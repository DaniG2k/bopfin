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
  id: 'velvet-theater',
  name: 'Velvet Theater',
  tagline: 'Alabaster silk & OLED crimson gold',
  description: 'Warm alabaster and cinema burgundy by day. After dark, crimson and champagne gold glow against deep obsidian.',
  preview: '/themes/velvet-theater.svg',
  swatches: {
    light: { paper: '#faf5ed', card: '#fffdf9', primary: '#881633', accent: '#986326', ink: '#27161c' },
    dark: { paper: '#09070a', card: '#1b1117', primary: '#ff4561', accent: '#f5d197', ink: '#fff6e8' },
  },
};
