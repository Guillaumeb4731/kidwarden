// Données fixes de l'interface.

import type { Day, Engine } from "./types.ts";

export const DAYS: [Day, string][] = [
  ["monday", "Lundi"], ["tuesday", "Mardi"], ["wednesday", "Mercredi"], ["thursday", "Jeudi"],
  ["friday", "Vendredi"], ["saturday", "Samedi"], ["sunday", "Dimanche"],
];

// [clé, nom, effet]. Brave Search, Qwant et Lilo passent par la page de
// redirection du démon (daemon/src/safesearch.rs), les autres par le DNS seul.
export const ENGINES: [key: Engine, name: string, hint: string][] = [
  ["google", "Google", "SafeSearch forcé"],
  ["youtube", "YouTube", "mode restreint"],
  ["bing", "Bing", "SafeSearch strict"],
  ["duckduckgo", "DuckDuckGo", "recherche sécurisée"],
  ["qwant", "Qwant", "redirigé vers Qwant Junior"],
  ["brave", "Brave Search", "recherche stricte imposée"],
  ["ecosia", "Ecosia", "recherche sécurisée"],
  ["lilo", "Lilo", "redirigé vers Qwant Junior"],
];
