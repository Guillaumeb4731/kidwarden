// Mise en forme des textes affichés.

export const count = (n: number) => n.toLocaleString("fr-FR");

/// « il y a 3 h » à partir d'une date en secondes depuis 1970.
export function ago(t: number | null | undefined): string {
  if (t == null) return "jamais";
  const s = Math.max(0, Date.now() / 1000 - t);
  if (s < 120) return "à l'instant";
  if (s < 7200) return `il y a ${Math.round(s / 60)} min`;
  if (s < 172800) return `il y a ${Math.round(s / 3600)} h`;
  return `il y a ${Math.round(s / 86400)} jours`;
}
