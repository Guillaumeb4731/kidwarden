// Lecture des champs saisis. Chaque fonction reçoit le texte et renvoie
// { value } s'il est correct, ou { error } avec un message. Le démon revérifie tout.

/// Soit une valeur, soit une erreur, jamais les deux.
export type Parsed<T> = { value: T; error?: undefined } | { error: string };
export type Parser<T> = (text: string) => Parsed<T>;

const DOMAIN_RE = /^(?=.{1,253}$)(?:(?!-)[a-z0-9_-]{1,63}(?<!-)\.)+(?!-)[a-z0-9_-]{1,63}(?<!-)$/;
const RANGE_RE = /^([01]\d|2[0-3]):([0-5]\d)-([01]\d|2[0-3]):([0-5]\d)$/;

/// Nombre entier entre min et max.
export const integer = (min: number, max: number): Parser<number> => (text) => {
  const n = Number(text);
  return text.trim() !== "" && Number.isInteger(n) && n >= min && n <= max
    ? { value: n }
    : { error: `Nombre entier de ${min} à ${max}` };
};

/// Minutes par jour ; vide = sans limite (undefined).
export const minutes: Parser<number | undefined> = (text) => (text.trim() === "" ? { value: undefined } : integer(1, 1440)(text));

/// Plages « 08:00-12:00 14:00-20:00 », 4 au plus.
export function hours(text: string): Parsed<string[]> {
  const value = text.split(/[\s,;]+/).filter(Boolean);
  const valid = (range: string) => {
    const m = RANGE_RE.exec(range);
    return m !== null && +m[1] * 60 + +m[2] < +m[3] * 60 + +m[4];
  };
  return value.length <= 4 && value.every(valid)
    ? { value }
    : { error: "4 plages au plus, de la forme 08:00-12:00" };
}

/// Un domaine par ligne ; triés, sans doublon.
export function domains(text: string): Parsed<string[]> {
  const lines = text.split(/\s+/).map((l) => l.toLowerCase().replace(/\.$/, "")).filter(Boolean);
  const bad = lines.filter((l) => !DOMAIN_RE.test(l));
  const s = bad.length > 1 ? "s" : "";
  return bad.length
    ? { error: `Nom${s} invalide${s} : ${bad.join(", ")}` }
    : { value: [...new Set(lines)].sort() };
}
