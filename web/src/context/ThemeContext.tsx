import { createContext, useContext, useLayoutEffect, useState, type ReactNode } from "react";
import { isThemePaletteId, themeById, type ThemePaletteId } from "../themes";

export type Theme = "light" | "system" | "dark";
const themeStorageKey = "bopfin-app-theme";
const paletteStorageKey = "bopfin-app-palette";

interface ThemeContextValue {
  theme: Theme;
  setTheme: (theme: Theme) => void;
  palette: ThemePaletteId;
  setPalette: (palette: ThemePaletteId) => void;
  resolvedDark: boolean;
}

const ThemeContext = createContext<ThemeContextValue | null>(null);

function readTheme(): Theme {
  try {
    const saved = localStorage.getItem(themeStorageKey);
    if (saved === "system" || saved === "dark") return saved;
  } catch {
    // Storage may be disabled. The picker still works for this session.
  }
  return "light";
}

function readPalette(): ThemePaletteId {
  try {
    const saved = localStorage.getItem(paletteStorageKey);
    if (isThemePaletteId(saved)) return saved;
  } catch {
    // Storage may be disabled.
  }
  return "bopfin";
}

export function ThemeProvider({ children }: { children: ReactNode }) {
  const [theme, selectTheme] = useState<Theme>(readTheme);
  const [palette, selectPalette] = useState<ThemePaletteId>(readPalette);
  const [resolvedDark, setResolvedDark] = useState<boolean>(() => {
    if (typeof window === "undefined") return false;
    return theme === "dark" || (theme === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  });

  useLayoutEffect(() => {
    const system = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const dark = theme === "dark" || (theme === "system" && system.matches);
      setResolvedDark(dark);
      document.documentElement.dataset.theme = dark ? "dark" : "light";
      if (palette === "bopfin") {
        delete document.documentElement.dataset.palette;
      } else {
        document.documentElement.dataset.palette = palette;
      }
      const meta = themeById(palette);
      const paper = dark ? meta.swatches.dark.paper : meta.swatches.light.paper;
      document.querySelector('meta[name="theme-color"]')?.setAttribute("content", paper);
    };
    apply();
    if (theme !== "system") return;
    system.addEventListener("change", apply);
    return () => system.removeEventListener("change", apply);
  }, [theme, palette]);

  function setTheme(next: Theme) {
    selectTheme(next);
    try {
      localStorage.setItem(themeStorageKey, next);
    } catch {
      // Keep using the in-memory preference.
    }
  }

  function setPalette(next: ThemePaletteId) {
    selectPalette(next);
    try {
      localStorage.setItem(paletteStorageKey, next);
    } catch {
      // Keep using the in-memory preference.
    }
  }

  return (
    <ThemeContext.Provider value={{ theme, setTheme, palette, setPalette, resolvedDark }}>
      {children}
    </ThemeContext.Provider>
  );
}

export function useTheme() {
  const value = useContext(ThemeContext);
  if (!value) throw new Error("ThemeProvider is missing");
  return value;
}
