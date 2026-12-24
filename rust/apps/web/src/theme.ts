export type ThemeConcept = 'obsidian' | 'quartz' | 'copper';
export type ThemeMode = 'dark' | 'light';

const CONCEPT_KEY = 'kaal.theme.concept';
const MODE_KEY = 'kaal.theme.mode';

export const THEME_CONCEPTS: { id: ThemeConcept; name: string; swatch: string; desc: string }[] = [
  {
    id: 'obsidian',
    name: 'Nocturne',
    swatch: '#7c8cff',
    desc: 'Monochrome zinc surfaces, crisp white CTA, periwinkle presence orb',
  },
  {
    id: 'quartz',
    name: 'Nocturne Sky',
    swatch: '#38bdf8',
    desc: 'Monochrome zinc surfaces with a cool sky and teal presence orb',
  },
  {
    id: 'copper',
    name: 'Nocturne Warm',
    swatch: '#e5a95e',
    desc: 'Deep carbon surfaces with a restrained warm amber presence orb',
  },
];

export function loadThemeConcept(): ThemeConcept {
  try {
    const raw = localStorage.getItem(CONCEPT_KEY);
    if (raw === 'obsidian' || raw === 'quartz' || raw === 'copper') return raw;
  } catch {
    /* ignore storage failures */
  }
  return 'obsidian';
}

export function loadThemeMode(fallback?: string): ThemeMode {
  try {
    const raw = localStorage.getItem(MODE_KEY);
    if (raw === 'dark' || raw === 'light') return raw;
  } catch {
    /* ignore storage failures */
  }
  return fallback === 'light' ? 'light' : 'dark';
}

export function applyTheme(concept: ThemeConcept, mode: ThemeMode): void {
  document.documentElement.dataset.theme = concept;
  document.documentElement.dataset.mode = mode;
  document.documentElement.style.colorScheme = mode;
  try {
    localStorage.setItem(CONCEPT_KEY, concept);
    localStorage.setItem(MODE_KEY, mode);
  } catch {
    /* ignore storage failures */
  }
}
