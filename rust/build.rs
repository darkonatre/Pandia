fn main() {
    materialize_panda("panda_transparent.b64.txt", "panda_transparent.png");
    materialize_panda("panda_icon.b64.txt", "panda_icon.png");
    slint_build::compile("ui/app.slint").expect("compilation Slint");

    // Hash court du commit compilé, affiché à côté de la version :
    // l'utilisateur sait exactement quelle version tourne.
    let hash = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "inconnu".into());
    println!("cargo:rustc-env=PANDIA_GIT_HASH={hash}");
    println!("cargo:rerun-if-changed=../.git/HEAD");
    println!("cargo:rerun-if-changed=../.git/refs/heads/main");

    embed_windows_icon();
}

/// Icône panda de l'exécutable Windows (explorateur, barre des
/// tâches, raccourci Bureau).
///
/// Le `.res` maison de la 0.3.2 était rejeté par le linker MSVC
/// (`LNK1136: invalid or corrupt file`). On génère donc un vrai
/// `.ico` depuis `assets/panda_icon.png` (panda détouré 256,
/// fond transparent : aucun carré beige dans la barre des
/// tâches), un fichier `.rc`
/// minimal, puis on laisse `rc.exe` du Windows SDK produire le
/// `.res`. Aucune dépendance ajoutée. Si `rc.exe` est absent ou
/// échoue, Pandia compile sans icône d'exécutable plutôt que
/// d'échouer entièrement.
fn embed_windows_icon() {
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR fourni par Cargo");
    let manifest_dir = std::path::Path::new(&manifest_dir);
    let logo_path = manifest_dir.join("assets/panda_icon.png");
    println!("cargo:rerun-if-changed={}", logo_path.display());
    println!(
        "cargo:rerun-if-changed={}",
        manifest_dir.join("build.rs").display()
    );
    println!("cargo:rerun-if-env-changed=PATH");
    println!("cargo:rerun-if-env-changed=ProgramFiles(x86)");
    println!("cargo:rerun-if-env-changed=ProgramFiles");

    // `rc.exe` et le `.res` produit sont spécifiques à la chaîne
    // MSVC. Sous Windows GNU ou un autre système, Pandia compile
    // simplement sans icône d'exécutable.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }

    let png = match std::fs::read(&logo_path) {
        Ok(png) => png,
        Err(error) => {
            println!(
                "cargo:warning=Icône Pandia ignorée : lecture de {} impossible ({error})",
                logo_path.display()
            );
            return;
        }
    };
    let ico = match png_to_ico(&png) {
        Ok(ico) => ico,
        Err(error) => {
            println!("cargo:warning=Icône Pandia ignorée : {error}");
            return;
        }
    };

    let out_dir = std::env::var_os("OUT_DIR").expect("OUT_DIR fourni par Cargo");
    let out_dir = std::path::Path::new(&out_dir);
    let ico_path = out_dir.join("pandia.ico");
    let rc_path = out_dir.join("pandia.rc");
    let res_path = out_dir.join("pandia.res");

    if let Err(error) = std::fs::write(&ico_path, ico) {
        println!(
            "cargo:warning=Icône Pandia ignorée : écriture de {} impossible ({error})",
            ico_path.display()
        );
        return;
    }
    // Le `.rc` est compilé depuis OUT_DIR : le nom relatif évite
    // tout échappement de chemin Windows dans la ressource.
    if let Err(error) = std::fs::write(&rc_path, "1 ICON \"pandia.ico\"\r\n") {
        println!(
            "cargo:warning=Icône Pandia ignorée : écriture de {} impossible ({error})",
            rc_path.display()
        );
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!(
            "cargo:warning=Icône Pandia ignorée : rc.exe introuvable dans PATH et Windows Kits 10 ; compilation sans icône"
        );
        return;
    };

    let output = std::process::Command::new(&rc_exe)
        .current_dir(out_dir)
        .args(["/nologo", "/fo", "pandia.res", "pandia.rc"])
        .output();
    match output {
        Ok(output) if output.status.success() && res_path.is_file() => {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
        Ok(output) => {
            let details = String::from_utf8_lossy(&output.stderr);
            let details = details.trim();
            if details.is_empty() {
                println!(
                    "cargo:warning=Icône Pandia ignorée : {} a échoué avec le statut {} ; compilation sans icône",
                    rc_exe.display(),
                    output.status
                );
            } else {
                println!(
                    "cargo:warning=Icône Pandia ignorée : {} a échoué avec le statut {} ({details}) ; compilation sans icône",
                    rc_exe.display(),
                    output.status
                );
            }
        }
        Err(error) => {
            println!(
                "cargo:warning=Icône Pandia ignorée : lancement de {} impossible ({error}) ; compilation sans icône",
                rc_exe.display()
            );
        }
    }
}

/// Cherche `rc.exe` d'abord dans `PATH`, puis dans les versions
/// installées du Windows SDK 10, de la plus récente à la plus
/// ancienne, variante x64 uniquement.
fn find_rc_exe() -> Option<std::path::PathBuf> {
    if let Some(path) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&path) {
            let candidate = directory.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let mut roots = Vec::new();
    for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(program_files) = std::env::var_os(variable) {
            roots.push(
                std::path::PathBuf::from(program_files)
                    .join("Windows Kits")
                    .join("10")
                    .join("bin"),
            );
        }
    }
    // Replis usuels si les variables d'environnement sont absentes
    // de l'environnement de compilation.
    roots.push(std::path::PathBuf::from(
        r"C:\Program Files (x86)\Windows Kits\10\bin",
    ));
    roots.push(std::path::PathBuf::from(
        r"C:\Program Files\Windows Kits\10\bin",
    ));
    roots.sort();
    roots.dedup();

    let mut candidates: Vec<(Vec<u64>, std::path::PathBuf)> = Vec::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let version_dir = entry.path();
            if !version_dir.is_dir() {
                continue;
            }
            let Some(version) = entry
                .file_name()
                .to_str()
                .and_then(parse_sdk_version)
            else {
                continue;
            };
            let candidate = version_dir.join("x64").join("rc.exe");
            if candidate.is_file() {
                candidates.push((version, candidate));
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    candidates.into_iter().next().map(|(_, path)| path)
}

/// Version SDK du type `10.0.26100.0`, comparée numériquement
/// composant par composant plutôt que lexicalement.
fn parse_sdk_version(name: &str) -> Option<Vec<u64>> {
    let mut version = Vec::new();
    for component in name.split('.') {
        if component.is_empty() {
            return None;
        }
        version.push(component.parse().ok()?);
    }
    (!version.is_empty()).then_some(version)
}

/// Emballe un PNG 256×256 dans un conteneur `.ico` à une image :
/// en-tête ICONDIR, une entrée ICONDIRENTRY (largeur/hauteur 0 =
/// 256), puis le PNG tel quel, format accepté par Windows Vista+.
fn png_to_ico(png: &[u8]) -> Result<Vec<u8>, String> {
    const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if !png.starts_with(PNG_SIGNATURE) || png.get(12..16) != Some(b"IHDR".as_slice()) {
        return Err("assets/panda_icon.png n'est pas un PNG valide".into());
    }
    let dimension = |offset: usize| -> Result<u32, String> {
        png.get(offset..offset + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or_else(|| "PNG tronqué".to_string())
    };
    if dimension(16)? != 256 || dimension(20)? != 256 {
        return Err("assets/panda_icon.png doit faire 256×256".into());
    }
    let mut ico = Vec::with_capacity(22 + png.len());
    ico.extend_from_slice(&0u16.to_le_bytes()); // réservé
    ico.extend_from_slice(&1u16.to_le_bytes()); // type icône
    ico.extend_from_slice(&1u16.to_le_bytes()); // une image
    ico.push(0); // largeur 256
    ico.push(0); // hauteur 256
    ico.push(0); // palette
    ico.push(0); // réservé
    ico.extend_from_slice(&1u16.to_le_bytes()); // plans
    ico.extend_from_slice(&32u16.to_le_bytes()); // bits par pixel
    ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes()); // décalage image
    ico.extend_from_slice(png);
    Ok(ico)
}

/// Matérialise un panda détouré (interface 512, icône 256).
///
/// Les sources versionnées sont des `.b64.txt` (base64 texte,
/// lignes `#` ignorées) car le push snapshot GitHub n'accepte
/// que des fichiers UTF-8, pas le PNG binaire. Avant la
/// compilation Slint, on décode le texte en PNG généré
/// (ignoré par Git), octet pour octet identique à l'origine.
/// Aucune dépendance ajoutée : décodeur base64 minimal
/// ci-dessous. Si le décodage échoue, la compilation échoue
/// franchement plutôt que de produire un écran sans panda.
fn materialize_panda(encoded_name: &str, png_name: &str) {
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR fourni par Cargo");
    let manifest_dir = std::path::Path::new(&manifest_dir);
    let encoded_path = manifest_dir.join("assets").join(encoded_name);
    let png_path = manifest_dir.join("assets").join(png_name);
    println!("cargo:rerun-if-changed={}", encoded_path.display());

    let encoded = std::fs::read_to_string(&encoded_path).unwrap_or_else(|error| {
        panic!(
            "lecture de {} impossible ({error}) : panda détouré introuvable",
            encoded_path.display()
        )
    });
    let payload: String = encoded
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    let png = decode_base64(&payload).unwrap_or_else(|error| {
        panic!(
            "décodage base64 de {} impossible : {error}",
            encoded_path.display()
        )
    });
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        panic!(
            "{} ne décode pas en PNG valide",
            encoded_path.display()
        );
    }
    // N'écrit que si le contenu diffère : évite de relancer
    // Slint à chaque compilation et de toucher un fichier
    // déjà correct chez l'utilisateur.
    if std::fs::read(&png_path).ok().as_deref() != Some(png.as_slice()) {
        std::fs::write(&png_path, &png).unwrap_or_else(|error| {
            panic!(
                "écriture de {} impossible ({error})",
                png_path.display()
            )
        });
    }
}

/// Décodeur base64 standard minimal (alphabet `A-Za-z0-9+/`,
/// remplissage `=`), sans dépendance. Rejette tout caractère
/// hors alphabet et toute longueur impossible.
fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    fn value(byte: u8) -> Result<u32, String> {
        match byte {
            b'A'..=b'Z' => Ok(u32::from(byte - b'A')),
            b'a'..=b'z' => Ok(u32::from(byte - b'a') + 26),
            b'0'..=b'9' => Ok(u32::from(byte - b'0') + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            other => Err(format!("caractère base64 invalide : {:?}", other as char)),
        }
    }

    let bytes = input.as_bytes();
    if bytes.len() % 4 != 0 {
        return Err(format!("longueur base64 {} non multiple de 4", bytes.len()));
    }
    let padding = bytes.iter().rev().take_while(|&&b| b == b'=').count();
    if padding > 2 {
        return Err("remplissage base64 excessif".into());
    }
    let mut output = Vec::with_capacity(bytes.len() / 4 * 3);
    for (index, chunk) in bytes.chunks_exact(4).enumerate() {
        let last = (index + 1) * 4 == bytes.len();
        let mut accumulator: u32 = 0;
        for (position, &byte) in chunk.iter().enumerate() {
            accumulator <<= 6;
            if byte == b'=' {
                if !last || position < 2 {
                    return Err("remplissage base64 mal placé".into());
                }
            } else {
                accumulator |= value(byte)?;
            }
        }
        output.push((accumulator >> 16) as u8);
        if !(last && padding == 2) {
            output.push((accumulator >> 8) as u8);
        }
        if !(last && padding >= 1) {
            output.push(accumulator as u8);
        }
    }
    Ok(output)
}
