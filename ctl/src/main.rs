//! kidwardenctl : administration de KidWarden en ligne de commande.
//!
//! Parle au démon kidwardend par son socket. Les opérations qui lisent ou
//! modifient la configuration demandent une autorisation polkit (mot de passe
//! d'un administrateur) ; root est autorisé d'office. Sans agent polkit dans la
//! session (connexion ssh par exemple), un agent texte `pkttyagent` est lancé.

mod profiles;
mod texts;
mod time_left;

use kidwarden_client::Client;
use kidwarden_core::config::{Config, Context, Mode};
use kidwarden_core::i18n::Text;
use kidwarden_core::protocol::{ErrorCode, Request, Response, SystemUser};
use kidwarden_core::texts::no_such_profile;
use profiles::Choice;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;

use texts as t;

type Res<T> = Result<T, Text>;

/// Une ligne « libellé  valeur », les valeurs alignées en colonne.
fn row(label: Text, value: impl std::fmt::Display) {
    println!("{:<18}{value}", label.to_string());
}

fn unexpected(other: &Response) -> Text {
    t::unexpected(&format!("{other:?}"))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", e.context("kidwardenctl"));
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
            return Err(t::missing_socket());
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
            println!("{}", t::usage());
            Ok(())
        }
        ["config", "check", file] if !socket.exists() => check_local(file),
        ["time-left"] => {
            for line in own_time(&socket).await? {
                println!("{line}");
            }
            Ok(())
        }
        // lancée depuis le menu, sans terminal : une erreur s'affiche au même endroit
        ["time-left", "--notify"] => {
            let lines = own_time(&socket)
                .await
                .unwrap_or_else(|e| vec![t::time_unavailable(), e]);
            time_left::notify(&lines).await
        }
        _ => {
            let mut s = Session::open(&socket).await?;
            s.command(&words).await
        }
    }
}

/// Temps restant du compte qui lance la commande.
async fn own_time(socket: &PathBuf) -> Res<Vec<Text>> {
    let mut s = Session::open(socket).await?;
    let Response::Status(status) = s.call(Request::Status).await? else {
        return Err(t::unexpected_answer());
    };
    // SAFETY: appel système sans argument, qui ne peut pas échouer.
    let uid = unsafe { libc::getuid() };
    Ok(time_left::message(&status, uid, time_left::now()))
}

/// Vérification sans démon : syntaxe et catégories, pas l'existence des comptes.
fn check_local(file: &str) -> Res<()> {
    let mut config = read_file(file)?;
    config.normalize();
    report(
        config
            .validate(&Context::from_catalog())
            .iter()
            .map(|i| i.message.context(&i.path))
            .collect(),
    )?;
    println!("{}", t::valid_local(file));
    Ok(())
}

fn read_file(file: &str) -> Res<Config> {
    let text = std::fs::read_to_string(file).map_err(|e| Text::ctx(file, e))?;
    Config::from_toml(&text).map_err(|e| Text::ctx(file, e))
}

fn report(problems: Vec<Text>) -> Res<()> {
    if problems.is_empty() {
        return Ok(());
    }
    for p in &problems {
        eprintln!("  - {p}");
    }
    Err(t::problems(problems.len()))
}

struct Session {
    client: Client,
    authorized: bool,
}

impl Session {
    async fn open(socket: &PathBuf) -> Res<Self> {
        let (client, hello) = Client::connect(socket).await.map_err(|e| e.text())?;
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
        match self.client.call(&req).await.map_err(|e| e.text())? {
            Response::Error { code, message } => Err(match code {
                ErrorCode::Conflict => t::rerun(&message),
                _ => message,
            }),
            Response::Invalid { issues } => Err(report(
                issues.iter().map(|i| i.message.context(&i.path)).collect(),
            )
            .err()
            .unwrap_or_else(t::refused)),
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
            .map_err(|e| e.text())?;
        drop(agent);
        match r {
            Response::Authorized => {
                self.authorized = true;
                Ok(())
            }
            Response::Error { message, .. } => Err(message),
            other => Err(unexpected(&other)),
        }
    }

    async fn get(&mut self) -> Res<(Config, u64)> {
        match self.call(Request::GetConfig).await? {
            Response::Config { config, revision } => Ok((config, revision)),
            other => Err(unexpected(&other)),
        }
    }

    async fn set(&mut self, config: Config, revision: u64) -> Res<()> {
        match self.call(Request::SetConfig { config, revision }).await? {
            Response::Saved { revision } => {
                println!("{}", t::saved(revision));
                Ok(())
            }
            other => Err(unexpected(&other)),
        }
    }

    /// Lit, modifie, renvoie.
    async fn modify(&mut self, f: impl FnOnce(&mut Config)) -> Res<()> {
        let (mut config, revision) = self.get().await?;
        f(&mut config);
        self.set(config, revision).await
    }

    async fn users(&mut self) -> Res<Vec<SystemUser>> {
        match self.call(Request::ListUsers).await? {
            Response::Users { users } => Ok(users),
            other => Err(unexpected(&other)),
        }
    }

    /// `user NOM …` : choisit le profil d'un compte.
    async fn assign(&mut self, name: &str, choice: Choice<'_>) -> Res<()> {
        let users = self.users().await?;
        let user = users
            .iter()
            .find(|u| u.name == name)
            .ok_or_else(|| t::no_such_account(name))?;
        let (mut config, revision) = self.get().await?;
        profiles::assign(&mut config, user, &choice)?;
        let now = filtering_of(&config, user);
        self.set(config, revision).await?;
        println!("{}", Text::ctx(name, now));
        Ok(())
    }

    async fn command(&mut self, words: &[&str]) -> Res<()> {
        match words {
            ["status"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err(t::unexpected_answer());
                };
                let on = |b| if b { t::on() } else { t::off() };
                row(t::l_daemon(), t::since(&s.daemon_version, s.uptime_secs));
                row(t::l_config(), t::revision(&s.config_path, s.revision));
                row(t::l_filtering(), on(s.filtering_enabled));
                row(t::l_hours(), on(s.time_limits_enabled));
                row(t::l_resolver(), dns_summary(&s.dns));
                if !s.dns.profiles.is_empty() {
                    let ids: Vec<&str> =
                        s.dns.profiles.iter().map(|p| p.profile.as_str()).collect();
                    row(t::l_profiles(), ids.join(", "));
                }
                row(t::l_firewall(), firewall_summary(&s.firewall));
                row(t::l_browsers(), browsers_summary(&s.browsers));
                row(t::l_redirections(), safesearch_summary(&s.safesearch));
                for w in &s.firewall.warnings {
                    row(t::l_warning(), w);
                }
                if let Some(e) = s.config_error {
                    row(t::l_warning(), t::bad_config_file(&e));
                }
                Ok(())
            }
            ["categories"] => {
                let Response::Catalog { categories, .. } = self.call(Request::Catalog).await?
                else {
                    return Err(t::unexpected_answer());
                };
                for c in categories {
                    let kind = match (c.blacklist, c.whitelist) {
                        (true, true) => t::both(),
                        (false, true) => t::kind_white(),
                        _ => t::kind_black(),
                    };
                    println!("{:<22} {:<9} {}", c.name, kind.to_string(), c.description);
                }
                Ok(())
            }
            ["lists"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err(t::unexpected_answer());
                };
                print_lists(&s.lists);
                Ok(())
            }
            ["lists", "update"] => self.update_lists().await,
            ["hours"] => {
                // sans autorisation, le démon ne donne que le compte qui demande
                if !self.authorized {
                    self.authenticate().await?;
                }
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err(t::unexpected_answer());
                };
                let h = &s.hours;
                if !h.enabled {
                    println!("{}", t::hours_off());
                }
                if let Some(e) = &h.last_error {
                    row(t::l_last_error(), e);
                }
                let of = |used: u16, max: Option<u16>| match max {
                    Some(m) => format!("{used}/{m} min"),
                    None => format!("{used} min"),
                };
                for u in &h.users {
                    let state = if !u.allowed {
                        if u.locked {
                            t::outside_locked()
                        } else {
                            t::outside()
                        }
                    } else {
                        match u.remaining {
                            Some(r) => t::closing_in(r),
                            None => t::no_limit_now(),
                        }
                    };
                    println!(
                        "{:<16} session {:<12} web {:<12} {state}{}{}",
                        u.name,
                        of(u.minutes, u.max_minutes),
                        of(u.web_minutes, u.max_web_minutes),
                        if u.session {
                            t::logged_in()
                        } else {
                            Text::default()
                        },
                        if u.web_blocked {
                            t::web_cut()
                        } else {
                            Text::default()
                        },
                    );
                }
                Ok(())
            }
            ["firewall"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err(t::unexpected_answer());
                };
                let f = &s.firewall;
                row(t::l_firewall(), firewall_summary(f));
                row(
                    t::l_filtered(),
                    if f.filtered_users.is_empty() {
                        t::none().to_string()
                    } else {
                        f.filtered_users.join(", ")
                    },
                );
                row(t::l_ipv4(), f.blocked_ipv4);
                row(t::l_ipv6(), f.blocked_ipv6);
                row(t::l_rules(), date(f.applied));
                if let Some(e) = &f.last_error {
                    row(t::l_last_error(), e);
                }
                for w in &f.warnings {
                    row(t::l_warning(), w);
                }
                Ok(())
            }
            ["browsers"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err(t::unexpected_answer());
                };
                let b = &s.browsers;
                row(t::l_browsers(), browsers_summary(b));
                if b.managed && b.wanted {
                    row(
                        t::l_authority(),
                        match (&b.ca_fingerprint, b.ca_trusted) {
                            (Some(_), true) => t::ca_trusted(),
                            (Some(_), false) => t::ca_not_trusted(),
                            (None, _) => t::absent(),
                        },
                    );
                    if let Some(f) = &b.ca_fingerprint {
                        row(t::l_fingerprint(), f);
                    }
                    row(
                        t::l_doh(),
                        if b.doh_blocked {
                            t::forbidden()
                        } else {
                            t::allowed()
                        },
                    );
                    for p in &b.policies {
                        row(t::l_policies(), p);
                    }
                    row(t::l_applied(), date(b.applied));
                }
                if let Some(e) = &b.last_error {
                    row(t::l_last_error(), e);
                }
                for w in &b.warnings {
                    row(t::l_warning(), w);
                }
                Ok(())
            }
            ["safesearch"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err(t::unexpected_answer());
                };
                let r = &s.safesearch;
                row(t::l_redirections(), safesearch_summary(r));
                if !r.listen.is_empty() {
                    row(t::l_listen(), r.listen.join(", "));
                }
                if let Some(e) = &r.last_error {
                    row(t::l_last_error(), e);
                }
                Ok(())
            }
            ["dns"] => {
                let Response::Status(s) = self.call(Request::Status).await? else {
                    return Err(t::unexpected_answer());
                };
                print_dns(&s.dns);
                Ok(())
            }
            ["users"] => {
                let users = self.users().await?;
                let (config, _) = self.get().await?;
                for u in users {
                    let admin = if u.admin {
                        t::administrator()
                    } else {
                        Text::default()
                    };
                    println!(
                        "{}",
                        format!(
                            "{:<20} {:<6} {:<20} {admin}",
                            u.name,
                            u.uid,
                            filtering_of(&config, &u).to_string()
                        )
                        .trim_end()
                    );
                }
                Ok(())
            }
            ["user", name, "profile", id] => self.assign(name, Choice::Profile(id)).await,
            ["user", name, "default"] => self.assign(name, Choice::Default).await,
            ["user", name, "unfiltered"] => self.assign(name, Choice::Unfiltered).await,
            ["profiles"] => {
                let users = self.users().await?;
                let (config, _) = self.get().await?;
                for line in profiles::list(&config, &users) {
                    println!("{line}");
                }
                println!("\n{}", t::default_mark());
                Ok(())
            }
            ["profile", "show", id] => {
                let (config, _) = self.get().await?;
                let p = config
                    .profiles
                    .get(*id)
                    .ok_or_else(|| no_such_profile(id))?;
                print!("{}", p.to_toml(id));
                Ok(())
            }
            ["profile", rest @ ..] => {
                // commande fausse : le dire avant de demander un mot de passe
                let probe = profiles::change(&mut Config::default(), &Default::default(), rest);
                if probe.is_none() {
                    return Err(unknown_command(words));
                }
                let Response::Catalog {
                    profiles: shipped, ..
                } = self.call(Request::Catalog).await?
                else {
                    return Err(t::unexpected_answer());
                };
                let (mut config, revision) = self.get().await?;
                profiles::change(&mut config, &shipped, rest)
                    .unwrap_or_else(|| Err(unknown_command(words)))?;
                self.set(config, revision).await
            }
            ["config", "show"] => {
                let (config, _) = self.get().await?;
                print!("{}", config.to_toml());
                Ok(())
            }
            ["config", "check", file] => {
                let config = read_file(file)?;
                self.call(Request::CheckConfig { config }).await?;
                println!("{}", t::valid(file));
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
            ["time-limits", v @ ("on" | "off")] => {
                let on = *v == "on";
                self.modify(|c| c.time_limits.enabled = on).await
            }
            _ => Err(unknown_command(words)),
        }
    }

    /// Lance la mise à jour des listes et suit ses étapes jusqu'à la fin.
    async fn update_lists(&mut self) -> Res<()> {
        let Response::Lists(first) = self.call(Request::UpdateLists).await? else {
            return Err(t::unexpected_answer());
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
                return Err(t::unexpected_answer());
            };
            status = s.lists;
        }
        if status.last_attempt.is_some_and(|t| t + 1 >= started) && status.last_error.is_some() {
            print_lists(&status);
            return Err(t::update_failed());
        }
        print_lists(&status);
        Ok(())
    }

    /// Ouvre la configuration dans l'éditeur ; recommence tant qu'elle est invalide.
    async fn edit(&mut self) -> Res<()> {
        let (config, revision) = self.get().await?;
        let tmp = std::env::temp_dir().join(format!("kidwarden-{}.toml", std::process::id()));
        std::fs::write(&tmp, config.to_toml()).map_err(|e| Text::ctx(tmp.display(), e))?;
        let editor = std::env::var("VISUAL")
            .or_else(|_| std::env::var("EDITOR"))
            .unwrap_or_else(|_| "nano".into());
        let result = loop {
            let status = std::process::Command::new("sh")
                .args(["-c", "exec $0 \"$1\"", &editor])
                .arg(&tmp)
                .status()
                .map_err(|e| Text::ctx(&editor, e))?;
            if !status.success() {
                break Err(t::editor_failed(&editor));
            }
            let edited = match read_file(&tmp.to_string_lossy()) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("{e}");
                    if ask_retry() {
                        continue;
                    } else {
                        break Err(t::unchanged());
                    }
                }
            };
            if edited == config {
                println!("{}", t::no_change());
                break Ok(());
            }
            match self.set(edited, revision).await {
                Ok(()) => break Ok(()),
                Err(e) => {
                    eprintln!("{e}");
                    if ask_retry() {
                        continue;
                    } else {
                        break Err(t::unchanged());
                    }
                }
            }
        };
        let _ = std::fs::remove_file(&tmp);
        result
    }
}

fn date(at: Option<u64>) -> Text {
    let Some(at) = at else { return t::never() };
    let ago = kidwarden_now().saturating_sub(at);
    match ago {
        0..120 => t::just_now(),
        120..7200 => t::minutes_ago(ago / 60),
        7200..172800 => t::hours_ago(ago / 3600),
        _ => t::days_ago(ago / 86400),
    }
}

fn kidwarden_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn print_lists(l: &kidwarden_core::lists::ListsStatus) {
    row(t::l_categories(), l.categories);
    row(t::l_lists(), date(l.built));
    row(t::l_checked(), date(l.last_check));
    if let Some(step) = &l.step {
        row(t::l_running(), step);
    }
    if let Some(e) = &l.last_error {
        row(t::l_last_error(), date(l.last_attempt).colon_text(e));
    }
    for w in &l.warnings {
        row(t::l_attention(), w);
    }
}

fn dns_summary(d: &kidwarden_core::protocol::DnsStatus) -> Text {
    if !d.wanted {
        return t::stopped(&d.reason.clone().unwrap_or_else(t::filtering_off));
    }
    let state = match (d.responding, &d.last_error) {
        (true, _) => t::answering(),
        (false, Some(e)) => t::failing(e),
        (false, None) => t::starting(),
    };
    t::rules(&state, d.blocked)
}

fn firewall_summary(f: &kidwarden_core::protocol::FirewallStatus) -> Text {
    match (f.managed, f.active, &f.last_error) {
        (false, ..) => t::not_managed(),
        (_, _, Some(e)) => t::failing(e),
        (_, true, None) => {
            let active = t::active(&t::filtered_accounts(f.filtered_users.len()));
            if f.strict {
                Text::join(&[active, t::strict_whitelist()], ", ")
            } else {
                active
            }
        }
        (_, false, None) => t::inactive(),
    }
}

fn browsers_summary(b: &kidwarden_core::protocol::BrowsersStatus) -> Text {
    match (b.managed, b.wanted, &b.last_error) {
        (false, ..) => t::not_managed(),
        (_, false, _) => t::policies_removed(),
        (_, true, Some(e)) => t::failing(e),
        (_, true, None) if b.policies.is_empty() => t::no_browser(),
        (_, true, None) => {
            let files = t::policy_files(b.policies.len());
            if b.doh_blocked {
                Text::join(&[files, t::doh_blocked()], "")
            } else {
                files
            }
        }
    }
}

fn unknown_command(words: &[&str]) -> Text {
    let usage = t::usage();
    t::unknown_command(&words.join(" ")).map(|l, s| format!("{s}\n{}", usage.get(l)))
}

/// Profil d'un compte, ou « sans filtrage ».
fn filtering_of(c: &Config, user: &SystemUser) -> Text {
    match c.profile_of(user) {
        Some(id) => Text::raw(id),
        None => t::unfiltered(),
    }
}

fn safesearch_summary(r: &kidwarden_core::protocol::SafeSearchStatus) -> Text {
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
        (false, ..) => t::no_redirection(),
        (true, true, _) => t::in_service(&names.join(", ")),
        (true, false, Some(e)) => t::failing(e),
        (true, false, None) => t::starting(),
    }
}

fn print_dns(d: &kidwarden_core::protocol::DnsStatus) {
    row(t::l_resolver(), dns_summary(d));
    if let Some(s) = &d.service {
        row(t::l_service(), Text::ctx("kidwarden-dnscrypt@", s));
    }
    row(t::l_listen(), d.listen.join(", "));
    row(t::l_rules(), date(d.applied));
    row(t::l_blocked(), d.blocked);
    row(t::l_allowed(), d.allowed);
    for p in &d.profiles {
        let state = match (p.wanted, p.responding) {
            (false, _) => t::waiting(),
            (true, true) => t::answering(),
            (true, false) => t::starting(),
        };
        row(
            t::l_profile(),
            format!(
                "{:<16} {}",
                p.profile,
                t::profile_rules(&state, p.blocked, p.allowed)
            ),
        );
    }
    if !d.missing.is_empty() {
        row(t::l_missing(), d.missing.join(", "));
    }
    if d.wanted && d.responding {
        if let Some(e) = &d.last_error {
            row(t::l_last_error(), e);
        }
    }
}

fn ask_retry() -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    eprint!("{}", t::retry_question());
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    // « n », « non », « no » : non dans les quatre langues
    !answer.trim().starts_with(['n', 'N'])
}

fn mode_name(m: Mode) -> Text {
    match m {
        Mode::Blacklist => t::blacklist(),
        Mode::Whitelist => t::whitelist(),
    }
}
