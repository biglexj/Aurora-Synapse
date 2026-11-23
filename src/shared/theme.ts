/**
 * Gestión centralizada de temas de Synapse.
 *
 * Consume los tokens compartidos de Core (`biglex-app-base.json` v1.0.0)
 * para el tema Aurora (predeterminado en instalaciones nuevas) y preserva
 * la paleta previa de la aplicación bajo el tema Clásico.
 *
 * Dimensiones separadas según `theme-management.md`:
 * - `ThemeFamily`: "aurora" | "classic"
 * - `ThemeMode`: "system" | "dark" | "light"
 */

export const BIGLEX_BASE_PALETTE_SOURCE = "Docs/global/design/palettes/biglex-app-base.json";
export const BIGLEX_BASE_PALETTE_VERSION = "1.0.0";

export type ThemeFamily = "aurora" | "classic";
export type ThemeMode = "system" | "dark" | "light";
export type EffectiveMode = "dark" | "light";

export const THEME_FAMILY_STORAGE_KEY = "synapse_theme_family";
export const THEME_MODE_STORAGE_KEY = "synapse_theme";

export interface ThemeOption {
  id: ThemeFamily;
  name: string;
  description: string;
  accentName: string;
  swatches: {
    light: { background: string; surface: string; accent: string };
    dark: { background: string; surface: string; accent: string };
  };
}

export const THEME_FAMILIES: readonly ThemeOption[] = [
  {
    id: "aurora",
    name: "Aurora",
    description: "Base común del ecosistema con matiz menta/esmeralda y Ely turquesa.",
    accentName: "Ely turquesa",
    swatches: {
      light: { background: "#FAFFFD", surface: "#F6FBF9", accent: "#00C9B9" },
      dark: { background: "#020908", surface: "#071512", accent: "#00C9B9" },
    },
  },
  {
    id: "classic",
    name: "Clásico",
    description: "La paleta azul original de Synapse en tonos pizarra.",
    accentName: "Azul clásico",
    swatches: {
      light: { background: "#F1F5F9", surface: "#FFFFFF", accent: "#2563EB" },
      dark: { background: "#080C14", surface: "#0F1523", accent: "#3B82F6" },
    },
  },
] as const;

export function parseThemeFamily(raw: string | null): ThemeFamily {
  return raw === "classic" ? "classic" : "aurora";
}

export function parseThemeMode(raw: string | null): ThemeMode {
  if (raw === "dark" || raw === "light" || raw === "system") {
    return raw;
  }
  return "system";
}

export function loadThemeFamily(): ThemeFamily {
  try {
    return parseThemeFamily(localStorage.getItem(THEME_FAMILY_STORAGE_KEY));
  } catch {
    return "aurora";
  }
}

export function loadThemeMode(): ThemeMode {
  try {
    return parseThemeMode(localStorage.getItem(THEME_MODE_STORAGE_KEY));
  } catch {
    return "system";
  }
}

export function saveThemeFamily(family: ThemeFamily): void {
  try {
    localStorage.setItem(THEME_FAMILY_STORAGE_KEY, family);
  } catch {
    // El tema sigue aplicándose en memoria aunque el almacenamiento falle.
  }
}

export function saveThemeMode(mode: ThemeMode): void {
  try {
    localStorage.setItem(THEME_MODE_STORAGE_KEY, mode);
  } catch {
    // El tema sigue aplicándose en memoria aunque el almacenamiento falle.
  }
}

export function getSystemMode(): EffectiveMode {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return "dark";
  }
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export function resolveEffectiveMode(mode: ThemeMode): EffectiveMode {
  return mode === "system" ? getSystemMode() : mode;
}

export function applyThemeToDocument(family: ThemeFamily, mode: ThemeMode): EffectiveMode {
  const effective = resolveEffectiveMode(mode);
  const root = document.documentElement;
  root.dataset.themeFamily = family;
  root.dataset.theme = effective;

  const meta = document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
  if (meta) {
    meta.content = mode === "system" ? "light dark" : effective;
  }
  return effective;
}
