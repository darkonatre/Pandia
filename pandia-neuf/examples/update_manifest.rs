//! Outil de distribution du canal de mise à jour réseau,
//! jamais livré dans le paquet : génération de la paire
//! Ed25519, construction du manifeste depuis un paquet
//! assemblé par `packaging/package.ps1`, signature.
//!
//! ```text
//! cargo run --example update_manifest -- keygen <cle-privee.hex>
//! cargo run --example update_manifest -- manifest <dossier-paquet> <stable|beta> <prefixe/> <jours> <manifeste.txt>
//! cargo run --example update_manifest -- sign <cle-privee.hex> <manifeste.txt>
//! ```
//!
//! La clé privée est écrite une seule fois, en création
//! exclusive (jamais d'écrasement), permissions 0600
//! sous Unix et avertissement explicite sous Windows :
//! elle ne doit jamais entrer dans le dépôt, le paquet
//! ni le serveur. Seule la clé publique affichée par
//! `keygen` est embarquée
//! (`install::UPDATE_PUBLIC_KEY_HEX`) ou configurée dans
//! les réglages. Le manifeste est validé avec les mêmes
//! règles que le client (préfixe, bornes, sommes
//! internes) avant signature, et le manifeste signé est
//! revérifié par le chemin client avant écriture :
//! jamais un manifeste né refusé, jamais d'écrasement
//! silencieux d'un manifeste existant.

use std::io::Write;
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signer, SigningKey};
use pandia_neuf::install::{UpdateChannel, Version};
use pandia_neuf::update_network::{
    build_manifest_text, decode_hex, encode_hex, now_unix, parse_and_verify, sha256_hex,
    valid_base, CheckOutcome, ManifestFile, NetworkConfig, MAX_FILE_BYTES,
    MAX_MANIFEST_BYTES, MAX_TOTAL_BYTES, OPTIONAL_PACKAGE_FILE,
};
use pandia_neuf::update_trigger::{parse_package_version, REQUIRED_PACKAGE_FILES};
use sha2::{Digest, Sha256};

fn fail(message: &str) -> ! {
    eprintln!("update_manifest : {message}");
    std::process::exit(2);
}

/// Refuse un lien symbolique là où un vrai fichier est
/// attendu (clé privée, manifeste, fichier du paquet) :
/// signer ou lire à travers un lien détourné n'est
/// jamais voulu.
fn refuse_symlink(path: &Path, what: &str) {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            fail(&format!("{what} est un lien symbolique : refusé"));
        }
    }
}

fn read_signing_key(path: &str) -> SigningKey {
    refuse_symlink(Path::new(path), "la clé privée");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            if meta.permissions().mode() & 0o077 != 0 {
                eprintln!(
                    "update_manifest : AVERTISSEMENT, la clé privée {path} est lisible par d'autres comptes (permissions {:o}) : restreins-la (chmod 600).",
                    meta.permissions().mode() & 0o777
                );
            }
        }
    }
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| fail(&format!("clé privée illisible ({e})")));
    let mut seed: [u8; 32] = decode_hex(text.trim())
        .filter(|b| b.len() == 32)
        .and_then(|b| b.try_into().ok())
        .unwrap_or_else(|| fail("clé privée illisible (64 hexadécimaux attendus)"));
    let key = SigningKey::from_bytes(&seed);
    seed.fill(0);
    key
}

/// Vrai si un ancêtre du chemin contient un `.git` :
/// écrire la clé privée dans un dépôt, même non encore
/// commitée, est le chemin le plus court vers sa fuite.
fn inside_git_repo(path: &Path) -> bool {
    let absolute: PathBuf = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_default()
            .join(path)
    };
    let mut dir = absolute.parent().map(Path::to_path_buf);
    while let Some(current) = dir {
        if current.join(".git").exists() {
            return true;
        }
        dir = current.parent().map(Path::to_path_buf);
    }
    false
}

fn keygen(path: &str) {
    if inside_git_repo(Path::new(path)) {
        fail(
            "clé privée refusée dans un dépôt Git : choisis un dossier hors dépôt, hors paquet, hors serveur",
        );
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).unwrap_or_else(|_| fail("aléa système indisponible"));
    let key = SigningKey::from_bytes(&seed);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).unwrap_or_else(|e| {
        fail(&format!(
            "clé privée non écrite ({e}) : fichier existant jamais écrasé"
        ))
    });
    let written = file.write_all(format!("{}\n", encode_hex(&seed)).as_bytes());
    seed.fill(0);
    written.unwrap_or_else(|e| fail(&format!("clé privée non écrite ({e})")));
    file.sync_all()
        .unwrap_or_else(|e| fail(&format!("clé privée non consolidée ({e})")));
    println!(
        "Clé publique à embarquer/configurer : {}",
        encode_hex(key.verifying_key().as_bytes())
    );
    println!(
        "Clé privée écrite dans {path} : à garder hors dépôt, hors paquet, hors serveur, avec une copie de secours hors ligne."
    );
    #[cfg(windows)]
    println!(
        "Windows : restreins l'accès au fichier à ton seul compte (clic droit > Propriétés > Sécurité), l'outil ne peut pas le faire à ta place."
    );
    #[cfg(unix)]
    println!("Permissions posées à 0600 (ton compte seul).");
}

/// Lit un fichier du paquet borné et sans lien, comme le
/// client le jugera.
fn read_package_file(dir: &Path, name: &str) -> Vec<u8> {
    let path = dir.join(name);
    refuse_symlink(&path, name);
    let meta = std::fs::metadata(&path)
        .unwrap_or_else(|e| fail(&format!("fichier du paquet absent : {name} ({e})")));
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_FILE_BYTES {
        fail(&format!(
            "fichier du paquet hors bornes : {name} ({} octets)",
            meta.len()
        ));
    }
    std::fs::read(&path)
        .unwrap_or_else(|e| fail(&format!("fichier du paquet illisible : {name} ({e})")))
}

fn manifest(args: &[String]) {
    let dir = Path::new(&args[1]);
    refuse_symlink(dir, "le dossier du paquet");
    let channel = match args[2].as_str() {
        "stable" => UpdateChannel::Stable,
        "beta" => UpdateChannel::Beta,
        _ => fail("canal attendu : stable ou beta"),
    };
    // Préfixe validé par la règle exacte du client :
    // vide (fichiers à côté du manifeste) ou relatif
    // terminé par `/`, jamais absolu ni `..`.
    let base = if args[3] == "-" { String::new() } else { args[3].clone() };
    if !valid_base(&base) {
        fail(
            "préfixe refusé par le client : vide (« - ») ou relatif terminé par / sans .. (ex. files/)",
        );
    }
    let days: u64 = args[4]
        .parse()
        .unwrap_or_else(|_| fail("durée en jours illisible"));
    if days == 0 || days > 400 {
        fail("durée hors bornes (1 à 400 jours)");
    }
    let output = Path::new(&args[5]);
    refuse_symlink(output, "le manifeste de sortie");
    if output.exists() {
        fail("manifeste de sortie déjà présent : jamais écrasé, choisis un autre nom ou retire-le toi-même");
    }
    if output
        .canonicalize()
        .ok()
        .zip(dir.canonicalize().ok())
        .map(|(out, package)| out.starts_with(package))
        .unwrap_or(false)
        || args[5].starts_with(&args[1])
    {
        fail("manifeste de sortie dans le dossier du paquet : refusé");
    }
    let version_text = String::from_utf8(read_package_file(dir, "VERSION.txt"))
        .unwrap_or_else(|_| fail("VERSION.txt du paquet illisible"));
    let version = parse_package_version(&version_text)
        .unwrap_or_else(|| fail("VERSION.txt du paquet illisible"));
    if !channel.accepts(&version) {
        fail("préversion refusée en canal stable");
    }
    let mut names: Vec<&str> = REQUIRED_PACKAGE_FILES.to_vec();
    if dir.join(OPTIONAL_PACKAGE_FILE).is_file() {
        names.push(OPTIONAL_PACKAGE_FILE);
    }
    let mut files = Vec::new();
    let mut contents: Vec<(String, Vec<u8>)> = Vec::new();
    for name in names {
        let content = read_package_file(dir, name);
        files.push(ManifestFile {
            name: name.to_string(),
            size: content.len() as u64,
            sha256: Sha256::digest(&content).into(),
        });
        contents.push((name.to_string(), content));
    }
    if files.iter().map(|f| f.size).sum::<u64>() > MAX_TOTAL_BYTES {
        fail("paquet trop gros pour le client");
    }
    // Sommes internes exactement concordantes, comme le
    // client les exigera après téléchargement.
    let sums = contents
        .iter()
        .find(|(name, _)| name == "SHA256SUMS.txt")
        .map(|(_, content)| String::from_utf8_lossy(content).to_string())
        .unwrap_or_default();
    let mut expected: Vec<String> = files
        .iter()
        .filter(|file| file.name != "SHA256SUMS.txt")
        .map(|file| format!("{}  {}", encode_hex(&file.sha256), file.name))
        .collect();
    let mut actual: Vec<String> = sums
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    expected.sort();
    actual.sort();
    if actual != expected {
        fail("SHA256SUMS.txt du paquet incohérent avec ses fichiers : régénère le paquet");
    }
    // Notes reprises du paquet, mêmes bornes que le client.
    let notes = std::fs::read_to_string(dir.join(OPTIONAL_PACKAGE_FILE))
        .map(|text| pandia_neuf::update_trigger::parse_release_notes(&text, &version))
        .unwrap_or_default();
    if notes.len() > 8 {
        fail("trop de notes de version pour le manifeste (8 maximum)");
    }
    let issued = now_unix();
    let text = build_manifest_text(
        &version,
        channel,
        issued,
        issued + days * 86_400,
        &base,
        &notes,
        &files,
    );
    if text.len() as u64 > MAX_MANIFEST_BYTES {
        fail("manifeste trop gros pour le client");
    }
    // Création exclusive : jamais d'écrasement, même si
    // le fichier est apparu depuis le contrôle ci-dessus.
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .unwrap_or_else(|e| fail(&format!("manifeste non écrit ({e})")));
    file.write_all(text.as_bytes())
        .unwrap_or_else(|e| fail(&format!("manifeste non écrit ({e})")));
    println!(
        "Manifeste {} écrit ({} fichiers, empreinte {}) : à signer avec sign.",
        args[5],
        files.len(),
        sha256_hex(text.as_bytes())
    );
}

fn sign(args: &[String]) {
    let key = read_signing_key(&args[1]);
    let path = Path::new(&args[2]);
    refuse_symlink(path, "le manifeste");
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| fail(&format!("manifeste illisible ({e})")));
    if text.len() as u64 > MAX_MANIFEST_BYTES {
        fail("manifeste trop gros pour le client");
    }
    if text.contains("\nsignature: ") || text.starts_with("signature: ") {
        fail("manifeste déjà signé : régénérer plutôt que re-signer");
    }
    if !text.starts_with("pandia-update-manifest 1\n") {
        fail("manifeste illisible : en-tête pandia-update-manifest 1 absent");
    }
    // Canal lu dans le manifeste pour la revérification
    // client ci-dessous ; absent ou inconnu = refus avant
    // signature, pas après publication.
    let channel = text
        .lines()
        .find_map(|line| line.strip_prefix("channel: "))
        .and_then(|value| match value {
            "stable" => Some(UpdateChannel::Stable),
            "beta" => Some(UpdateChannel::Beta),
            _ => None,
        })
        .unwrap_or_else(|| fail("canal du manifeste absent ou inconnu"));
    let text = if text.ends_with('\n') {
        text
    } else {
        format!("{text}\n")
    };
    let signature = key.sign(text.as_bytes());
    let signed = format!("{text}signature: {}\n", encode_hex(&signature.to_bytes()));
    // Revérification par le chemin exact du client avant
    // écriture : signature, champs, bornes, dates, canal.
    // Version actuelle fictive 0.0.0 : seule la validité
    // du manifeste est jugée, pas une proposition réelle.
    let config = NetworkConfig::resolve(
        "https://manifeste.exemple.invalid/stable.txt",
        channel,
        &encode_hex(key.verifying_key().as_bytes()),
    );
    let current = Version::parse("0.0.0").expect("version fictive");
    match parse_and_verify(signed.as_bytes(), &config, &current, now_unix()) {
        Ok(CheckOutcome::Available(_)) => {}
        Ok(_) => fail("manifeste refusé par le client (canal ou préversion) : non signé"),
        Err(reason) => fail(&format!("manifeste refusé par le client : {reason}")),
    }
    // Écriture atomique par fichier temporaire voisin
    // exclusif puis renommage : jamais de manifeste
    // tronqué si l'outil est interrompu.
    let temp = path.with_extension(format!("txt.signe-{}", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .unwrap_or_else(|e| fail(&format!("manifeste signé non écrit ({e})")));
    file.write_all(signed.as_bytes())
        .unwrap_or_else(|e| fail(&format!("manifeste signé non écrit ({e})")));
    file.sync_all()
        .unwrap_or_else(|e| fail(&format!("manifeste signé non consolidé ({e})")));
    drop(file);
    std::fs::rename(&temp, path).unwrap_or_else(|e| {
        let _ = std::fs::remove_file(&temp);
        fail(&format!("manifeste signé non mis en place ({e})"))
    });
    println!("Manifeste signé et revérifié par le chemin client : {}", args[2]);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("keygen") if args.len() == 2 => keygen(&args[1]),
        Some("manifest") if args.len() == 6 => manifest(&args),
        Some("sign") if args.len() == 3 => sign(&args),
        _ => fail(
            "usage : keygen <cle-privee.hex> | manifest <paquet> <stable|beta> <prefixe/> <jours> <manifeste.txt> | sign <cle-privee.hex> <manifeste.txt>",
        ),
    }
}
