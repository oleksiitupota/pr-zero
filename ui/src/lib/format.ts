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

export function formatElapsed(since: number | null, now: number): string {
  if (since === null) {
    return '';
  }
  const minutes = Math.max(0, Math.floor((now - since) / MINUTE_MS));
  const hours = Math.floor(minutes / 60);
  const rest = `${minutes % 60} ${t('unitMinutes')}`;
  return hours > 0 ? `${hours} ${t('unitHours')} ${rest}` : rest;
}

export function shortSha(sha: string): string {
  return sha.slice(0, 7);
}
