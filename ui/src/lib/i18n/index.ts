import type { MessageKey } from './en';
import { locale } from './locale.svelte';

export function t(key: MessageKey): string {
  return locale.messages[key];
}

const PLACEHOLDER = '{n}';
const SEPARATOR = ' | ';
// Where each plural category sits among three or more variants: one | few | many | other.
const POSITION: Record<Intl.LDMLPluralRule, number> = { one: 0, two: 1, few: 1, zero: 2, many: 2, other: 3 };

/** A phrase about a count: picks the plural variant of the language and puts the number in. */
export function tn(key: MessageKey, count: number, shown: string = String(count)): string {
  const variants = locale.messages[key].split(SEPARATOR);
  const category = new Intl.PluralRules(locale.code).select(count);
  // Two variants are singular and everything else; more follow the order above.
  const index = variants.length === 2 ? Number(category !== 'one') : POSITION[category];
  const variant = variants[Math.min(index, variants.length - 1)] ?? '';
  return variant.replace(PLACEHOLDER, shown);
}

/** A phrase with one value in it, such as a name. */
export function tv(key: MessageKey, value: string): string {
  return locale.messages[key].replace(PLACEHOLDER, value);
}
