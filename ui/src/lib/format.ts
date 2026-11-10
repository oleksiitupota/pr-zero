// Display formatting only.
import { t } from './i18n';

const MINUTE_MS = 60_000;

export function formatTime(timestamp: number | null): string {
  if (timestamp === null) {
    return '';
  }
  return new Date(timestamp).toLocaleString(undefined, {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

/** Just the time of day, for "updated at". */
export function formatClock(timestamp: number): string {
  return new Date(timestamp).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
}

export function formatElapsed(since: number | null, now: number): string {
  if (since === null) {
    return '';
  }
  const minutes = Math.max(0, Math.floor((now - since) / MINUTE_MS));
  const hours = Math.floor(minutes / 60);
  const rest = `${minutes % 60} ${t('unitMinutes')}`;
  return hours > 0 ? `${hours} ${t('unitHours')} ${rest}` : rest;
}

const HOUR_MS = 60 * MINUTE_MS;
const DAY_MS = 24 * HOUR_MS;

/** How long ago an ISO timestamp was, in the coarsest unit that fits. */
export function formatAge(iso: string, now: number): string {
  const elapsed = now - Date.parse(iso);
  if (Number.isNaN(elapsed) || elapsed < MINUTE_MS) {
    return t('ageNow');
  }
  if (elapsed < HOUR_MS) {
    return `${Math.floor(elapsed / MINUTE_MS)} ${t('ageMinutes')}`;
  }
  if (elapsed < DAY_MS) {
    return `${Math.floor(elapsed / HOUR_MS)} ${t('ageHours')}`;
  }
  return `${Math.floor(elapsed / DAY_MS)} ${t('ageDays')}`;
}

export function shortSha(sha: string): string {
  return sha.slice(0, 7);
}
