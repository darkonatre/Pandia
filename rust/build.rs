fn main() {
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
/// tâches, raccourci Bureau) : ressource RT_GROUP_ICON/RT_ICON
/// générée ici même au format `.res` et passée au linker MSVC.
/// Aucune dépendance ni outil SDK (`rc.exe`) requis : l'icône
/// est synthétisée ici depuis `assets/panda_logo.png` (PNG
/// 256×256 déjà dans le dépôt, Windows le réduit aux petites
/// tailles), aucun fichier binaire `.ico` à versionner.
fn embed_windows_icon() {
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR fourni par Cargo");
    let logo_path = std::path::Path::new(&manifest_dir).join("assets/panda_logo.png");
    println!("cargo:rerun-if-changed={}", logo_path.display());
    // Le `.res` produit ici est passé tel quel au linker MSVC.
    // Sous Windows GNU, l'omettre vaut mieux que casser le build :
    // Pandia fonctionne, seule l'icône de l'exe est absente.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    let png = std::fs::read(&logo_path)
        .unwrap_or_else(|e| panic!("lecture {} : {e}", logo_path.display()));
    let ico = png_to_ico(&png).expect("synthèse icône depuis assets/panda_logo.png");
    let res = ico_to_res(&ico).expect("conversion icône en ressource Windows");
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR fourni par Cargo");
    let res_path = std::path::Path::new(&out_dir).join("pandia-icon.res");
    std::fs::write(&res_path, res).expect("écriture de la ressource icône");
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

/// Convertit un `.ico` (entrées PNG) en fichier `.res` Windows :
/// une ressource RT_ICON par taille, plus le RT_GROUP_ICON qui
/// les référence. Format `.res` : en-têtes RESOURCEHEADER de
/// 32 octets ici (type et nom numériques), données alignées sur
/// 4 octets.
fn ico_to_res(ico: &[u8]) -> Result<Vec<u8>, String> {
    fn u16_at(bytes: &[u8], offset: usize) -> Result<u16, String> {
        bytes
            .get(offset..offset + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .ok_or_else(|| "fichier .ico tronqué".to_string())
    }
    fn u32_at(bytes: &[u8], offset: usize) -> Result<u32, String> {
        bytes
            .get(offset..offset + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or_else(|| "fichier .ico tronqué".to_string())
    }

    if u16_at(ico, 0)? != 0 || u16_at(ico, 2)? != 1 {
        return Err("en-tête .ico invalide".to_string());
    }
    let count = u16_at(ico, 4)? as usize;
    if count == 0 {
        return Err(".ico sans image".to_string());
    }

    const RT_ICON: u16 = 3;
    const RT_GROUP_ICON: u16 = 14;
    // MOVEABLE | DISCARDABLE, plus PURE pour le groupe.
    const ICON_FLAGS: u16 = 0x1010;
    const GROUP_FLAGS: u16 = 0x1030;

    fn push_resource(out: &mut Vec<u8>, kind: u16, id: u16, flags: u16, data: &[u8]) {
        // RESOURCEHEADER : tailles, type et nom numériques
        // (0xFFFF + identifiant), versions, drapeaux, langue neutre.
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&32u32.to_le_bytes());
        out.extend_from_slice(&0xFFFFu16.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&0xFFFFu16.to_le_bytes());
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // LanguageId neutre
        out.extend_from_slice(&0u32.to_le_bytes()); // Version
        out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }

    let mut res = Vec::new();
    // Groupe d'abord, comme le produit rc.exe : ICONDIR suivi
    // d'entrées de 14 octets terminées par l'identifiant RT_ICON.
    let mut group = Vec::with_capacity(6 + count * 14);
    group.extend_from_slice(&ico[0..6]);
    for i in 0..count {
        let entry = 6 + i * 16;
        let entry_bytes = ico
            .get(entry..entry + 12)
            .ok_or_else(|| "entrée .ico tronquée".to_string())?;
        group.extend_from_slice(entry_bytes);
        group.extend_from_slice(&((i + 1) as u16).to_le_bytes());
    }
    push_resource(&mut res, RT_GROUP_ICON, 1, GROUP_FLAGS, &group);

    for i in 0..count {
        let entry = 6 + i * 16;
        let size = u32_at(ico, entry + 8)? as usize;
        let offset = u32_at(ico, entry + 12)? as usize;
        let image = ico
            .get(offset..offset + size)
            .ok_or_else(|| "image .ico tronquée".to_string())?;
        push_resource(&mut res, RT_ICON, (i + 1) as u16, ICON_FLAGS, image);
    }
    Ok(res)
}

/// Emballe un PNG 256×256 dans un conteneur `.ico` à une image :
/// en-tête ICONDIR, une entrée ICONDIRENTRY (largeur/hauteur 0 =
/// 256), puis le PNG tel quel, format accepté par Windows Vista+.
fn png_to_ico(png: &[u8]) -> Result<Vec<u8>, String> {
    const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if !png.starts_with(PNG_SIGNATURE) || png.get(12..16) != Some(b"IHDR".as_slice()) {
        return Err("assets/panda_logo.png n'est pas un PNG valide".into());
    }
    let dimension = |offset: usize| -> Result<u32, String> {
        png.get(offset..offset + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or_else(|| "PNG tronqué".to_string())
    };
    if dimension(16)? != 256 || dimension(20)? != 256 {
        return Err("assets/panda_logo.png doit faire 256×256".into());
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
