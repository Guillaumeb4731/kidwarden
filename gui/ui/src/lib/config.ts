// Mise en forme de la configuration. Fonctions pures : ni écran, ni démon.

import { DAYS, SHIPPED } from "./constants.ts";
import { m } from "./i18n.ts";
import type { Category, Config, DayLimits, Profile, SystemUser, UserConfig } from "./types.ts";

export function emptyUser(): UserConfig {
  return {
    time_limits: false,
    schedule: Object.fromEntries(DAYS.map((d) => [d, {}])) as UserConfig["schedule"],
  };
}

/// Forme unique d'un compte : « pas de clé » et « liste vide » deviennent identiques.
function normUser(u: UserConfig): UserConfig {
  const { schedule } = emptyUser();
  for (const d of DAYS) {
    const day = u.schedule[d];
    const out: DayLimits = {};
    if (day.minutes !== undefined) out.minutes = day.minutes;
    if (day.web_minutes !== undefined) out.web_minutes = day.web_minutes;
    if (day.hours?.length) out.hours = day.hours;
    schedule[d] = out;
  }
  const out: UserConfig = { time_limits: !!u.time_limits, schedule };
  if (u.privileged !== undefined) out.privileged = u.privileged;
  if (u.profile !== undefined) out.profile = u.profile;
  return out;
}

/// Compte non filtré ? Sans réglage ni profil, un administrateur l'est
/// (core/src/config.rs, is_privileged).
export const isPrivileged = (config: Config, name: string, admin: boolean): boolean =>
  config.users[name]?.privileged ?? (admin && config.users[name]?.profile === undefined);

/// Profil d'un compte, ou null s'il n'est pas filtré.
export const profileOf = (config: Config, name: string, admin: boolean): string | null =>
  isPrivileged(config, name, admin) ? null : config.users[name]?.profile ?? config.filtering.default_profile;

/// Comptes de la machine filtrés par un profil.
export const accountsOf = (config: Config, users: SystemUser[], id: string): string[] =>
  users.filter((u) => profileOf(config, u.name, u.admin) === id).map((u) => u.name);

export const profileName = (config: Config, id: string): string =>
  config.profiles[id]?.name || m.profiles.names[id] || id;

/// Les profils fournis d'abord, du plus petit au plus grand, puis les autres par nom.
export function profileIds(config: Config): string[] {
  const rank = (id: string) => (SHIPPED.indexOf(id) + SHIPPED.length + 1) % (SHIPPED.length + 1);
  return Object.keys(config.profiles).sort((a, b) =>
    rank(a) - rank(b) || profileName(config, a).localeCompare(profileName(config, b)));
}

/// Identifiant libre tiré d'un nom : il sert aussi de nom de dossier et de service.
export function freeId(name: string, taken: string[]): string {
  const base = name.normalize("NFD").toLowerCase().replace(/[\u0300-\u036f]/g, "")
    .replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "").slice(0, 28) || "profil";
  let id = base;
  for (let n = 2; taken.includes(id); n++) id = `${base}_${n}`;
  return id;
}

/// Le filtrage est activé, mais tous les comptes de la machine y échappent.
export const nobodyFiltered = (config: Config, users: SystemUser[]): boolean =>
  config.filtering.enabled && users.every((u) => isPrivileged(config, u.name, u.admin));

const EMPTY = JSON.stringify(emptyUser());
const isEmpty = (u: UserConfig) => JSON.stringify(normUser(u)) === EMPTY;

/// Retire les comptes sans aucun réglage, pour ne pas les écrire dans le fichier.
export function pruned(config: Config): Config {
  const users = Object.entries(config.users).filter(([, u]) => !isEmpty(u));
  return { ...config, users: Object.fromEntries(users) };
}

/// Réglages venus d'un autre ordinateur, sans les comptes ni les catégories qui n'existent
/// pas ici : le démon refuserait tout le fichier. Ceux de `current` restent acceptés
/// (daemon/src/server.rs, check).
export function adapted(config: Config, current: Config, users: SystemUser[], catalog: Category[]) {
  const known = new Set([...users.map((u) => u.name), ...Object.keys(current.users)]);
  const missing = Object.keys(config.users).filter((n) => !known.has(n));
  const unknown = new Set<string>();
  const here = Object.values(current.profiles);
  const keep = (p: Profile, list: "blacklist" | "whitelist") => {
    const ok = new Set([...catalog.filter((c) => c[list]).map((c) => c.name), ...here.flatMap((q) => q[list])]);
    return p[list].filter((c) => ok.has(c) || !unknown.add(c));
  };
  const profiles = Object.entries(config.profiles).map(([id, p]) =>
    [id, { ...p, blacklist: keep(p, "blacklist"), whitelist: keep(p, "whitelist") }]);
  return {
    config: {
      ...config,
      profiles: Object.fromEntries(profiles),
      users: Object.fromEntries(Object.entries(config.users).filter(([n]) => known.has(n))),
    },
    users: missing,
    categories: [...unknown],
  };
}

/// Deux configurations ont-elles le même sens ?
export function sameConfig(a: Config, b: Config): boolean {
  const norm = (c: Config) => {
    const users = Object.entries(pruned(c).users).map(([n, u]) => [n, normUser(u)]);
    return JSON.stringify({ ...c, users: Object.fromEntries(users) });
  };
  return norm(a) === norm(b);
}
