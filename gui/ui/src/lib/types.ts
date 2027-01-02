// Forme des données échangées avec le démon kidwardend.
// À garder en accord avec les structures Rust de rust/core/src.

import type { Text } from "./i18n.ts";

// ---------- configuration (core/src/config.rs) ----------

export type Day = "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday";
export type Engine = "google" | "youtube" | "bing" | "duckduckgo" | "qwant" | "brave" | "ecosia" | "lilo";
export type FilterMode = "blacklist" | "whitelist";

/// Limites d'un jour ; une clé absente = sans limite. (core/src/schedule.rs)
export interface DayLimits {
  minutes?: number;
  web_minutes?: number;
  hours?: string[]; // « 08:00-12:00 »
}

export interface UserConfig {
  privileged?: boolean; // vrai = non filtré ; absent = selon le profil et les droits
  profile?: string; // absent = profil par défaut
  time_limits: boolean;
  schedule: Record<Day, DayLimits>;
}

/// Profil de filtrage.
export interface Profile {
  name?: string; // absent : profil fourni, nom traduit (m.profiles.names)
  mode: FilterMode;
  blacklist: string[];
  whitelist: string[];
  blocked_domains: string[];
  allowed_domains: string[];
  strict_whitelist: boolean;
  allowed_addresses: string[];
  blocked_addresses: string[];
  safesearch: Record<Engine, boolean>;
}

export interface Config {
  version: number;
  filtering: { enabled: boolean; default_profile: string };
  profiles: Record<string, Profile>;
  time_limits: { enabled: boolean; uncounted_addresses: string[] };
  updates: { auto: boolean; interval_days: number };
  dns: { servers: string[]; log: boolean }; // pas réglable dans l'interface, renvoyé tel quel
  browsers: { block_doh: boolean };
  users: Record<string, UserConfig>;
}

// ---------- état du démon (core/src/protocol.rs et lists.rs ; dates en secondes depuis 1970) ----------

export interface Dns {
  wanted: boolean;
  reason: Text | null;
  service: string | null;
  responding: boolean;
  listen: string[];
  applied: number | null;
  blocked: number;
  allowed: number;
  missing: string[];
  last_error: Text | null;
  /// Un résolveur par profil en usage ; en route quand un de ses comptes a une session.
  profiles: { profile: string; wanted: boolean; responding: boolean; blocked: number; allowed: number }[];
}

export interface Firewall {
  managed: boolean;
  active: boolean;
  filtered_users: string[];
  blocked_ipv4: number;
  blocked_ipv6: number;
  strict: boolean;
  applied: number | null;
  last_error: Text | null;
  warnings: Text[];
}

export interface Browsers {
  managed: boolean;
  wanted: boolean;
  ca_fingerprint: string | null;
  ca_trusted: boolean;
  doh_blocked: boolean;
  policies: string[];
  applied: number | null;
  last_error: Text | null;
  warnings: Text[];
}

/// Redirections de Brave Search, Qwant et Lilo.
export interface SafeSearchStatus {
  wanted: boolean;
  running: boolean;
  engines: string[];
  listen: string[];
  last_error: Text | null;
}

export interface Lists {
  running: boolean;
  step: Text | null;
  last_check: number | null;
  last_attempt: number | null;
  last_error: Text | null;
  warnings: Text[];
  built: number | null;
  categories: number;
}

/// Utilisation du jour d'un compte.
export interface UserTime {
  name: string;
  uid: number;
  session: boolean;
  allowed: boolean;
  minutes: number;
  max_minutes: number | null;
  web_minutes: number;
  max_web_minutes: number | null;
  remaining: number | null;
  locked: boolean;
  web_blocked: boolean;
}

export interface Status {
  daemon_version: string;
  config_path: string;
  revision: number;
  filtering_enabled: boolean;
  mode: FilterMode;
  time_limits_enabled: boolean;
  config_error: Text | null;
  uptime_secs: number;
  lists: Lists;
  dns: Dns;
  firewall: Firewall;
  browsers: Browsers;
  safesearch: SafeSearchStatus;
  hours: { enabled: boolean; users: UserTime[]; last_error: Text | null };
}

export interface Category {
  name: string;
  description: Text;
  blacklist: boolean;
  whitelist: boolean;
  default_selected: boolean;
  available: boolean;
  entries: number;
}

export interface SystemUser {
  name: string;
  uid: number;
  admin: boolean;
}

// ---------- messages (core/src/protocol.rs) ----------

export interface DaemonError {
  type: "error";
  code: "auth_required" | "not_authorized" | "conflict" | "bad_request" | "internal";
  message: Text;
}

/// Requêtes sans paramètre et leur réponse normale.
interface SimpleReplies {
  hello: { type: "hello"; protocol: number; daemon_version: string; uid: number; authorized: boolean };
  authenticate: { type: "authorized" };
  status: { type: "status" } & Status;
  catalog: { type: "catalog"; categories: Category[]; profiles?: Record<string, Profile> };
  list_users: { type: "users"; users: SystemUser[] };
  get_config: { type: "config"; config: Config; revision: number };
  update_lists: { type: "lists" } & Lists;
}

interface SetConfig {
  op: "set_config";
  config: Config;
  revision: number;
}

type SaveReply = { type: "saved"; revision: number } | { type: "invalid"; issues: { path: string; message: Text }[] };

export type Request = { op: keyof SimpleReplies } | SetConfig;

/// Réponse attendue pour une requête R : TypeScript la déduit de « op ».
export type Reply<R extends Request> =
  | DaemonError
  | (R["op"] extends keyof SimpleReplies ? SimpleReplies[R["op"]] : SaveReply);

declare global {
  interface Window {
    __TAURI__: {
      core: {
        invoke(command: "request" | "lang", args?: { req: Request }): Promise<unknown>;
        /// Nom du fichier écrit, ou null si l'utilisateur a annulé.
        invoke(command: "export_config", args: { config: Config; name: string }): Promise<string | null>;
        invoke(command: "import_config"): Promise<{ file: string; config: Config } | null>;
        /// Ouvre la page d'aide « Protéger le démarrage » dans le navigateur.
        invoke(command: "open_boot_help"): Promise<null>;
      };
    };
  }
}
