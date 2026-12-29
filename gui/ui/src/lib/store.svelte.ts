// État partagé et échanges avec le démon kidwardend (commande Tauri « request »).
// Les modifications restent dans S.config jusqu'à « Enregistrer » ; le démon vérifie tout.

import { emptyUser, pruned, sameConfig } from "./config.ts";
import type { Category, Config, DaemonError, Reply, Request, Status, SystemUser, UserConfig } from "./types.ts";

interface State {
  gate: { message: string; retry: boolean } | null; // null = application affichée
  status: Status;
  catalog: Category[];
  users: SystemUser[];
  config: Config; // brouillon
  saved: Config;  // dernière version lue chez le démon
  revision: number;
  drafts: Record<string, { text: string; error?: string }>; // textes en cours de saisie, par identifiant
  issues: string[]; // refus du démon à l'enregistrement
  conflict: boolean;
  saving: boolean;
  toast: { text: string; error: boolean } | null;
  catSearch: string;
  selectedUser: string;
}

export const S: State = $state({
  gate: { message: "Connexion au démon…", retry: false },
  catalog: [],
  users: [],
  // remplis par loadAll() avant que la moindre page ne s'affiche
  status: null as unknown as Status,
  config: null as unknown as Config,
  saved: null as unknown as Config,
  revision: 0,
  drafts: {},
  issues: [],
  conflict: false,
  saving: false,
  toast: null,
  catSearch: "",
  selectedUser: "",
});

export const isDirty = () => !sameConfig(S.config, S.saved);
export const hasErrors = () => Object.values(S.drafts).some((d) => d.error);

// ---------- démon ----------

function call<const R extends Request>(req: R) {
  return window.__TAURI__.core.invoke("request", { req }) as Promise<Reply<R>>;
}

/// Requête qui ne lève pas d'exception : une coupure renvoie à l'écran d'accueil.
async function callSafe<const R extends Request>(req: R): Promise<Reply<R>> {
  try {
    const r = await call(req);
    if (r.type === "error" && r.code === "auth_required") start();
    return r;
  } catch (e) {
    gate(`${e}`, true);
    return { type: "error", code: "internal", message: `${e}` };
  }
}

function gate(message: string, retry = false) {
  S.gate = { message, retry };
}

// ---------- démarrage ----------

let starting = false;

export async function start() {
  if (starting) return; // plusieurs requêtes peuvent perdre l'autorisation en même temps
  starting = true;
  try {
    await connect();
  } finally {
    starting = false;
  }
}

async function connect(): Promise<void> {
  gate("Connexion au démon…");
  let hello: Reply<{ op: "hello" }>;
  try {
    hello = await call({ op: "hello" });
  } catch (e) {
    return gate(`Le démon kidwardend ne répond pas.\n${e}\n\nVérifiez qu'il tourne : systemctl status kidwardend`, true);
  }
  if (hello.type === "error") return gate(hello.message, true);
  if (!hello.authorized) {
    gate("Authentification d'un administrateur…\nSaisissez votre mot de passe dans la fenêtre qui s'ouvre.");
    let r: Reply<{ op: "authenticate" }>;
    try {
      r = await call({ op: "authenticate" });
    } catch (e) {
      return gate(`${e}`, true);
    }
    if (r.type !== "authorized") {
      return gate(`${r.message || "Autorisation refusée."}\n\nSeul un administrateur de cette machine peut régler le contrôle parental.`, true);
    }
  }
  if (await loadAll()) S.gate = null;
}

export async function loadAll(): Promise<boolean> {
  const [status, catalog, users, config] = await Promise.all([
    callSafe({ op: "status" }),
    callSafe({ op: "catalog" }),
    callSafe({ op: "list_users" }),
    callSafe({ op: "get_config" }),
  ]);
  // un test par réponse : TypeScript sait ensuite que chacune est valable
  if (status.type === "error") return refused(status);
  if (catalog.type === "error") return refused(catalog);
  if (users.type === "error") return refused(users);
  if (config.type === "error") return refused(config);
  S.status = status;
  S.catalog = catalog.categories;
  S.users = users.users;
  setConfig(config.config, config.revision);
  return true;
}

function refused(r: DaemonError): false {
  gate(r.message, true);
  return false;
}

// ---------- brouillon ----------

function setConfig(config: Config, revision: number) {
  // $state.snapshot : copie simple (structuredClone refuse les objets $state)
  S.saved = $state.snapshot(config);
  S.config = $state.snapshot(config);
  S.revision = revision;
  S.drafts = {};
  S.issues = [];
  S.conflict = false;
}

/// Réglages d'un compte, créés au besoin. À n'appeler que pour modifier.
export function userOf(name: string): UserConfig {
  if (!S.config.users[name]) S.config.users[name] = emptyUser();
  return S.config.users[name]; // relu : c'est la version suivie par Svelte
}

/// Oublie les textes en cours de saisie dont l'identifiant commence par prefix.
export function dropDrafts(prefix: string, except?: string) {
  for (const id of Object.keys(S.drafts)) {
    if (id.startsWith(prefix) && !(except && id.startsWith(except))) delete S.drafts[id];
  }
}

export const discard = () => setConfig(S.saved, S.revision);

export async function save() {
  S.saving = true;
  S.issues = [];
  S.conflict = false;
  const config = pruned($state.snapshot(S.config));
  const r = await callSafe({ op: "set_config", config, revision: S.revision });
  S.saving = false;
  if (r.type === "saved") {
    const fresh = await callSafe({ op: "get_config" });
    if (fresh.type === "config") setConfig(fresh.config, fresh.revision);
    await refreshStatus();
    toast("Configuration enregistrée");
  } else if (r.type === "invalid") {
    S.issues = r.issues.map((i) => `${i.path} : ${i.message}`);
  } else if (r.code === "conflict") {
    S.issues = ["La configuration a été modifiée ailleurs depuis son ouverture."];
    S.conflict = true;
  } else {
    S.issues = [r.message];
  }
}

// ---------- état du démon et listes ----------

/// Relit l'état ; si une mise à jour des listes vient de finir, recharge le catalogue.
export async function refreshStatus() {
  const st = await callSafe({ op: "status" });
  if (st.type !== "status") return;
  const finished = S.status.lists.running && !st.lists.running;
  S.status = st;
  if (!finished) return;
  const cat = await callSafe({ op: "catalog" });
  if (cat.type === "catalog") S.catalog = cat.categories;
  const failed = !!st.lists.last_error;
  toast(failed ? "Échec de la mise à jour des listes" : "Listes à jour", failed);
}

export async function updateLists() {
  const r = await callSafe({ op: "update_lists" });
  if (r.type === "lists") S.status.lists = r;
  else if (r.type === "error") toast(r.message, true);
}

// ---------- message bref ----------

let toastTimer: ReturnType<typeof setTimeout> | undefined;
function toast(text: string, error = false) {
  S.toast = { text, error };
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (S.toast = null), error ? 6000 : 2500);
}
