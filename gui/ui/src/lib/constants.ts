// Données fixes de l'interface.

import type { Day, Engine } from "./types.ts";

export const DAYS: Day[] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

/// Profils fournis, du plus jeune au plus grand.
export const SHIPPED = ["enfant", "collegien", "ado"];
/// Profils au plus (core/src/config.rs).
export const MAX_PROFILES = 16;

// [clé, nom]. Brave Search, Qwant et Lilo passent par la page de redirection du
// démon (daemon/src/safesearch.rs), les autres par le DNS seul. L'effet de
// chacun est dans les textes (m.search.engines).
export const ENGINES: [key: Engine, name: string][] = [
  ["google", "Google"],
  ["youtube", "YouTube"],
  ["bing", "Bing"],
  ["duckduckgo", "DuckDuckGo"],
  ["qwant", "Qwant"],
  ["brave", "Brave Search"],
  ["ecosia", "Ecosia"],
  ["lilo", "Lilo"],
];
