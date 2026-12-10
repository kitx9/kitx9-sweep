import { currentLang, t } from '../../i18n';

/** "today at 10:42", "yesterday at 10:42", else the date. Local time. */
export function scanWhen(timestampMs: number, nowMs: number = Date.now()): string {
  const then = new Date(timestampMs);
  const now = new Date(nowMs);
  const day = (d: Date) => Date.UTC(d.getFullYear(), d.getMonth(), d.getDate());
  const days = Math.round((day(now) - day(then)) / 86_400_000);
  const time = new Intl.DateTimeFormat(currentLang.value, {
    hour: '2-digit',
    minute: '2-digit',
    hourCycle: 'h23',
  }).format(then);
  if (days <= 0) return t('smartScan.when.today', { time });
  if (days === 1) return t('smartScan.when.yesterday', { time });
  const date = new Intl.DateTimeFormat(currentLang.value, {
    day: 'numeric',
    month: 'short',
    ...(then.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }),
  }).format(then);
  return t('smartScan.when.date', { date });
}
