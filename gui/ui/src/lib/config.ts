// Mise en forme de la configuration. Fonctions pures : ni écran, ni démon.

import { DAYS } from "./constants.ts";
import type { Category, Config, DayLimits, SystemUser, UserConfig } from "./types.ts";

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
  return out;
}

/// Compte non filtré ? Sans réglage, un administrateur l'est (core/src/config.rs, is_privileged).
export const isPrivileged = (config: Config, name: string, admin: boolean): boolean =>
  config.users[name]?.privileged ?? admin;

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
  const keep = (list: "blacklist" | "whitelist") => {
    const ok = new Set([...catalog.filter((c) => c[list]).map((c) => c.name), ...current.filtering[list]]);
    return config.filtering[list].filter((c) => ok.has(c) || !unknown.add(c));
  };
  const filtering = { ...config.filtering, blacklist: keep("blacklist"), whitelist: keep("whitelist") };
  return {
    config: {
      ...config,
      filtering,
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
