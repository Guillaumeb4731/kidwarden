//! Le démon réel, lancé sur un socket et une configuration temporaires.

use kidwarden_client::Client;
use kidwarden_core::config::Config;
use kidwarden_core::protocol::{ErrorCode, Request, Response};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;

struct Daemon {
    child: Child,
    dir: PathBuf,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Daemon {
    fn dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kidwardend-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn start(name: &str, allow_all: bool) -> Self {
        Self::start_in(Self::dir(name), allow_all).await
    }

    async fn start_in(dir: PathBuf, allow_all: bool) -> Self {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kidwardend"));
        cmd.arg("--config").arg(dir.join("etc/kidwarden.toml"));
        cmd.arg("--socket").arg(dir.join("run/kidwardend.sock"));
        cmd.arg("--lists-dir").arg(dir.join("lists"));
        cmd.arg("--dns-dir").arg(dir.join("dns"));
        cmd.arg("--no-dns-service");
        cmd.arg("--no-firewall");
        cmd.arg("--no-hours");
        cmd.arg("--no-browsers");
        cmd.arg("--no-auto-update");
        if allow_all {
            cmd.arg("--insecure-allow-all");
        }
        let d = Self {
            child: cmd.spawn().unwrap(),
            dir,
        };
        for _ in 0..100 {
            if d.socket().exists() {
                return d;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("le démon n'a pas créé son socket");
    }

    fn socket(&self) -> PathBuf {
        self.dir.join("run/kidwardend.sock")
    }

    fn config_file(&self) -> PathBuf {
        self.dir.join("etc/kidwarden.toml")
    }
}

async fn connect(path: &Path) -> (Client, Response) {
    Client::connect(path).await.unwrap()
}

/// Le profil par défaut.
fn profile(config: &mut Config) -> &mut kidwarden_core::config::Profile {
    config.profiles.get_mut("collegien").unwrap()
}

#[tokio::test]
async fn sans_autorisation_la_configuration_est_refusee() {
    let d = Daemon::start("refus", false).await;
    let (mut c, hello) = connect(&d.socket()).await;
    let Response::Hello {
        authorized, uid, ..
    } = hello
    else {
        panic!()
    };
    // root est toujours autorisé : le test n'a de sens qu'en simple utilisateur
    // (la CI tourne en root dans son conteneur)
    if uid == 0 {
        eprintln!("ignoré : les tests tournent en root");
        return;
    }
    assert!(!authorized);
    // opérations publiques
    assert!(matches!(
        c.call(&Request::Status).await.unwrap(),
        Response::Status(_)
    ));
    let Response::Catalog {
        categories,
        profiles,
    } = c.call(&Request::Catalog).await.unwrap()
    else {
        panic!()
    };
    assert_eq!(profiles, kidwarden_core::config::shipped_profiles());
    let adult = categories.iter().find(|c| c.name == "adult").unwrap();
    assert!(!adult.available, "rien de téléchargé");
    let Response::Status(st) = c.call(&Request::Status).await.unwrap() else {
        panic!()
    };
    assert_eq!(st.lists.categories, 0);
    assert!(!st.lists.running);
    assert!(!st.dns.wanted);
    assert_eq!(
        st.dns.reason.as_ref().map(|r| r.fr.as_str()),
        Some("listes de filtrage pas encore téléchargées")
    );
    assert_eq!(st.dns.service, None, "service non piloté");
    assert!(matches!(
        c.call(&Request::UpdateLists).await.unwrap(),
        Response::Error {
            code: ErrorCode::AuthRequired,
            ..
        }
    ));
    // opérations protégées
    for req in [
        Request::GetConfig,
        Request::ListUsers,
        Request::SetConfig {
            config: Config::default(),
            revision: 1,
        },
    ] {
        assert!(
            matches!(
                c.call(&req).await.unwrap(),
                Response::Error {
                    code: ErrorCode::AuthRequired,
                    ..
                }
            ),
            "{req:?}"
        );
    }
    // fichier créé avec les valeurs par défaut, socket ouvert à tous
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(d.socket()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o666);
    let text = std::fs::read_to_string(d.config_file()).unwrap();
    assert_eq!(Config::from_toml(&text).unwrap(), Config::default());
}

#[tokio::test]
async fn lecture_modification_conflit_et_validation() {
    let d = Daemon::start("cycle", true).await;
    let (mut a, _) = connect(&d.socket()).await;
    let (mut b, _) = connect(&d.socket()).await;

    let Response::Config {
        mut config,
        revision,
    } = a.call(&Request::GetConfig).await.unwrap()
    else {
        panic!()
    };
    assert_eq!(revision, 1);
    config.filtering.enabled = false;
    profile(&mut config).blocked_domains = vec!["Exemple.COM".into()];
    let r = a
        .call(&Request::SetConfig {
            config: config.clone(),
            revision,
        })
        .await
        .unwrap();
    assert_eq!(r, Response::Saved { revision: 2 });
    let text = std::fs::read_to_string(d.config_file()).unwrap();
    assert!(text.contains("enabled = false"), "{text}");
    assert!(text.contains("\"exemple.com\""), "normalisé : {text}");

    // b a lu avant : conflit
    let r = b
        .call(&Request::SetConfig {
            config: Config::default(),
            revision: 1,
        })
        .await
        .unwrap();
    assert!(
        matches!(
            r,
            Response::Error {
                code: ErrorCode::Conflict,
                ..
            }
        ),
        "{r:?}"
    );

    // configuration invalide : refusée avec le détail
    let mut bad = config.clone();
    profile(&mut bad).blacklist.push("nimporte".into());
    bad.users
        .insert("compte-inexistant-xyz".into(), Default::default());
    let r = a
        .call(&Request::SetConfig {
            config: bad.clone(),
            revision: 2,
        })
        .await
        .unwrap();
    let Response::Invalid { issues } = r else {
        panic!("{r:?}")
    };
    assert_eq!(issues.len(), 2, "{issues:?}");
    assert_eq!(
        a.call(&Request::CheckConfig { config: bad }).await.unwrap(),
        Response::Invalid { issues }
    );
    assert_eq!(
        a.call(&Request::CheckConfig { config }).await.unwrap(),
        Response::Valid
    );

    // modification à la main : relue, révision suivante
    tokio::time::sleep(Duration::from_millis(20)).await;
    let text = text.replace("mode = \"blacklist\"", "mode = \"whitelist\"");
    std::fs::write(d.config_file(), text).unwrap();
    let Response::Status(s) = b.call(&Request::Status).await.unwrap() else {
        panic!()
    };
    assert_eq!(s.revision, 3);
    assert_eq!(s.config_error, None);
    let Response::Config { mut config, .. } = b.call(&Request::GetConfig).await.unwrap() else {
        panic!()
    };
    assert_eq!(
        profile(&mut config).mode,
        kidwarden_core::config::Mode::Whitelist
    );

    // la connexion reste utilisable
    let r = b.call(&Request::Hello).await.unwrap();
    assert!(matches!(
        r,
        Response::Hello {
            authorized: true,
            ..
        }
    ));
}

/// Avec des listes en service, le démon écrit les fichiers de dnscrypt-proxy,
/// et les réécrit quand la configuration change.
#[tokio::test]
async fn fichiers_du_resolveur() {
    let dir = Daemon::dir("dns");
    let generation = dir.join("lists/gen-1");
    std::fs::create_dir_all(generation.join("adult")).unwrap();
    std::fs::write(generation.join("adult/domains"), "x.com\ny.com\n").unwrap();
    std::fs::write(
        generation.join("index.json"),
        r#"{"created":1,"fingerprint":"f","toulouse_md5":null,"categories":[
            {"name":"adult","blacklist":true,"whitelist":false,"source":"toulouse","domains":2,"ipv4":0,"ipv6":0}]}"#,
    )
    .unwrap();
    std::os::unix::fs::symlink("gen-1", dir.join("lists/current")).unwrap();
    let d = Daemon::start_in(dir, true).await;
    let blocked = d.dir.join("dns/collegien/blocked-names.txt");
    let wait = |want: &'static str| {
        let blocked = blocked.clone();
        async move {
            for _ in 0..200 {
                if std::fs::read_to_string(&blocked).is_ok_and(|t| t == want) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            panic!("{} : attendu {want:?}", blocked.display());
        }
    };
    wait("x.com\ny.com\n*.blogspot.*\n*.adult\n*.porn\n*.sex\n*.xxx\n").await;
    // dnscrypt-proxy.toml est écrit en dernier, après les listes
    let toml_path = d.dir.join("dns/collegien/dnscrypt-proxy.toml");
    for _ in 0..200 {
        if toml_path.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let toml = std::fs::read_to_string(&toml_path).unwrap();
    assert!(toml.contains("listen_addresses = [\"127.0.0.10:226\""));

    let (mut c, _) = connect(&d.socket()).await;
    let mut tries = 0..200;
    let st = loop {
        let Response::Status(st) = c.call(&Request::Status).await.unwrap() else {
            panic!()
        };
        // l'état suit de peu l'écriture des fichiers
        if st.dns.applied.is_some() || tries.next().is_none() {
            break st;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    };
    assert!(st.dns.wanted);
    // 34 catégories dans le profil par défaut, une seule téléchargée ici
    assert_eq!(st.dns.blocked, 7);
    assert_eq!(st.dns.missing.len(), 33);

    let Response::Config {
        mut config,
        revision,
    } = c.call(&Request::GetConfig).await.unwrap()
    else {
        panic!()
    };
    profile(&mut config).blacklist = vec!["adult".into()];
    profile(&mut config).blocked_domains = vec!["perso.fr".into()];
    assert!(matches!(
        c.call(&Request::SetConfig { config, revision })
            .await
            .unwrap(),
        Response::Saved { .. }
    ));
    wait("x.com\ny.com\nperso.fr\n*.blogspot.*\n*.adult\n*.porn\n*.sex\n*.xxx\n").await;
}

/// Une catégorie disparue des listes ne bloque pas l'enregistrement des autres réglages.
#[tokio::test]
async fn categorie_disparue() {
    let d = Daemon::start("categorie", true).await;
    let text = std::fs::read_to_string(d.config_file()).unwrap();
    let text = text.replace("blacklist = [", "blacklist = [\n    \"ossi\",");
    std::fs::write(d.config_file(), text).unwrap();
    let (mut c, _) = connect(&d.socket()).await;
    let Response::Config {
        mut config,
        revision,
    } = c.call(&Request::GetConfig).await.unwrap()
    else {
        panic!()
    };
    assert!(profile(&mut config).blacklist.contains(&"ossi".to_owned()));
    config.updates.interval_days = 3;
    let saved = c
        .call(&Request::SetConfig {
            config: config.clone(),
            revision,
        })
        .await
        .unwrap();
    let Response::Saved { revision } = saved else {
        panic!("{saved:?}")
    };
    // une autre catégorie inconnue reste refusée
    profile(&mut config).blacklist.push("inconnue".into());
    let refused = Request::CheckConfig {
        config: config.clone(),
    };
    assert!(matches!(
        c.call(&refused).await.unwrap(),
        Response::Invalid { issues } if issues.len() == 1
    ));
    // une fois retirée, elle ne revient pas
    profile(&mut config).blacklist = vec!["adult".into()];
    let saved = c.call(&Request::SetConfig { config, revision }).await;
    assert!(matches!(saved, Ok(Response::Saved { .. })));
}
