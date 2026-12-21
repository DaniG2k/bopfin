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
  id: 'nordic-fjord',
  name: 'Nordic Fjord',
  tagline: 'Glacier slate & polar aurora teal',
  description: 'Cobalt controls stand out against pale glacier mist by day. At night, aurora teal glows on deep slate.',
  preview: '/themes/nordic-fjord.svg',
  swatches: {
    light: {
      paper: '#eef5fa',
      card: '#ffffff',
      primary: '#2458b8',
      accent: '#087c80',
      ink: '#14283e',
    },
    dark: {
      paper: '#101e30',
      card: '#1b3046',
      primary: '#62efd7',
      accent: '#90bfff',
      ink: '#eef9ff',
    },
  },
};
