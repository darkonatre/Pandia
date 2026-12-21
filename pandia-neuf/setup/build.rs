//! Icône panda + métadonnées VERSIONINFO de l'installateur
//! Windows, même méthode que `../build.rs` : l'icône détourée
//! multi-tailles vit en base64 versionné dans
//! `../packaging/panda.ico.b64.txt`, matérialisée ici puis
//! embarquée via `rc.exe` du Windows SDK en MSVC, ou
//! `windres` en GNU (aucune dépendance). En debug sans outil
//! de ressources, avertissement et compilation sans icône
//! embarquée ; en release Windows, échec franc quel que soit
//! l'environnement : un installateur distribuable sans icône
//! panda ni métadonnées est refusé, comme l'exécutable
//! principal.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let release = std::env::var("PROFILE").as_deref() == Ok("release");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR fourni par Cargo");
    let icon_b64 = std::path::Path::new(&manifest_dir)
        .join("..")
        .join("packaging")
        .join("panda.ico.b64.txt");
    println!("cargo:rerun-if-changed={}", icon_b64.display());
    let encoded = std::fs::read_to_string(&icon_b64).unwrap_or_else(|e| {
        panic!("lecture de {} impossible ({e})", icon_b64.display())
    });
    let payload: String = encoded
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let ico = decode_base64(&payload).unwrap_or_else(|e| {
        panic!("décodage base64 de {} impossible : {e}", icon_b64.display())
    });
    if let Err(error) = validate_ico(&ico) {
        panic!("{} ne décode pas en ICO valide : {error}", icon_b64.display());
    }
    let out_dir = std::env::var_os("OUT_DIR").expect("OUT_DIR fourni par Cargo");
    let out_dir = std::path::Path::new(&out_dir);
    std::fs::write(out_dir.join("pandia.ico"), &ico)
        .expect("écriture de l'icône dans OUT_DIR impossible");
    let rc = format!("1 ICON \"pandia.ico\"\r\n{}", version_info_rc());
    std::fs::write(out_dir.join("pandia-setup.rc"), rc)
        .expect("écriture du .rc impossible");
    if msvc {
        let Some(rc_exe) = find_rc_exe() else {
            if release {
                panic!("rc.exe introuvable : release Windows sans icône ni métadonnées refusée (installer le Windows SDK)");
            }
            println!("cargo:warning=Ressources installateur ignorées : rc.exe introuvable");
            return;
        };
        let res_path = out_dir.join("pandia-setup.res");
        match std::process::Command::new(&rc_exe)
            .current_dir(out_dir)
            .args(["/nologo", "/fo", "pandia-setup.res", "pandia-setup.rc"])
            .output()
        {
            Ok(o) if o.status.success() && res_path.is_file() => {
                println!("cargo:rustc-link-arg-bins={}", res_path.display());
            }
            Ok(o) => panic!(
                "rc.exe a échoué ({}) : {}",
                o.status,
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(e) if release => {
                panic!("lancement de rc.exe impossible ({e}) : release Windows sans icône ni métadonnées refusée")
            }
            Err(e) => {
                println!("cargo:warning=Ressources installateur ignorées : lancement rc.exe impossible ({e})")
            }
        }
    } else {
        // GNU : windres compile le même .rc en objet COFF lié
        // à la souche. Sans lui, une release serait un
        // installateur anonyme : refus franc, comme en MSVC.
        let Some(windres) = find_windres() else {
            if release {
                panic!("windres introuvable : release Windows GNU sans icône ni métadonnées refusée (installer mingw-w64 ou définir WINDRES)");
            }
            println!("cargo:warning=Ressources installateur ignorées : windres introuvable");
            return;
        };
        let object_path = out_dir.join("pandia-setup-res.o");
        match std::process::Command::new(&windres)
            .current_dir(out_dir)
            .args(["pandia-setup.rc", "pandia-setup-res.o"])
            .output()
        {
            Ok(o) if o.status.success() && object_path.is_file() => {
                println!("cargo:rustc-link-arg-bins={}", object_path.display());
            }
            Ok(o) => panic!(
                "windres a échoué ({}) : {}",
                o.status,
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(e) if release => {
                panic!("lancement de windres impossible ({e}) : release Windows sans icône ni métadonnées refusée")
            }
            Err(e) => {
                println!("cargo:warning=Ressources installateur ignorées : lancement windres impossible ({e})")
            }
        }
    }
}

/// Validation complète de l'ICO : en-tête, nombre borné,
/// chaque entrée entièrement dans le fichier.
fn validate_ico(ico: &[u8]) -> Result<(), String> {
    if ico.len() < 6 || ico[0..2] != [0, 0] || ico[2..4] != [1, 0] {
        return Err("en-tête invalide".into());
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if count == 0 || count > 32 {
        return Err(format!("nombre d'images invalide : {count}"));
    }
    let header_len = 6 + 16 * count;
    if ico.len() < header_len {
        return Err("en-tête tronqué".into());
    }
    for i in 0..count {
        let entry = 6 + 16 * i;
        let size = u32::from_le_bytes(ico[entry + 8..entry + 12].try_into().unwrap()) as usize;
        let offset =
            u32::from_le_bytes(ico[entry + 12..entry + 16].try_into().unwrap()) as usize;
        if size == 0
            || offset < header_len
            || offset.checked_add(size).is_none_or(|end| end > ico.len())
        {
            return Err(format!("entrée {i} hors fichier"));
        }
    }
    Ok(())
}

/// Cherche `windres` : variable WINDRES, puis les noms
/// mingw-w64 usuels dans PATH.
fn find_windres() -> Option<std::path::PathBuf> {
    if let Some(value) = std::env::var_os("WINDRES") {
        let path = std::path::PathBuf::from(&value);
        if path.is_file() {
            return Some(path);
        }
        // Nom simple à résoudre dans PATH ci-dessous.
        if let Some(found) = find_in_path(&value.to_string_lossy()) {
            return Some(found);
        }
        return None;
    }
    for name in [
        "x86_64-w64-mingw32-windres",
        "x86_64-w64-mingw32-windres.exe",
        "windres",
        "windres.exe",
    ] {
        if let Some(found) = find_in_path(name) {
            return Some(found);
        }
    }
    None
}

fn find_in_path(name: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    for directory in std::env::split_paths(&path) {
        let candidate = directory.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Bloc VERSIONINFO : nom, description et version réelle du
/// Cargo de la souche (synchronisée avec l'application, garde
/// par test). Aucune société ni copyright inventés.
fn version_info_rc() -> String {
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut parts = [0u64; 4];
    for (slot, component) in parts.iter_mut().zip(version.split(['.', '-']).take(3)) {
        let value: u64 = component
            .parse()
            .unwrap_or_else(|_| panic!("version Cargo non numérique : {version}"));
        assert!(
            value <= 65_535,
            "composante de version > 65535 non représentable en VERSIONINFO : {version}"
        );
        *slot = value;
    }
    let quad = format!("{},{},{},{}", parts[0], parts[1], parts[2], parts[3]);
    // VS_FF_PRERELEASE quand la version Cargo est une
    // préversion : les métadonnées ne doivent pas la faire
    // passer pour une finale.
    let flags = if version.contains('-') { "0x2L" } else { "0x0L" };
    format!(
        "1 VERSIONINFO\r\n\
         FILEVERSION {quad}\r\n\
         PRODUCTVERSION {quad}\r\n\
         FILEFLAGSMASK 0x3fL\r\n\
         FILEFLAGS {flags}\r\n\
         FILEOS 0x40004L\r\n\
         FILETYPE 0x1L\r\n\
         FILESUBTYPE 0x0L\r\n\
         BEGIN\r\n\
         BLOCK \"StringFileInfo\"\r\n\
         BEGIN\r\n\
         BLOCK \"040c04b0\"\r\n\
         BEGIN\r\n\
         VALUE \"CompanyName\", \"Pandia\"\r\n\
         VALUE \"FileDescription\", \"Pandia - installateur Windows\"\r\n\
         VALUE \"FileVersion\", \"{version}\"\r\n\
         VALUE \"InternalName\", \"PandiaSetup\"\r\n\
         VALUE \"OriginalFilename\", \"Pandia-Setup.exe\"\r\n\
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

/// Cherche `rc.exe` dans `PATH`, puis dans le Windows SDK 10
/// installé, de la version la plus récente à la plus ancienne.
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

/// Décodeur base64 standard minimal, sans dépendance (même
/// garde que `../build.rs`).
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
