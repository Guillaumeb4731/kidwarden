// Lecture des champs saisis. Chaque fonction reçoit le texte et renvoie
// { value } s'il est correct, ou { error } avec un message. Le démon revérifie tout.

import { m } from "./i18n.ts";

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
    : { error: m.parse.integer(min, max) };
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
    : { error: m.parse.ranges };
}

/// Un domaine par ligne ; triés, sans doublon.
export function domains(text: string): Parsed<string[]> {
  const lines = text.split(/\s+/).map((l) => l.toLowerCase().replace(/\.$/, "")).filter(Boolean);
  const bad = lines.filter((l) => !DOMAIN_RE.test(l));
  return bad.length
    ? { error: m.parse.domains(bad) }
    : { value: [...new Set(lines)].sort() };
}

const IPV4_RE = /^(?:(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(?:\.(?!$)|$)){4}$/;

/// Une adresse IP, seule ou avec la longueur d'un réseau. IPv6 : forme vérifiée en gros,
/// le démon fait le reste.
function isAddress(text: string): boolean {
  const [addr, len, more] = text.split("/");
  const v4 = IPV4_RE.test(addr);
  const v6 = !v4 && /^[0-9a-f:.]{2,45}$/.test(addr) && addr.split(":").length > 2;
  return (v4 || v6) && more === undefined
    && (len === undefined || (/^\d{1,3}$/.test(len) && +len >= 1 && +len <= (v4 ? 32 : 128)));
}

/// Une adresse ou un réseau par ligne ; triés, sans doublon.
export function addresses(text: string): Parsed<string[]> {
  const lines = text.split(/\s+/).map((l) => l.toLowerCase()).filter(Boolean);
  const bad = lines.filter((l) => !isAddress(l));
  return bad.length
    ? { error: m.parse.addresses(bad) }
    : { value: [...new Set(lines)].sort() };
}
