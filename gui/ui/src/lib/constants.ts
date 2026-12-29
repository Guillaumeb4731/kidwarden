// Données fixes de l'interface.

import type { Day, Engine } from "./types.ts";

export const DAYS: [Day, string][] = [
  ["monday", "Lundi"], ["tuesday", "Mardi"], ["wednesday", "Mercredi"], ["thursday", "Jeudi"],
  ["friday", "Vendredi"], ["saturday", "Samedi"], ["sunday", "Dimanche"],
];

// [clé, nom, effet, déjà appliqué par le démon ?]
// Le DNS seul ne peut pas forcer les moteurs à false (voir dns/render.rs du démon).
export const ENGINES: [key: Engine, name: string, hint: string, applied: boolean][] = [
  ["google", "Google", "SafeSearch forcé", true],
  ["youtube", "YouTube", "mode restreint", true],
  ["bing", "Bing", "SafeSearch strict", true],
  ["duckduckgo", "DuckDuckGo", "recherche sécurisée", true],
  ["qwant", "Qwant", "redirigé vers Qwant Junior", false],
  ["brave", "Brave Search", "recherche sécurisée", false],
  ["ecosia", "Ecosia", "recherche sécurisée", true],
  ["lilo", "Lilo", "redirigé vers Qwant Junior", false],
];
