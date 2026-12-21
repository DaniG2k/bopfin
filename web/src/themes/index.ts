import "./velvet-theater/theme.css";
import "./nordic-fjord/theme.css";
import "./kyoto-sunset/theme.css";
import "./emerald-lounge/theme.css";
import "./electric-indigo/theme.css";

import { meta as velvetTheater, type ThemeMeta } from "./velvet-theater/meta";
import { meta as nordicFjord } from "./nordic-fjord/meta";
import { meta as kyotoSunset } from "./kyoto-sunset/meta";
import { meta as emeraldLounge } from "./emerald-lounge/meta";
import { meta as electricIndigo } from "./electric-indigo/meta";

export type { ThemeMeta };

export type ThemePaletteId =
  | "bopfin"
  | "velvet-theater"
  | "nordic-fjord"
  | "kyoto-sunset"
  | "emerald-lounge"
  | "electric-indigo";

export const DEFAULT_THEME: ThemeMeta = {
  id: "bopfin",
  name: "Airy Lilac",
  tagline: "Pastel violet, mint & warm paper",
  description: "Bopfin's signature airy palette: sunlit cream paper, lavender glass, and crisp midnight indigo after dark.",
  preview: "",
  swatches: {
    light: { paper: "#faf9f6", card: "#ffffff", primary: "#4f46e5", accent: "#7162ed", ink: "#18181b" },
    dark: { paper: "#191922", card: "#242431", primary: "#b7acff", accent: "#aa9cff", ink: "#faf9ff" },
  },
};

export const THEMES: readonly ThemeMeta[] = [
  DEFAULT_THEME,
  velvetTheater,
  nordicFjord,
  kyotoSunset,
  emeraldLounge,
  electricIndigo,
];

const THEME_IDS = new Set<string>(THEMES.map((t) => t.id));

export function isThemePaletteId(value: string | null | undefined): value is ThemePaletteId {
  return typeof value === "string" && THEME_IDS.has(value);
}

export function themeById(id: ThemePaletteId): ThemeMeta {
  return THEMES.find((t) => t.id === id) ?? DEFAULT_THEME;
}
