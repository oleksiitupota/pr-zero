import type { PrStage, Turn } from '../types';

/** Which rows the overview tabs show; a convenience of this device, so it lives in the webview's storage. */
type Saved = { stages: Record<PrStage, boolean>; turns: Record<Turn, boolean>; oldestFirst: boolean };

const STORAGE_KEY = 'pr-zero.inbox-filter';
const DEFAULTS: Saved = {
  stages: { open: true, draft: false, merged: false, closed: false },
  turns: { mine: true, others: true, approved: true },
  oldestFirst: false,
};

/** Keeps the saved switches that are booleans; anything else falls back to its default. */
function merged<Key extends string>(defaults: Record<Key, boolean>, saved: unknown): Record<Key, boolean> {
  const result = { ...defaults };
  if (saved && typeof saved === 'object') {
    for (const key of Object.keys(defaults) as Key[]) {
      const value: unknown = (saved as Record<string, unknown>)[key];
      if (typeof value === 'boolean') {
        result[key] = value;
      }
    }
  }
  return result;
}

function read(): Saved {
  try {
    const raw: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? 'null');
    if (raw && typeof raw === 'object') {
      const saved = raw as Partial<Record<keyof Saved, unknown>>;
      return {
        stages: merged(DEFAULTS.stages, saved.stages),
        turns: merged(DEFAULTS.turns, saved.turns),
        oldestFirst: saved.oldestFirst === true,
      };
    }
  } catch {
    // Unreadable storage: the defaults apply.
  }
  return { stages: { ...DEFAULTS.stages }, turns: { ...DEFAULTS.turns }, oldestFirst: DEFAULTS.oldestFirst };
}

class InboxFilterStore {
  stages = $state<Record<PrStage, boolean>>({ ...DEFAULTS.stages });
  turns = $state<Record<Turn, boolean>>({ ...DEFAULTS.turns });
  /** The rows that have waited longest lead, on every tab. */
  oldestFirst = $state(DEFAULTS.oldestFirst);

  constructor() {
    const saved = read();
    this.stages = saved.stages;
    this.turns = saved.turns;
    this.oldestFirst = saved.oldestFirst;
  }

  setOldestFirst(value: boolean) {
    this.oldestFirst = value;
    this.save();
  }

  toggleStage(stage: PrStage) {
    this.stages[stage] = !this.stages[stage];
    this.save();
  }

  toggleTurn(turn: Turn) {
    this.turns[turn] = !this.turns[turn];
    this.save();
  }

  private save() {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({ stages: this.stages, turns: this.turns, oldestFirst: this.oldestFirst }));
    } catch {
      // Not remembered, but applied for this window.
    }
  }
}

export const inboxFilter = new InboxFilterStore();
