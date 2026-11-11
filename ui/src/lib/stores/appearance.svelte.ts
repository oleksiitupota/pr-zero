/** How the window looks on this device; a convenience, so it lives in the webview's storage. */
export type Theme = 'system' | 'light' | 'dark';
type Saved = { theme: Theme; compact: boolean };

const STORAGE_KEY = 'pr-zero.appearance';
const DEFAULTS: Saved = { theme: 'system', compact: false };

function read(): Saved {
  try {
    const raw: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? 'null');
    if (raw && typeof raw === 'object') {
      const saved = raw as Partial<Saved>;
      return {
        theme: saved.theme === 'light' || saved.theme === 'dark' ? saved.theme : 'system',
        compact: saved.compact === true,
      };
    }
  } catch {
    // Unreadable storage: the defaults apply.
  }
  return DEFAULTS;
}

class AppearanceStore {
  theme = $state<Theme>(DEFAULTS.theme);
  compact = $state(DEFAULTS.compact);

  constructor() {
    const saved = read();
    this.theme = saved.theme;
    this.compact = saved.compact;
    this.apply();
  }

  set(next: Partial<Saved>) {
    this.theme = next.theme ?? this.theme;
    this.compact = next.compact ?? this.compact;
    this.apply();
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({ theme: this.theme, compact: this.compact }));
    } catch {
      // Not remembered, but applied for this window.
    }
  }

  private apply() {
    const root = document.documentElement;
    if (this.theme === 'system') {
      delete root.dataset.theme;
    } else {
      root.dataset.theme = this.theme;
    }
  }
}

export const appearance = new AppearanceStore();
