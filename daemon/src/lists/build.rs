//! Construction d'une génération de listes : archive de Toulouse, catégories
//! générées à partir de sources publiques, catégories livrées avec KidWarden.
//!
//! Disposition du dossier des listes :
//!
//! ```text
//! current -> gen-1766357000        lien changé d'un coup (rename) : jamais à moitié
//! gen-1766357000/index.json        catégories, nombre d'entrées, empreinte des sources
//! gen-1766357000/<catégorie>/domains, ipv4, ipv6
//! cache/<catégorie>.txt            dernière version valable d'une source complémentaire
//! state.json                       dates et erreur de la dernière mise à jour
//! ```

use super::fetch;
use crate::texts as t;
use kidwarden_core::config::RENAMED;
use kidwarden_core::i18n::Text;
use kidwarden_core::lists::{Entry, Index, ListCategory, Source, classify};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

/// Plus grande taille décompressée lue dans l'archive.
const MAX_UNPACKED: u64 = 4 << 30;
/// Version du format des listes : la changer force une reconstruction.
const FORMAT: &str = "kidwarden-lists-2";

/// Catégories livrées avec KidWarden (dossier daemon/builtin, repris de src/share/blacklists de CTparental).
pub const BUILTIN: &[(&str, bool, &str)] = &[
    (
        "adultsearchengine",
        false,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/builtin/adultsearchengine/domains"
        )),
    ),
    (
        "kidwarden_pub",
        false,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/builtin/kidwarden_pub/domains"
        )),
    ),
    (
        "kidwarden_systeme",
        true,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/builtin/kidwarden_systeme/domains"
        )),
    ),
];

/// Source publique d'une catégorie générée (reprise de CTblgen).
pub struct Generated {
    pub name: &'static str,
    /// En dessous, la réponse est jugée anormale (page d'erreur, format changé).
    pub min: usize,
    pub urls: &'static [&'static str],
    pub format: Format,
}

pub enum Format {
    /// Une entrée par ligne, commentaires « # ».
    Lines,
    /// Résumé Onionoo des relais Tor : {"relays":[{"a":["IPv4","[IPv6]"]}]}.
    Onionoo,
}

pub const GENERATED: &[Generated] = &[
    Generated {
        name: "ct_doh_dot_doq",
        min: 500,
        urls: &[
            "https://raw.githubusercontent.com/dibdot/DoH-IP-blocklists/master/doh-domains.txt",
            "https://raw.githubusercontent.com/dibdot/DoH-IP-blocklists/master/doh-ipv4.txt",
            "https://raw.githubusercontent.com/dibdot/DoH-IP-blocklists/master/doh-ipv6.txt",
        ],
        format: Format::Lines,
    },
    Generated {
        name: "pgl_yoyo_org",
        min: 1000,
        urls: &[
            "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=nohtml&showintro=0&mimetype=plaintext",
        ],
        format: Format::Lines,
    },
    Generated {
        name: "tor_nodes",
        min: 1000,
        urls: &["https://onionoo.torproject.org/summary?running=true"],
        format: Format::Onionoo,
    },
];

impl Generated {
    /// Télécharge et rend les entrées, une par ligne, triées et sans doublons.
    pub fn fetch(&self, agent: &ureq::Agent) -> Result<String, Text> {
        let mut entries = Vec::new();
        for url in self.urls {
            let body = fetch::http_get(agent, url)?;
            match self.format {
                Format::Lines => entries.extend(
                    body.lines()
                        .map(|l| l.split('#').next().unwrap_or("").trim().to_owned())
                        .filter(|l| !l.is_empty()),
                ),
                Format::Onionoo => entries.extend(onionoo_addresses(&body)?),
            }
        }
        self.finish(entries)
    }

    fn finish(&self, mut entries: Vec<String>) -> Result<String, Text> {
        entries.sort();
        entries.dedup();
        if entries.len() < self.min {
            return Err(t::too_few_entries(entries.len(), self.min));
        }
        Ok(entries.join("\n") + "\n")
    }
}

fn onionoo_addresses(body: &str) -> Result<Vec<String>, Text> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|e| t::onionoo_unreadable(&e.to_string()))?;
    let relays = v["relays"].as_array().ok_or_else(t::onionoo_no_relays)?;
    Ok(relays
        .iter()
        .filter_map(|r| r["a"].as_array())
        .flatten()
        .filter_map(|a| a.as_str())
        .map(|a| a.trim_matches(|c| c == '[' || c == ']').to_owned())
        .collect())
}

/// Empreinte de tout ce qui entre dans une génération.
pub fn fingerprint(toulouse_md5: &str, generated: &[(String, String)]) -> String {
    use md5::{Digest, Md5};
    let mut h = Md5::new();
    for part in [FORMAT, toulouse_md5] {
        h.update(part.as_bytes());
        h.update(b"\0");
    }
    for (name, text) in generated {
        h.update(name.as_bytes());
        h.update(b"\0");
        h.update(text.as_bytes());
        h.update(b"\0");
    }
    for (name, white, text) in BUILTIN {
        h.update(format!("{name}{white}").as_bytes());
        h.update(text.as_bytes());
    }
    fetch::hex(&h.finalize())
}

/// Nom de catégorie sûr comme nom de dossier.
fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && !n.starts_with('.')
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// Écrit domains, ipv4 et ipv6 d'une catégorie à partir de lignes brutes.
fn write_category(dir: &Path, input: impl Read) -> std::io::Result<(u64, u64, u64)> {
    fs::create_dir_all(dir)?;
    let mut out = [
        BufWriter::new(File::create(dir.join("domains"))?),
        BufWriter::new(File::create(dir.join("ipv4"))?),
        BufWriter::new(File::create(dir.join("ipv6"))?),
    ];
    let mut counts = [0u64; 3];
    let mut reader = BufReader::new(input);
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let Ok(text) = std::str::from_utf8(&line) else {
            continue;
        };
        let (i, value) = match classify(text) {
            Some(Entry::Domain(d)) => (0, d),
            Some(Entry::Ipv4(a)) => (1, a),
            Some(Entry::Ipv6(a)) => (2, a),
            None => continue,
        };
        out[i].write_all(value.as_bytes())?;
        out[i].write_all(b"\n")?;
        counts[i] += 1;
    }
    for w in &mut out {
        w.flush()?;
    }
    Ok((counts[0], counts[1], counts[2]))
}

/// Usages d'une catégorie (liste noire, liste blanche), d'après son fichier
/// `usage` : « black », « white » ou les deux ; rien = liste noire.
fn usage(text: &str) -> (bool, bool) {
    let white = text.contains("white");
    (text.contains("black") || !white, white)
}

fn category(
    name: &str,
    (blacklist, whitelist): (bool, bool),
    source: Source,
    c: (u64, u64, u64),
) -> ListCategory {
    ListCategory {
        name: name.to_owned(),
        blacklist,
        whitelist,
        source,
        domains: c.0,
        ipv4: c.1,
        ipv6: c.2,
    }
}

/// Lit l'archive de Toulouse : blacklists/<catégorie>/domains et usage.
/// Les catégories en lien symbolique (alias) sont ignorées, comme avant.
pub fn unpack_toulouse(archive: &Path, staging: &Path) -> Result<Vec<ListCategory>, Text> {
    let err = |e: std::io::Error| t::toulouse_archive().colon(e);
    let gz = flate2::read::GzDecoder::new(BufReader::new(File::open(archive).map_err(err)?));
    let mut tar = tar::Archive::new(gz.take(MAX_UNPACKED));
    let mut counts: BTreeMap<String, (u64, u64, u64)> = BTreeMap::new();
    let mut white: BTreeMap<String, (bool, bool)> = BTreeMap::new();
    for entry in tar.entries().map_err(err)? {
        let mut entry = entry.map_err(err)?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path().map_err(err)?.into_owned();
        let parts: Vec<_> = path.iter().filter_map(|p| p.to_str()).collect();
        let [_, cat, file] = parts.as_slice() else {
            continue;
        };
        if !valid_name(cat) {
            continue;
        }
        match *file {
            "domains" => {
                let c = write_category(&staging.join(cat), &mut entry).map_err(err)?;
                counts.insert(cat.to_string(), c);
            }
            "usage" => {
                let mut usage = String::new();
                let _ = (&mut entry).take(4096).read_to_string(&mut usage);
                white.insert(cat.to_string(), self::usage(&usage));
            }
            _ => {}
        }
    }
    if counts.is_empty() {
        return Err(t::toulouse_empty());
    }
    Ok(counts
        .into_iter()
        .map(|(name, c)| {
            let w = white.get(&name).copied().unwrap_or((true, false));
            category(&name, w, Source::Toulouse, c)
        })
        .collect())
}

/// Reprend les catégories de Toulouse de la génération en service (liens durs).
fn reuse_toulouse(
    current: &Path,
    index: &Index,
    staging: &Path,
) -> Result<Vec<ListCategory>, Text> {
    let mut out = Vec::new();
    for c in index
        .categories
        .iter()
        .filter(|c| c.source == Source::Toulouse)
    {
        let (from, to) = (current.join(&c.name), staging.join(&c.name));
        fs::create_dir_all(&to).map_err(|e| Text::ctx(to.display(), e))?;
        for f in ["domains", "ipv4", "ipv6"] {
            if fs::hard_link(from.join(f), to.join(f)).is_err() {
                fs::copy(from.join(f), to.join(f))
                    .map_err(|e| Text::ctx(from.join(f).display(), e))?;
            }
        }
        out.push(c.clone());
    }
    Ok(out)
}

/// Ce qui fournit les catégories de Toulouse d'une nouvelle génération.
pub enum Toulouse<'a> {
    /// Archive téléchargée.
    Archive(&'a Path),
    /// Inchangée : reprise de la génération en service.
    Reuse(&'a Path, &'a Index),
}

fn io(p: &Path) -> impl Fn(std::io::Error) -> Text + '_ {
    move |e| Text::ctx(p.display(), e)
}

/// Construit une génération complète et la met en service.
pub fn build(
    dir: &Path,
    toulouse: Toulouse<'_>,
    toulouse_md5: &str,
    generated: &[(String, String)],
    now: u64,
) -> Result<Index, Text> {
    let name = format!("gen-{now}");
    let staging = dir.join(format!(".{name}.tmp"));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(io(&staging))?;

    let mut cats: BTreeMap<String, ListCategory> = BTreeMap::new();
    let base = match toulouse {
        Toulouse::Archive(a) => unpack_toulouse(a, &staging),
        Toulouse::Reuse(cur, idx) => reuse_toulouse(cur, idx, &staging),
    };
    let base = base.inspect_err(|_| {
        let _ = fs::remove_dir_all(&staging);
    })?;
    cats.extend(base.into_iter().map(|c| (c.name.clone(), c)));

    let extra = generated
        .iter()
        .map(|(n, t)| (n.as_str(), false, Source::Generated, t.as_str()))
        .chain(
            BUILTIN
                .iter()
                .map(|(n, w, t)| (*n, *w, Source::Builtin, *t)),
        );
    for (n, w, source, text) in extra {
        let d = staging.join(n);
        let _ = fs::remove_dir_all(&d);
        let c = write_category(&d, text.as_bytes()).map_err(io(&d))?;
        cats.insert(n.to_owned(), category(n, (!w, w), source, c));
    }

    let index = Index {
        created: now,
        fingerprint: fingerprint(toulouse_md5, generated),
        toulouse_md5: Some(toulouse_md5.to_owned()),
        categories: cats.into_values().collect(),
    };
    let ipath = staging.join("index.json");
    fs::write(
        &ipath,
        serde_json::to_vec_pretty(&index).expect("index sérialisable"),
    )
    .map_err(io(&ipath))?;

    let target = dir.join(&name);
    let _ = fs::remove_dir_all(&target);
    fs::rename(&staging, &target).map_err(io(&target))?;
    switch_current(dir, &name)?;
    cleanup(dir, &name);
    Ok(index)
}

/// Remplace le lien `current` d'un seul coup.
fn switch_current(dir: &Path, name: &str) -> Result<(), Text> {
    let tmp = dir.join(".current.tmp");
    let _ = fs::remove_file(&tmp);
    std::os::unix::fs::symlink(name, &tmp).map_err(|e| Text::ctx(tmp.display(), e))?;
    fs::rename(&tmp, dir.join("current")).map_err(|e| Text::ctx(dir.display(), e))?;
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// Supprime les anciennes générations et les restes d'une construction interrompue.
pub fn cleanup(dir: &Path, keep: &str) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let old_gen = n.starts_with("gen-") && n != keep;
        let leftover = n.starts_with(".gen-") || n == ".blacklists.tar.gz";
        if old_gen || leftover {
            let p: PathBuf = e.path();
            let _ = if p.is_dir() {
                fs::remove_dir_all(&p)
            } else {
                fs::remove_file(&p)
            };
        }
    }
}

/// Index de la génération en service.
pub fn current_index(dir: &Path) -> Option<Index> {
    let text = fs::read(dir.join("current/index.json")).ok()?;
    serde_json::from_slice(&text).ok()
}

/// Listes construites avant le renommage de catégories : mises aux nouveaux noms sur
/// place, sans attendre la prochaine mise à jour. Reprend si elle a été interrompue.
pub fn rename_categories(dir: &Path, index: &mut Index) -> std::io::Result<()> {
    let current = dir.join("current");
    let mut changed = false;
    for (old, new) in RENAMED {
        let Some(c) = index.categories.iter_mut().find(|c| c.name == old) else {
            continue;
        };
        if current.join(old).is_dir() {
            fs::rename(current.join(old), current.join(new))?;
        }
        new.clone_into(&mut c.name);
        changed = true;
    }
    if changed {
        index.categories.sort_by(|a, b| a.name.cmp(&b.name));
        write_index(&current, index)?;
    }
    Ok(())
}

fn write_index(current: &Path, index: &Index) -> std::io::Result<()> {
    let tmp = current.join(".index.json.tmp");
    fs::write(
        &tmp,
        serde_json::to_vec_pretty(index).expect("index sérialisable"),
    )?;
    fs::rename(&tmp, current.join("index.json"))
}

/// Catégories livrées avec KidWarden, quand une nouvelle version les a changées : mises à
/// jour sur place, sans réseau ni attente de la prochaine mise à jour des listes.
pub fn refresh_builtin(dir: &Path, index: &mut Index) -> std::io::Result<()> {
    const FILES: [&str; 3] = ["domains", "ipv4", "ipv6"];
    let current = dir.join("current");
    let tmp = current.join(".builtin.tmp");
    let mut changed = false;
    for (name, _, text) in BUILTIN {
        let Some(c) = index
            .categories
            .iter_mut()
            .find(|c| c.name == *name && c.source == Source::Builtin)
        else {
            continue;
        };
        let _ = fs::remove_dir_all(&tmp);
        let (domains, ipv4, ipv6) = write_category(&tmp, text.as_bytes())?;
        for f in FILES {
            if fs::read(tmp.join(f))? != fs::read(current.join(name).join(f)).unwrap_or_default() {
                fs::create_dir_all(current.join(name))?;
                fs::rename(tmp.join(f), current.join(name).join(f))?;
            }
        }
        if (c.domains, c.ipv4, c.ipv6) != (domains, ipv4, ipv6) {
            (c.domains, c.ipv4, c.ipv6) = (domains, ipv4, ipv6);
            changed = true;
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    if changed {
        write_index(&current, index)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kidwarden-lists-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Archive au format de Toulouse.
    fn archive(dir: &Path) -> PathBuf {
        let path = dir.join("blacklists.tar.gz");
        let gz = flate2::write::GzEncoder::new(
            File::create(&path).unwrap(),
            flate2::Compression::fast(),
        );
        let mut b = tar::Builder::new(gz);
        let mut add = |p: &str, data: &str| {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, p, data.as_bytes()).unwrap();
        };
        add(
            "blacklists/adult/domains",
            "porn.example\n1.2.3.4\n2001:db8::1\nx.blogspot.com\nbad name\n",
        );
        add("blacklists/adult/usage", "black\n");
        add("blacklists/liste_bu/domains", "univ.example\n");
        add("blacklists/liste_bu/usage", "white\n");
        add("blacklists/chat/domains", "chat.example\n");
        add("blacklists/chat/usage", "# commentaire\nblack\nwhite\n");
        add("blacklists/liste_bu/urls", "univ.example/page\n");
        add("blacklists/README", "texte\n");
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        h.set_cksum();
        b.append_link(&mut h, "blacklists/porn", "adult").unwrap();
        b.into_inner().unwrap().finish().unwrap();
        path
    }

    #[test]
    fn generation_complete_puis_reprise() {
        let d = tmp("build");
        let lists = d.join("lists");
        fs::create_dir_all(&lists).unwrap();
        let a = archive(&d);
        let generated = vec![(
            "tor_nodes".to_string(),
            "5.6.7.8\n2001:db8::2\n".to_string(),
        )];

        let idx = build(&lists, Toulouse::Archive(&a), "m1", &generated, 100).unwrap();
        let names: Vec<_> = idx.categories.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "adult",
                "adultsearchengine",
                "chat",
                "kidwarden_pub",
                "kidwarden_systeme",
                "liste_bu",
                "tor_nodes"
            ]
        );
        let adult = &idx.categories[0];
        assert_eq!((adult.domains, adult.ipv4, adult.ipv6), (1, 1, 1));
        assert_eq!(adult.source, Source::Toulouse);
        let usages: Vec<_> = idx
            .categories
            .iter()
            .map(|c| (c.name.as_str(), c.blacklist, c.whitelist))
            .collect();
        assert!(usages.contains(&("adult", true, false)));
        assert!(usages.contains(&("liste_bu", false, true)));
        assert!(usages.contains(&("chat", true, true)), "les deux usages");
        assert!(usages.contains(&("kidwarden_systeme", false, true)));
        let cur = lists.join("current");
        assert_eq!(
            fs::read_to_string(cur.join("adult/domains")).unwrap(),
            "porn.example\n"
        );
        assert_eq!(
            fs::read_to_string(cur.join("tor_nodes/ipv6")).unwrap(),
            "2001:db8::2\n"
        );
        assert_eq!(current_index(&lists).unwrap(), idx);

        // deuxième génération : Toulouse repris, source complémentaire changée
        let generated2 = vec![("tor_nodes".to_string(), "9.9.9.9\n".to_string())];
        let idx2 = build(&lists, Toulouse::Reuse(&cur, &idx), "m1", &generated2, 200).unwrap();
        assert_ne!(idx2.fingerprint, idx.fingerprint);
        assert_eq!(fs::read_link(&cur).unwrap(), PathBuf::from("gen-200"));
        assert!(
            !lists.join("gen-100").exists(),
            "ancienne génération supprimée"
        );
        assert_eq!(
            fs::read_to_string(cur.join("adult/ipv4")).unwrap(),
            "1.2.3.4\n"
        );
        assert_eq!(
            fs::read_to_string(cur.join("tor_nodes/ipv4")).unwrap(),
            "9.9.9.9\n"
        );
        let _ = fs::remove_dir_all(&d);
    }

    /// Listes construites par la 0.1.0-rc.6 ou avant, y compris après une coupure entre
    /// le renommage d'un dossier et l'écriture de l'index.
    #[test]
    fn anciens_noms_sur_le_disque() {
        let d = tmp("rename");
        let lists = d.join("lists");
        fs::create_dir_all(&lists).unwrap();
        let a = archive(&d);
        let idx = build(&lists, Toulouse::Archive(&a), "m1", &[], 100).unwrap();
        let cur = lists.join("current");

        for interrupted in [false, true] {
            let mut old = idx.clone();
            for (was, new) in RENAMED {
                old.categories
                    .iter_mut()
                    .find(|c| c.name == new)
                    .unwrap()
                    .name = was.to_owned();
                if !(interrupted && was == "ctparental") {
                    fs::rename(cur.join(new), cur.join(was)).unwrap();
                }
            }
            fs::write(
                cur.join("index.json"),
                serde_json::to_vec_pretty(&old).unwrap(),
            )
            .unwrap();

            rename_categories(&lists, &mut old).unwrap();
            assert_eq!(old, idx);
            assert_eq!(current_index(&lists).unwrap(), idx);
            for (was, new) in RENAMED {
                assert!(!cur.join(was).exists());
                assert!(cur.join(new).join("domains").is_file());
            }
        }
        let _ = fs::remove_dir_all(&d);
    }

    /// Listes construites par une version dont les catégories livrées étaient différentes.
    #[test]
    fn categories_livrees_rafraichies() {
        let d = tmp("builtin");
        let lists = d.join("lists");
        fs::create_dir_all(&lists).unwrap();
        let a = archive(&d);
        let idx = build(&lists, Toulouse::Archive(&a), "m1", &[], 100).unwrap();
        let cur = lists.join("current");
        let file = cur.join("adultsearchengine/domains");
        let wanted = fs::read_to_string(&file).unwrap();
        assert!(wanted.contains("\nstartpage.com\n"));

        fs::write(&file, "baidu.com\n").unwrap();
        let mut old = idx.clone();
        let c = old
            .categories
            .iter_mut()
            .find(|c| c.name == "adultsearchengine");
        c.unwrap().domains = 1;
        refresh_builtin(&lists, &mut old).unwrap();
        assert_eq!(old, idx);
        assert_eq!(current_index(&lists).unwrap(), idx);
        assert_eq!(fs::read_to_string(&file).unwrap(), wanted);
        assert!(!cur.join(".builtin.tmp").exists());
        assert_eq!(
            fs::read_to_string(cur.join("adult/domains")).unwrap(),
            "porn.example\n"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn archive_invalide() {
        let d = tmp("bad");
        let a = d.join("x.tar.gz");
        fs::write(&a, b"pas une archive").unwrap();
        let lists = d.join("lists");
        fs::create_dir_all(&lists).unwrap();
        assert!(build(&lists, Toulouse::Archive(&a), "m", &[], 1).is_err());
        assert!(!lists.join("current").exists());
        assert_eq!(fs::read_dir(&lists).unwrap().count(), 0, "rien ne reste");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn sources_complementaires() {
        let body = r#"{"relays":[{"n":"a","a":["1.2.3.4","[2001:db8::5]"]},{"n":"b"}]}"#;
        assert_eq!(onionoo_addresses(body).unwrap(), ["1.2.3.4", "2001:db8::5"]);
        let g = &GENERATED[0];
        assert!(g.finish(vec!["a.com".into()]).is_err());
        let many: Vec<String> = (0..600).map(|i| format!("d{i}.com")).collect();
        assert_eq!(g.finish(many).unwrap().lines().count(), 600);
    }
}
