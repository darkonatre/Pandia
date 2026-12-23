//! Compilation Slint + icône panda de l'exécutable Windows.
//!
//! L'icône multi-tailles vit en texte base64 versionné
//! (`packaging/panda.ico.b64.txt`, le push snapshot GitHub
//! n'accepte que l'UTF-8) ; on la matérialise en
//! `packaging/panda.ico` (ignoré par Git), trouvable par
//! `packaging/install.ps1`, puis on l'embarque dans
//! l'exécutable via `rc.exe` du Windows SDK (MSVC uniquement,
//! aucune dépendance). Sans `rc.exe`, compilation sans icône
//! embarquée plutôt qu'échec : raccourcis et associations
//! utilisent le `panda.ico` installé par le script.

fn main() {
    let ico = materialize_icon();
    materialize_panda();
    slint_build::compile("ui/app.slint").expect("compilation Slint");
    embed_windows_icon(&ico);
}

/// Décode le base64 versionné en `packaging/panda.ico` (écrit
/// seulement si différent), renvoie les octets. Échec franc si
/// le texte ne décode pas en ICO valide.
fn materialize_icon() -> Vec<u8> {
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR fourni par Cargo");
    let packaging = std::path::Path::new(&manifest_dir).join("packaging");
    let encoded_path = packaging.join("panda.ico.b64.txt");
    let ico_path = packaging.join("panda.ico");
    println!("cargo:rerun-if-changed={}", encoded_path.display());
    println!("cargo:rerun-if-changed={}",
        std::path::Path::new(&manifest_dir).join("build.rs").display());
    let encoded = std::fs::read_to_string(&encoded_path).unwrap_or_else(|e| {
        panic!("lecture de {} impossible ({e})", encoded_path.display())
    });
    let payload: String = encoded.lines().map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let ico = decode_base64(&payload).unwrap_or_else(|e| {
        panic!("décodage base64 de {} impossible : {e}", encoded_path.display())
    });
    let valid = ico.len() > 6 && ico[0..2] == [0, 0] && ico[2..4] == [1, 0]
        && u16::from_le_bytes([ico[4], ico[5]]) >= 1;
    if !valid {
        panic!("{} ne décode pas en ICO valide", encoded_path.display());
    }
    if std::fs::read(&ico_path).ok().as_deref() != Some(ico.as_slice()) {
        std::fs::write(&ico_path, &ico).unwrap_or_else(|e| {
            panic!("écriture de {} impossible ({e})", ico_path.display())
        });
    }
    ico
}

/// Matérialise le panda détouré utilisé par `ui/app.slint`
/// (`ui/assets/panda_transparent.png`, ignoré par Git) depuis
/// son base64 versionné, avant la compilation Slint : un clone
/// frais compile sans construire d'abord l'ancien lecteur.
fn materialize_panda() {
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR fourni par Cargo");
    let assets = std::path::Path::new(&manifest_dir).join("ui").join("assets");
    let encoded_path = assets.join("panda_transparent.b64.txt");
    let png_path = assets.join("panda_transparent.png");
    println!("cargo:rerun-if-changed={}", encoded_path.display());
    println!("cargo:rerun-if-changed={}", png_path.display());
    let encoded = std::fs::read_to_string(&encoded_path).unwrap_or_else(|e| {
        panic!("lecture de {} impossible ({e})", encoded_path.display())
    });
    let payload: String = encoded.lines().map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let png = decode_base64(&payload).unwrap_or_else(|e| {
        panic!("décodage base64 de {} impossible : {e}", encoded_path.display())
    });
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"),
        "{} ne décode pas en PNG valide", encoded_path.display());
    if std::fs::read(&png_path).ok().as_deref() != Some(png.as_slice()) {
        std::fs::write(&png_path, &png).unwrap_or_else(|e| {
            panic!("écriture de {} impossible ({e})", png_path.display())
        });
    }
}

/// Embarque l'icône dans l'exécutable Windows (explorateur,
/// barre des tâches) via un `.rc` minimal et `rc.exe`. MSVC
/// uniquement ; ailleurs, sans icône embarquée.
fn embed_windows_icon(ico: &[u8]) {
    println!("cargo:rerun-if-env-changed=PATH");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
    println!("cargo:rerun-if-env-changed=ProgramFiles(x86)");
    println!("cargo:rerun-if-env-changed=ProgramFiles");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let out_dir = std::env::var_os("OUT_DIR").expect("OUT_DIR fourni par Cargo");
    let out_dir = std::path::Path::new(&out_dir);
    // Icône si possible, métadonnées VERSIONINFO dans tous les cas :
    // l'explorateur Windows affiche nom, description et version
    // réelle (CARGO_PKG_VERSION, source unique) au lieu d'un exe
    // anonyme « pandia-neuf ».
    let icon_line = match std::fs::write(out_dir.join("pandia.ico"), ico) {
        Ok(()) => "1 ICON \"pandia.ico\"\r\n".to_string(),
        Err(e) => {
            println!("cargo:warning=Icône Pandia ignorée : écriture ICO impossible ({e})");
            String::new()
        }
    };
    let rc = format!("{icon_line}{}", version_info_rc());
    if let Err(e) = std::fs::write(out_dir.join("pandia.rc"), rc) {
        println!("cargo:warning=Ressources Pandia ignorées : écriture .rc impossible ({e})");
        return;
    }
    let Some(rc_exe) = find_rc_exe() else {
        // Release Windows sans rc.exe = exe distribuable sans icône
        // ni métadonnées : échec franc. Debug tolère (warning).
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            panic!("rc.exe introuvable : release Windows sans icône ni métadonnées refusée (installer le Windows SDK)");
        }
        println!("cargo:warning=Ressources Pandia ignorées : rc.exe introuvable ; compilation sans icône ni métadonnées embarquées");
        return;
    };
    let res_path = out_dir.join("pandia.res");
    match std::process::Command::new(&rc_exe).current_dir(out_dir)
        .args(["/nologo", "/fo", "pandia.res", "pandia.rc"]).output() {
        Ok(o) if o.status.success() && res_path.is_file() => {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
        // rc.exe présent mais en échec = vrai défaut (syntaxe .rc,
        // icône) : échec franc plutôt qu'exe de release silencieusement
        // sans icône ni métadonnées. Seule l'absence de rc.exe replie.
        Ok(o) => panic!(
            "rc.exe a échoué ({}) : {}",
            o.status,
            String::from_utf8_lossy(&o.stderr)
        ),
        Err(e) => println!("cargo:warning=Ressources Pandia ignorées : lancement rc.exe impossible ({e})"),
    }
}


/// Bloc VERSIONINFO Windows : nom, description et version
/// réelle du Cargo (jamais recopiée). Aucune société ni
/// copyright inventés : « Pandia » seul, prototype privé dit
/// honnêtement tant que la licence n'est pas choisie.
fn version_info_rc() -> String {
    let version = std::env::var("CARGO_PKG_VERSION")
        .unwrap_or_else(|_| "0.0.0".into());
    let mut parts = [0u64; 4];
    for (slot, component) in parts.iter_mut()
        .zip(version.split(['.', '-']).take(3)) {
        let value: u64 = component.parse().unwrap_or_else(|_| {
            panic!("version Cargo non numérique : {version}")
        });
        assert!(value <= 65_535,
            "composante de version > 65535 non représentable en VERSIONINFO : {version}");
        *slot = value;
    }
    let quad = format!("{},{},{},{}", parts[0], parts[1], parts[2], parts[3]);
    format!(
        "1 VERSIONINFO\r\n\
         FILEVERSION {quad}\r\n\
         PRODUCTVERSION {quad}\r\n\
         FILEFLAGSMASK 0x3fL\r\n\
         FILEFLAGS 0x0L\r\n\
         FILEOS 0x40004L\r\n\
         FILETYPE 0x1L\r\n\
         FILESUBTYPE 0x0L\r\n\
         BEGIN\r\n\
         BLOCK \"StringFileInfo\"\r\n\
         BEGIN\r\n\
         BLOCK \"040c04b0\"\r\n\
         BEGIN\r\n\
         VALUE \"CompanyName\", \"Pandia\"\r\n\
         VALUE \"FileDescription\", \"Pandia - lecteur multimedia Windows\"\r\n\
         VALUE \"FileVersion\", \"{version}\"\r\n\
         VALUE \"InternalName\", \"PandiaNeuf\"\r\n\
         VALUE \"OriginalFilename\", \"PandiaNeuf.exe\"\r\n\
         VALUE \"ProductName\", \"Pandia\"\r\n\
         VALUE \"ProductVersion\", \"{version}\"\r\n\
         END\r\n\
         END\r\n\
         BLOCK \"VarFileInfo\"\r\n\
         BEGIN\r\n\
         VALUE \"Translation\", 0x40c, 1200\r\n\
         END\r\n\
         END\r\n"
    )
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
