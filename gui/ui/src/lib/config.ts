// Mise en forme de la configuration. Fonctions pures : ni écran, ni démon.

import { DAYS } from "./constants.ts";
import type { Config, DayLimits, UserConfig } from "./types.ts";

export function emptyUser(): UserConfig {
  return {
    privileged: false,
    time_limits: false,
    schedule: Object.fromEntries(DAYS.map(([d]) => [d, {}])) as UserConfig["schedule"],
  };
}

/// Forme unique d'un compte : « pas de clé » et « liste vide » deviennent identiques.
function normUser(u: UserConfig): UserConfig {
  const { schedule } = emptyUser();
  for (const [d] of DAYS) {
    const day = u.schedule[d];
    const out: DayLimits = {};
    if (day.minutes !== undefined) out.minutes = day.minutes;
    if (day.web_minutes !== undefined) out.web_minutes = day.web_minutes;
    if (day.hours?.length) out.hours = day.hours;
    schedule[d] = out;
  }
  return { privileged: !!u.privileged, time_limits: !!u.time_limits, schedule };
}

const EMPTY = JSON.stringify(emptyUser());
const isEmpty = (u: UserConfig) => JSON.stringify(normUser(u)) === EMPTY;

/// Retire les comptes sans aucun réglage, pour ne pas les écrire dans le fichier.
export function pruned(config: Config): Config {
  const users = Object.entries(config.users).filter(([, u]) => !isEmpty(u));
  return { ...config, users: Object.fromEntries(users) };
}

/// Deux configurations ont-elles le même sens ?
export function sameConfig(a: Config, b: Config): boolean {
  const norm = (c: Config) => {
    const users = Object.entries(pruned(c).users).map(([n, u]) => [n, normUser(u)]);
    return JSON.stringify({ ...c, users: Object.fromEntries(users) });
  };
  return norm(a) === norm(b);
}
