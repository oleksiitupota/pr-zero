/** The language of the window on this device; a convenience like the theme, kept in the webview's storage. */
import { en, type Messages } from './en';

export type LocaleCode = 'en' | 'uk' | 'es' | 'pt' | 'fr' | 'de' | 'it' | 'pl' | 'nl' | 'tr' | 'zh' | 'ja' | 'ko';
export type LocaleOption = { code: LocaleCode; name: string };
type LocaleModule = { messages: Messages };

/** Each language under its own name, so it can be found whatever the current one is. */
export const LOCALES: LocaleOption[] = [
  { code: 'en', name: 'English' },
  { code: 'uk', name: 'Українська' },
  { code: 'es', name: 'Español' },
  { code: 'pt', name: 'Português' },
  { code: 'fr', name: 'Français' },
  { code: 'de', name: 'Deutsch' },
  { code: 'it', name: 'Italiano' },
  { code: 'pl', name: 'Polski' },
  { code: 'nl', name: 'Nederlands' },
  { code: 'tr', name: 'Türkçe' },
  { code: 'zh', name: '简体中文' },
  { code: 'ja', name: '日本語' },
  { code: 'ko', name: '한국어' },
];

const STORAGE_KEY = 'pr-zero.locale';
// Only the chosen language is loaded; the others never reach memory.
const loaders = import.meta.glob<LocaleModule>('./locales/*.ts');

function known(code: string | null | undefined): LocaleCode | null {
  return LOCALES.find((option) => option.code === code)?.code ?? null;
}

function initial(): LocaleCode {
  let saved: string | null = null;
  try {
    saved = localStorage.getItem(STORAGE_KEY);
  } catch {
    // Unreadable storage: the system language applies.
  }
  return known(saved) ?? known(navigator.language.split('-')[0]) ?? 'en';
}

class LocaleStore {
  code = $state<LocaleCode>('en');
  messages = $state.raw<Messages>(en);

  constructor() {
    void this.load(initial());
  }

  /** Takes the value of a list entry; anything that is not a known language is ignored. */
  async set(choice: string) {
    const code = known(choice);
    if (!code) {
      return;
    }
    await this.load(code);
    try {
      localStorage.setItem(STORAGE_KEY, code);
    } catch {
      // Not remembered, but applied for this window.
    }
  }

  private async load(code: LocaleCode) {
    const loader = loaders[`./locales/${code}.ts`];
    // English is built in; a language whose file is missing falls back to it.
    const messages = code === 'en' || !loader ? en : (await loader()).messages;
    this.code = code;
    this.messages = messages;
    document.documentElement.lang = code;
  }
}

export const locale = new LocaleStore();
