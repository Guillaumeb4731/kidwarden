//! kidwardend : démon de contrôle parental de KidWarden.
//!
//! Tourne en root. Tient la configuration (/etc/kidwarden/kidwarden.toml) et
//! répond sur un socket Unix à l'interface graphique et à kidwardenctl. Toute
//! modification passe par lui, après autorisation polkit.

mod accounts;
mod browsers;
mod dns;
mod firewall;
mod hours;
mod lists;
mod polkit;
mod relay;
mod safesearch;
mod server;
mod setup;
mod store;
mod texts;

use kidwarden_core::i18n::Text;
use server::Shared;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use texts as t;
use tokio::net::UnixListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::{Mutex, Notify, Semaphore};

/// Connexions simultanées au plus.
const MAX_CLIENTS: usize = 64;

struct Args {
    config: PathBuf,
    socket: PathBuf,
    lists_dir: PathBuf,
    dns_dir: PathBuf,
    dns_unit: Option<String>,
    firewall: bool,
    hours: bool,
    browsers: bool,
    auto_update: bool,
    allow_all: bool,
}

fn parse_args() -> Result<Args, Text> {
    let mut args = Args {
        config: kidwarden_core::DEFAULT_CONFIG.into(),
        socket: kidwarden_core::DEFAULT_SOCKET.into(),
        lists_dir: kidwarden_core::DEFAULT_LISTS_DIR.into(),
        dns_dir: dns::DEFAULT_DIR.into(),
        dns_unit: Some(dns::DEFAULT_UNIT.into()),
        firewall: true,
        hours: true,
        browsers: true,
        auto_update: true,
        allow_all: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or_else(|| t::missing_value(&a));
        match a.as_str() {
            "--config" => args.config = value()?.into(),
            "--socket" => args.socket = value()?.into(),
            "--lists-dir" => args.lists_dir = value()?.into(),
            "--dns-dir" => args.dns_dir = value()?.into(),
            "--dns-unit" => args.dns_unit = Some(value()?),
            "--no-dns-service" => args.dns_unit = None,
            "--no-firewall" => args.firewall = false,
            "--no-hours" => args.hours = false,
            "--no-browsers" => args.browsers = false,
            "--no-auto-update" => args.auto_update = false,
            "--version" | "-v" => {
                println!("kidwardend {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--help" | "-h" => {
                println!("{}", t::usage());
                std::process::exit(0);
            }
            // pour les tests : n'existe pas dans les binaires de production
            #[cfg(debug_assertions)]
            "--insecure-allow-all" => args.allow_all = true,
            _ => {
                let u = t::usage();
                return Err(t::unknown_option(&a).map(|l, s| format!("{s}\n{}", u.get(l))));
            }
        }
    }
    Ok(args)
}

#[tokio::main]
async fn main() {
    // relancé par le démon sous l'identité d'un compte, pour son bureau
    let argv: Vec<String> = std::env::args().collect();
    if matches!(argv.len(), 5 | 6) && argv[1] == "--notify" {
        // « normal » : demandée par le compte (kidwardenctl time-left --notify)
        let urgent = argv.get(5).is_none_or(|u| u != "normal");
        match hours::notify_child(&argv[2], &argv[3], &argv[4], urgent).await {
            Ok(id) => println!("{id}"),
            Err(e) => {
                eprintln!("kidwardend --notify : {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let once: Option<fn() -> Result<(), Text>> = match argv.get(1).map(String::as_str) {
        Some("--setup") if argv.len() == 2 => Some(setup::setup),
        Some("--uninstall") if argv.len() == 2 => Some(setup::uninstall),
        Some("--unlock-due") if argv.len() == 2 => Some(hours::unlock_due),
        Some("--load-firewall") if argv.len() == 2 => Some(firewall::load_saved),
        _ => None,
    };
    if let Some(f) = once {
        if let Err(e) = f() {
            eprintln!("kidwardend {} : {e}", argv[1]);
            std::process::exit(1);
        }
        return;
    }
    if argv.len() == 2 && argv[1] == "--remove-browsers" {
        if let Err(e) = browsers::remove_all(std::path::Path::new(browsers::DEFAULT_DIR)) {
            eprintln!("kidwardend --remove-browsers : {e}");
            std::process::exit(1);
        }
        return;
    }
    if let Err(e) = run().await {
        eprintln!("kidwardend : {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Text> {
    let args = parse_args()?;
    let store =
        store::Store::open(args.config.clone()).map_err(|e| Text::ctx(args.config.display(), e))?;
    if let Some(e) = store.error() {
        eprintln!("{}", t::config_invalid_defaults().colon_text(e));
    }
    if args.allow_all {
        eprintln!("{}", t::allow_all_warning());
    }

    if let Some(dir) = args.socket.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Text::ctx(dir.display(), e))?;
    }
    let _ = std::fs::remove_file(&args.socket);
    let listener =
        UnixListener::bind(&args.socket).map_err(|e| Text::ctx(args.socket.display(), e))?;
    // tout le monde peut se connecter : chaque opération sensible demande polkit
    std::fs::set_permissions(&args.socket, std::fs::Permissions::from_mode(0o666))
        .map_err(|e| Text::ctx(args.socket.display(), e))?;

    // prévient le résolveur quand de nouvelles listes sont en service
    let kick = Arc::new(Notify::new());
    let lists = lists::Lists::open(args.lists_dir.clone(), kick.clone())
        .map_err(|e| Text::ctx(args.lists_dir.display(), e))?;
    let dns = dns::Dns::open(args.dns_dir.clone(), args.dns_unit.clone(), kick)
        .map_err(|e| Text::ctx(args.dns_dir.display(), e))?;
    let hours = hours::Hours::open(hours::DEFAULT_FILE.into(), args.hours);
    let browsers = browsers::Browsers::new(browsers::DEFAULT_DIR.into(), args.browsers);
    let shared = Arc::new(Shared {
        store: Mutex::new(store),
        lists,
        dns: dns.clone(),
        firewall: firewall::Firewall::new(args.firewall),
        hours: hours.clone(),
        browsers: browsers.clone(),
        safesearch: safesearch::Server::new(),
        started: Instant::now(),
        allow_all: args.allow_all,
    });
    if args.auto_update {
        tokio::spawn(schedule_lists(shared.clone()));
    }
    tokio::spawn(dns.run(shared.clone()));
    tokio::spawn(hours.run(shared.clone()));
    tokio::spawn(browsers.run(shared.clone()));
    let slots = Arc::new(Semaphore::new(MAX_CLIENTS));
    let mut term = signal(SignalKind::terminate()).map_err(|e| Text::raw(e.to_string()))?;
    let mut int = signal(SignalKind::interrupt()).map_err(|e| Text::raw(e.to_string()))?;
    eprintln!(
        "{}",
        t::ready(
            env!("CARGO_PKG_VERSION"),
            &args.socket.display().to_string(),
            &args.config.display().to_string()
        )
    );

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let Ok((stream, _)) = accepted else { continue };
                let Ok(permit) = slots.clone().try_acquire_owned() else {
                    eprintln!("{}", t::too_many_clients());
                    continue;
                };
                let shared = shared.clone();
                tokio::spawn(async move {
                    server::serve(shared, stream).await;
                    drop(permit);
                });
            }
            _ = term.recv() => break,
            _ = int.recv() => break,
        }
    }
    let _ = std::fs::remove_file(&args.socket);
    eprintln!("{}", t::stopped());
    Ok(())
}

/// Met les listes à jour quand c'est dû (réglages lus à chaque passage).
async fn schedule_lists(shared: Arc<Shared>) {
    tokio::time::sleep(shared.lists.first_check()).await;
    loop {
        let (auto, days) = {
            let mut store = shared.store.lock().await;
            store.refresh();
            let u = &store.config().updates;
            (u.auto, u.interval_days)
        };
        if shared.lists.due(auto, days, lists::now()) {
            shared.lists.start_update();
        }
        tokio::time::sleep(shared.lists.check_every()).await;
    }
}
