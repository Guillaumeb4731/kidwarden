// Mise en forme des textes affichés.

import { m } from "./i18n.ts";

export const count = (n: number) => n.toLocaleString(m.locale);

/// « il y a 3 h » à partir d'une date en secondes depuis 1970.
export function ago(t: number | null | undefined): string {
  if (t == null) return m.ago.never;
  const s = Math.max(0, Date.now() / 1000 - t);
  if (s < 120) return m.ago.now;
  if (s < 7200) return m.ago.minutes(Math.round(s / 60));
  if (s < 172800) return m.ago.hours(Math.round(s / 3600));
  return m.ago.days(Math.round(s / 86400));
}
