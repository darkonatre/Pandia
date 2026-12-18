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

/// Embarque l'icône dans l'exécutable Windows (explorateur,
/// barre des tâches) via un `.rc` minimal et `rc.exe`. MSVC
/// uniquement ; ailleurs, sans icône embarquée.
fn embed_windows_icon(ico: &[u8]) {
    println!("cargo:rerun-if-env-changed=PATH");
    println!("cargo:rerun-if-env-changed=ProgramFiles(x86)");
    println!("cargo:rerun-if-env-changed=ProgramFiles");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let out_dir = std::env::var_os("OUT_DIR").expect("OUT_DIR fourni par Cargo");
    let out_dir = std::path::Path::new(&out_dir);
    if let Err(e) = std::fs::write(out_dir.join("pandia.ico"), ico) {
        println!("cargo:warning=Icône Pandia ignorée : écriture ICO impossible ({e})");
        return;
    }
    if let Err(e) = std::fs::write(out_dir.join("pandia.rc"), "1 ICON \"pandia.ico\"\r\n") {
        println!("cargo:warning=Icône Pandia ignorée : écriture .rc impossible ({e})");
        return;
    }
    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=Icône Pandia ignorée : rc.exe introuvable ; compilation sans icône embarquée");
        return;
    };
    let res_path = out_dir.join("pandia.res");
    match std::process::Command::new(&rc_exe).current_dir(out_dir)
        .args(["/nologo", "/fo", "pandia.res", "pandia.rc"]).output() {
        Ok(o) if o.status.success() && res_path.is_file() => {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
        Ok(o) => println!("cargo:warning=Icône Pandia ignorée : rc.exe a échoué ({}) ; compilation sans icône embarquée", o.status),
        Err(e) => println!("cargo:warning=Icône Pandia ignorée : lancement rc.exe impossible ({e})"),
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
