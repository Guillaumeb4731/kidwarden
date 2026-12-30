//! kidwardenctl : administration de KidWarden en ligne de commande.
//!
//! Parle au démon kidwardend par son socket. Les opérations qui lisent ou
//! modifient la configuration demandent une autorisation polkit (mot de passe
//! d'un administrateur) ; root est autorisé d'office. Sans agent polkit dans la
//! session (connexion ssh par exemple), un agent texte `pkttyagent` est lancé.

use kidwarden_client::Client;
use kidwarden_core::config::{Config, Context, Mode};
use kidwarden_core::protocol::{ErrorCode, Request, Response};
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage : kidwardenctl [--socket CHEMIN] COMMANDE

Commandes :
  status                          état du démon et du filtrage
  categories                      catégories connues
  users                           comptes de la machine
  config show                     affiche la configuration (TOML)
  config check FICHIER            vérifie un fichier sans l'appliquer
  config apply FICHIER            vérifie puis applique un fichier
  config edit                     modifie la configuration dans $EDITOR
  filter on|off                   active ou suspend le filtrage
  mode blacklist|whitelist        mode de filtrage
  time-limits on|off              horaires et temps maximum
  lists                           état des listes de filtrage
  lists update                    met les listes à jour maintenant
  dns                             état du résolveur filtrant (dnscrypt-proxy)
  firewall                        état du pare-feu (nftables)
  browsers                        politiques des navigateurs et autorité locale
  safesearch                      redirections de Brave Search, Qwant et Lilo
  hours                           utilisation du jour des comptes qui ont des horaires
  version                         version de kidwardenctl";

type Res<T> = Result<T, String>;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("kidwardenctl : {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Res<()> {
    // SIGPIPE par défaut, comme tout outil Unix : `kidwardenctl categories | head`
    // s'arrête proprement au lieu de paniquer sur « Broken pipe ».
    // SAFETY: appel système sans effet sur la mémoire, au démarrage, avant tout thread.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut socket = PathBuf::from(kidwarden_core::DEFAULT_SOCKET);
    if args.first().map(String::as_str) == Some("--socket") {
        if args.len() < 2 {
            return Err("--socket : chemin manquant".into());
        }
        socket = args[1].clone().into();
        args.drain(..2);
    }
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["version" | "--version" | "-v"] => {
            println!("kidwardenctl {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        [] | ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        ["config", "check", file] if !socket.exists() => check_local(file),
        _ => {
            let mut s = Session::open(&socket).await?;
            s.command(&words).await
        }
    }
}

/// Vérification sans démon : syntaxe et catégories, pas l'existence des comptes.
fn check_local(file: &str) -> Res<()> {
    let mut config = read_file(file)?;
    config.normalize();
    report(
        config
            .validate(&Context::from_catalog())
            .iter()
            .map(|i| i.to_string())
            .collect(),
    )?;
    println!("{file} : configuration valable (comptes non vérifiés : démon absent)");
    Ok(())
}

fn read_file(file: &str) -> Res<Config> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file} : {e}"))?;
    Config::from_toml(&text).map_err(|e| format!("{file} : {e}"))
}

fn report(problems: Vec<String>) -> Res<()> {
    if problems.is_empty() {
        return Ok(());
    }
    for p in &problems {
        eprintln!("  - {p}");
    }
    Err(format!(
        "{} problème(s) dans la configuration",
        problems.len()
    ))
}

struct Session {
    client: Client,
    authorized: bool,
}

impl Session {
    async fn open(socket: &PathBuf) -> Res<Self> {
        let (client, hello) = Client::connect(socket).await.map_err(|e| e.to_string())?;
        let authorized = matches!(
            hello,
            Response::Hello {
                authorized: true,
                ..
            }
        );
        Ok(Self { client, authorized })
    }

    async fn call(&mut self, req: Request) -> Res<Response> {
        if req.needs_authorization() && !self.authorized {
            self.authenticate().await?;
        }
        match self.client.call(&req).await.map_err(|e| e.to_string())? {
            Response::Error { code, message } => Err(match code {
                ErrorCode::Conflict => format!("{message} (relancez la commande)"),
                _ => message,
            }),
            Response::Invalid { issues } => {
                Err(report(issues.iter().map(|i| i.to_string()).collect())
                    .err()
                    .unwrap_or_else(|| "configuration refusée".into()))
            }
            r => Ok(r),
        }
    }

    async fn authenticate(&mut self) -> Res<()> {
        // agent texte de secours, pour la durée de la demande seulement
        let agent = if std::io::stdin().is_terminal() {
            tokio::process::Command::new("pkttyagent")
                .args(["--process", &std::process::id().to_string(), "--fallback"])
                .kill_on_drop(true)
                .spawn()
                .ok()
        } else {
            None
        };
        if agent.is_some() {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        let r = self
            .client
            .call(&Request::Authenticate)
            .await
            .map_err(|e| e.to_string())?;
        drop(agent);
        match r {
            Response::Authorized => {
                self.authorized = true;
                Ok(())
            }
            Response::Error { message, .. } => Err(message),
            other => Err(format!("réponse inattendue : {other:?}")),
        }
    }

    async fn get(&mut self) -> Res<(Config, u64)> {
        match self.call(Request::GetConfig).await? {
            Response::Config { config, revision } => Ok((config, revision)),
            other => Err(format!("réponse inattendue : {other:?}")),
        }
    }

    async fn set(&mut self, config: Config, revision: u64) -> Res<()> {
        match self.call(Request::SetConfig { config, revision }).await? {
            Response::Saved { revision } => {
                println!("configuration enregistrée (révision {revision})");
                Ok(())
            }
            other => Err(format!("réponse inattendue : {other:?}")),
        }
    }

    /// Lit, modifie, renvoie.
    async fn modify(&mut self, f: impl FnOnce(&mut Config)) -> Res<()> {
        let (mut config, revision) = self.get().await?;
        f(&mut config);
        self.set(config, revision).await
    }

    async fn command(&mut self, words: &[&str]) -> Res<()> {
        match words {
            ["status"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err("réponse inattendue".into());
                };
                let on = |b| if b { "activé" } else { "désactivé" };
                println!(
                    "démon            kidwardend {} (depuis {} s)",
                    s.daemon_version, s.uptime_secs
                );
                println!(
                    "configuration    {} (révision {})",
                    s.config_path, s.revision
                );
                println!("filtrage         {}", on(s.filtering_enabled));
                println!("mode             {}", mode_name(s.mode));
                println!("horaires         {}", on(s.time_limits_enabled));
                println!("résolveur        {}", dns_summary(&s.dns));
                println!("pare-feu         {}", firewall_summary(&s.firewall));
                println!("navigateurs      {}", browsers_summary(&s.browsers));
                println!("redirections     {}", safesearch_summary(&s.safesearch));
                for w in &s.firewall.warnings {
                    println!("ATTENTION        {w}");
                }
                if let Some(e) = s.config_error {
                    println!(
                        "ATTENTION        fichier invalide, version précédente utilisée : {e}"
                    );
                }
                Ok(())
            }
            ["categories"] => {
                let Response::Catalog { categories } = self.call(Request::Catalog).await? else {
                    return Err("réponse inattendue".into());
                };
                for c in categories {
                    let kind = match (c.blacklist, c.whitelist) {
                        (true, true) => "les deux",
                        (false, true) => "blanche ",
                        _ => "noire   ",
                    };
                    println!("{:<22} {kind}  {}", c.name, c.description_fr);
                }
                Ok(())
            }
            ["lists"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err("réponse inattendue".into());
                };
                print_lists(&s.lists);
                Ok(())
            }
            ["lists", "update"] => self.update_lists().await,
            ["hours"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err("réponse inattendue".into());
                };
                let h = &s.hours;
                if !h.enabled {
                    println!("horaires désactivés");
                }
                if let Some(e) = &h.last_error {
                    println!("dernier échec    {e}");
                }
                let of = |used: u16, max: Option<u16>| match max {
                    Some(m) => format!("{used}/{m} min"),
                    None => format!("{used} min"),
                };
                for u in &h.users {
                    let state = if u.admin {
                        "administrateur, jamais verrouillé".to_owned()
                    } else if !u.allowed {
                        if u.locked {
                            "hors horaires, verrouillé"
                        } else {
                            "hors horaires"
                        }
                        .to_owned()
                    } else {
                        match u.remaining {
                            Some(r) => format!("fermeture dans {r} min"),
                            None => "sans limite maintenant".to_owned(),
                        }
                    };
                    println!(
                        "{:<16} session {:<12} web {:<12} {state}{}{}",
                        u.name,
                        of(u.minutes, u.max_minutes),
                        of(u.web_minutes, u.max_web_minutes),
                        if u.session { ", connecté" } else { "" },
                        if u.web_blocked {
                            ", navigation coupée"
                        } else {
                            ""
                        },
                    );
                }
                Ok(())
            }
            ["firewall"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err("réponse inattendue".into());
                };
                let f = &s.firewall;
                println!("pare-feu         {}", firewall_summary(f));
                println!(
                    "comptes filtrés  {}",
                    if f.filtered_users.is_empty() {
                        "aucun".into()
                    } else {
                        f.filtered_users.join(", ")
                    }
                );
                println!("IPv4 rejetées    {}", f.blocked_ipv4);
                println!("IPv6 rejetées    {}", f.blocked_ipv6);
                println!("règles du        {}", date(f.applied));
                if let Some(e) = &f.last_error {
                    println!("dernier échec    {e}");
                }
                for w in &f.warnings {
                    println!("ATTENTION        {w}");
                }
                Ok(())
            }
            ["browsers"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err("réponse inattendue".into());
                };
                let b = &s.browsers;
                println!("navigateurs      {}", browsers_summary(b));
                if b.managed && b.wanted {
                    println!(
                        "autorité locale  {}",
                        match (&b.ca_fingerprint, b.ca_trusted) {
                            (Some(_), true) => "approuvée par le système",
                            (Some(_), false) => "pas encore approuvée par le système",
                            (None, _) => "absente",
                        }
                    );
                    if let Some(f) = &b.ca_fingerprint {
                        println!("empreinte        {f}");
                    }
                    println!(
                        "DNS sur HTTPS    {}",
                        if b.doh_blocked { "interdit" } else { "permis" }
                    );
                    for p in &b.policies {
                        println!("politiques       {p}");
                    }
                    println!("appliqué         {}", date(b.applied));
                }
                if let Some(e) = &b.last_error {
                    println!("dernier échec    {e}");
                }
                for w in &b.warnings {
                    println!("ATTENTION        {w}");
                }
                Ok(())
            }
            ["safesearch"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err("réponse inattendue".into());
                };
                let r = &s.safesearch;
                println!("redirections     {}", safesearch_summary(r));
                if !r.listen.is_empty() {
                    println!("écoute           {}", r.listen.join(", "));
                }
                if let Some(e) = &r.last_error {
                    println!("dernier échec    {e}");
                }
                Ok(())
            }
            ["dns"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err("réponse inattendue".into());
                };
                print_dns(&s.dns);
                Ok(())
            }
            ["users"] => {
                let Response::Users { users } = self.call(Request::ListUsers).await? else {
                    return Err("réponse inattendue".into());
                };
                for u in users {
                    println!("{:<20} {}", u.name, u.uid);
                }
                Ok(())
            }
            ["config", "show"] => {
                let (config, _) = self.get().await?;
                print!("{}", config.to_toml());
                Ok(())
            }
            ["config", "check", file] => {
                let config = read_file(file)?;
                self.call(Request::CheckConfig { config }).await?;
                println!("{file} : configuration valable");
                Ok(())
            }
            ["config", "apply", file] => {
                let config = read_file(file)?;
                let (_, revision) = self.get().await?;
                self.set(config, revision).await
            }
            ["config", "edit"] => self.edit().await,
            ["filter", v @ ("on" | "off")] => {
                let on = *v == "on";
                self.modify(|c| c.filtering.enabled = on).await
            }
            ["mode", m @ ("blacklist" | "whitelist")] => {
                let mode = if *m == "blacklist" {
                    Mode::Blacklist
                } else {
                    Mode::Whitelist
                };
                self.modify(|c| c.filtering.mode = mode).await
            }
            ["time-limits", v @ ("on" | "off")] => {
                let on = *v == "on";
                self.modify(|c| c.time_limits.enabled = on).await
            }
            _ => Err(format!(
                "commande inconnue « {} »\n{USAGE}",
                words.join(" ")
            )),
        }
    }

    /// Lance la mise à jour des listes et suit ses étapes jusqu'à la fin.
    async fn update_lists(&mut self) -> Res<()> {
        let Response::Lists(first) = self.call(Request::UpdateLists).await? else {
            return Err("réponse inattendue".into());
        };
        let started = kidwarden_now();
        let mut last_step = None;
        let mut status = first;
        while status.running {
            if status.step != last_step {
                if let Some(s) = &status.step {
                    println!("… {s}");
                }
                last_step = status.step.clone();
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            let Response::Status(s) = self.call(Request::Status).await? else {
                return Err("réponse inattendue".into());
            };
            status = s.lists;
        }
        if status.last_attempt.is_some_and(|t| t + 1 >= started) && status.last_error.is_some() {
            print_lists(&status);
            return Err("la mise à jour des listes a échoué".into());
        }
        print_lists(&status);
        Ok(())
    }

    /// Ouvre la configuration dans l'éditeur ; recommence tant qu'elle est invalide.
    async fn edit(&mut self) -> Res<()> {
        let (config, revision) = self.get().await?;
        let tmp = std::env::temp_dir().join(format!("kidwarden-{}.toml", std::process::id()));
        std::fs::write(&tmp, config.to_toml()).map_err(|e| format!("{} : {e}", tmp.display()))?;
        let editor = std::env::var("VISUAL")
            .or_else(|_| std::env::var("EDITOR"))
            .unwrap_or_else(|_| "nano".into());
        let result = loop {
            let status = std::process::Command::new("sh")
                .args(["-c", "exec $0 \"$1\"", &editor])
                .arg(&tmp)
                .status()
                .map_err(|e| format!("{editor} : {e}"))?;
            if !status.success() {
                break Err(format!("{editor} a échoué : configuration inchangée"));
            }
            let edited = match read_file(&tmp.to_string_lossy()) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("{e}");
                    if ask_retry() {
                        continue;
                    } else {
                        break Err("configuration inchangée".into());
                    }
                }
            };
            if edited == config {
                println!("aucun changement");
                break Ok(());
            }
            match self.set(edited, revision).await {
                Ok(()) => break Ok(()),
                Err(e) => {
                    eprintln!("{e}");
                    if ask_retry() {
                        continue;
                    } else {
                        break Err("configuration inchangée".into());
                    }
                }
            }
        };
        let _ = std::fs::remove_file(&tmp);
        result
    }
}

fn date(t: Option<u64>) -> String {
    let Some(t) = t else { return "jamais".into() };
    let ago = kidwarden_now().saturating_sub(t);
    match ago {
        0..120 => "à l'instant".into(),
        120..7200 => format!("il y a {} min", ago / 60),
        7200..172800 => format!("il y a {} h", ago / 3600),
        _ => format!("il y a {} jours", ago / 86400),
    }
}

fn kidwarden_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn print_lists(l: &kidwarden_core::lists::ListsStatus) {
    println!("catégories       {}", l.categories);
    println!("listes du        {}", date(l.built));
    println!("vérifiées        {}", date(l.last_check));
    if let Some(step) = &l.step {
        println!("en cours         {step}");
    }
    if let Some(e) = &l.last_error {
        println!("dernier échec    {} : {e}", date(l.last_attempt));
    }
    for w in &l.warnings {
        println!("attention        {w}");
    }
}

fn dns_summary(d: &kidwarden_core::protocol::DnsStatus) -> String {
    if !d.wanted {
        return format!(
            "arrêté ({})",
            d.reason.as_deref().unwrap_or("filtrage désactivé")
        );
    }
    let state = match (d.responding, &d.last_error) {
        (true, _) => "répond".to_owned(),
        (false, Some(e)) => format!("en échec : {e}"),
        (false, None) => "démarrage".to_owned(),
    };
    format!("{state} ({} règles de blocage)", d.blocked)
}

fn firewall_summary(f: &kidwarden_core::protocol::FirewallStatus) -> String {
    match (f.managed, f.active, &f.last_error) {
        (false, ..) => "non géré".into(),
        (_, _, Some(e)) => format!("en échec : {e}"),
        (_, true, None) => {
            let n = f.filtered_users.len();
            format!(
                "actif ({n} compte{s} filtré{s})",
                s = if n < 2 { "" } else { "s" }
            )
        }
        (_, false, None) => "inactif".into(),
    }
}

fn browsers_summary(b: &kidwarden_core::protocol::BrowsersStatus) -> String {
    match (b.managed, b.wanted, &b.last_error) {
        (false, ..) => "non géré".into(),
        (_, false, _) => "politiques retirées (filtrage désactivé)".into(),
        (_, true, Some(e)) => format!("en échec : {e}"),
        (_, true, None) if b.policies.is_empty() => "aucun navigateur trouvé".into(),
        (_, true, None) => {
            let n = b.policies.len();
            format!(
                "{n} fichier{s} de politiques{doh}",
                s = if n < 2 { "" } else { "s" },
                doh = if b.doh_blocked {
                    ", DNS sur HTTPS interdit"
                } else {
                    ""
                }
            )
        }
    }
}

fn safesearch_summary(r: &kidwarden_core::protocol::SafeSearchStatus) -> String {
    let names: Vec<&str> = r
        .engines
        .iter()
        .map(|e| match e.as_str() {
            "brave" => "Brave Search",
            "qwant" => "Qwant",
            "lilo" => "Lilo",
            other => other,
        })
        .collect();
    match (r.wanted, r.running, &r.last_error) {
        (false, ..) => "aucune (filtrage désactivé ou moteurs non choisis)".into(),
        (true, true, _) => format!("en service : {}", names.join(", ")),
        (true, false, Some(e)) => format!("en échec : {e}"),
        (true, false, None) => "démarrage".into(),
    }
}

fn print_dns(d: &kidwarden_core::protocol::DnsStatus) {
    println!("résolveur        {}", dns_summary(d));
    if let Some(s) = &d.service {
        println!("service          kidwarden-dnscrypt : {s}");
    }
    println!("écoute           {}", d.listen.join(", "));
    println!("règles du        {}", date(d.applied));
    println!("bloquées         {}", d.blocked);
    println!("permises         {}", d.allowed);
    if !d.missing.is_empty() {
        println!("non téléchargées {}", d.missing.join(", "));
    }
    if d.wanted && d.responding {
        if let Some(e) = &d.last_error {
            println!("dernier échec    {e}");
        }
    }
}

fn ask_retry() -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    eprint!("Reprendre la modification ? [O/n] ");
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    !matches!(answer.trim(), "n" | "N" | "non")
}

fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Blacklist => "liste noire",
        Mode::Whitelist => "liste blanche",
    }
}
