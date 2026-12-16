//! Tests d'intégration : les composants travaillent ensemble,
//! sans exiger Windows ni une vraie DLL libmpv.
//!
//! Les tests qui ont besoin de la vraie DLL / d'un vrai film sont
//! marqués `#[ignore]` avec la raison : ils se lancent à la main
//! sous Windows avec `cargo test -- --ignored` (voir TESTS.md).

use std::path::Path;

use pandia_prototype::logic::{
    clamp_volume, fill_width, is_supported_video, key_action, load_command,
    progress_ratio, ratio_from_pointer, seek_absolute_command, seek_from_ratio,
    seek_relative_target, should_hide_pill, speed_at, speed_index_step, speed_label,
    speed_short_label, thumb_center_x,
    track_command, track_commands, track_label, video_arg, volume_from_wheel, volume_step,
    KeyAction, Track, TrackKind,
    MPV_OPTIONS, NORMAL_SPEED_INDEX, SPEEDS, VIDEO_EXTENSIONS,
};

#[test]
fn options_mpv_completes_et_sans_doublon() {
    // Chaque option appliquée par Mpv::new doit être unique et non vide.
    for (i, (name, value)) in MPV_OPTIONS.iter().enumerate() {
        assert!(!name.is_empty() && !value.is_empty());
        assert!(
            MPV_OPTIONS[..i].iter().all(|(n, _)| n != name),
            "option en double : {name}"
        );
    }
    // Garde-fous de légèreté / vie privée du cahier des charges.
    assert!(MPV_OPTIONS.contains(&("hwdec", "auto-safe")));
    assert!(MPV_OPTIONS.contains(&("ytdl", "no")));
    // Itération 2 : caches réduits pour viser sous les 228 Mo Python.
    assert!(MPV_OPTIONS.contains(&("demuxer-max-bytes", "32MiB")));
    assert!(MPV_OPTIONS.contains(&("demuxer-max-back-bytes", "8MiB")));
}

#[test]
fn enchainement_ouverture_lecture_pause() {
    // Le scénario complet de la pilule, côté logique pure.
    let args = vec!["pandia".to_string(), "D:/videos/Clayface.mkv".to_string()];
    let path = video_arg(&args).expect("vidéo passée en argument");
    assert!(is_supported_video(Path::new(&path)));
    assert_eq!(load_command(&path), ["loadfile", "D:/videos/Clayface.mkv"]);

    assert_eq!(key_action("space", true), Some(KeyAction::TogglePause));
    assert_eq!(key_action("space", false), None);
    assert_eq!(key_action("o", false), Some(KeyAction::OpenFile));
    assert_eq!(key_action("f", false), Some(KeyAction::ToggleFullscreen));
}

#[test]
fn enchainement_progression_seek_volume_affichage() {
    // Film de 1 h 48 min 29 s, comme le MKV de test de Redouane.
    let duration = 6509.0;
    let position = seek_from_ratio(0.5, duration);
    assert_eq!(progress_ratio(position, duration), 0.5);

    // +10 s près de la fin : borné, et la commande mpv suit.
    let target = seek_relative_target(duration - 3.0, 10.0, duration);
    assert_eq!(target, duration);
    assert_eq!(
        seek_absolute_command(target, duration),
        ["seek", "6509", "absolute"]
    );
    assert_eq!(seek_relative_target(5.0, -10.0, duration), 0.0);

    // Volume : clic hors barre borné avant d'atteindre mpv.
    assert_eq!(clamp_volume(140.0), 100.0);
}

#[test]
fn extensions_dialogue_et_reconnaissance_coherentes() {
    // Tout ce que le dialogue propose doit être reconnu, et inversement
    // les formats du cahier des charges doivent être proposés.
    for ext in VIDEO_EXTENSIONS {
        assert!(is_supported_video(Path::new(&format!("film.{ext}"))), "{ext}");
    }
    for ext in ["mkv", "mp4"] {
        assert!(VIDEO_EXTENSIONS.contains(&ext), "{ext} doit être proposé");
    }
}

#[test]
fn enchainement_poignee_film_glissement_relachement() {
    // Barre de 600 px, poignée rayon 8, film de 1 h 48 min 29 s.
    // Pendant le glissement : temps exact affiché, aucun saut.
    // Au relâchement : commande seek vers ce même temps.
    let duration = 6509.0;
    let ratio = ratio_from_pointer(300.0, 600.0, 8.0);
    assert_eq!(thumb_center_x(ratio, 600.0, 8.0), 300.0);
    let target = seek_from_ratio(ratio, duration);
    assert_eq!(target, duration / 2.0);
    assert_eq!(
        seek_absolute_command(target, duration),
        ["seek", target.to_string().as_str(), "absolute"]
    );
    // Extrémités : début et fin exacts du film.
    assert_eq!(seek_from_ratio(ratio_from_pointer(0.0, 600.0, 8.0), duration), 0.0);
    assert_eq!(seek_from_ratio(ratio_from_pointer(600.0, 600.0, 8.0), duration), duration);
}

#[test]
fn enchainement_volume_molette_fleches_menu() {
    // Plus de curseur volume dans la pilule (image de référence) :
    // molette, flèches haut/bas et menu partagent la même logique.
    assert_eq!(volume_from_wheel(50.0, 100.0), 55.0); // cran haut
    assert_eq!(volume_from_wheel(50.0, -100.0), 45.0); // cran bas
    assert_eq!(volume_step(98.0, 5.0), 100.0);
    assert_eq!(volume_step(2.0, -5.0), 0.0);
    assert_eq!(key_action("up", true), Some(KeyAction::VolumeUp));
    assert_eq!(key_action("down", true), Some(KeyAction::VolumeDown));
    assert_eq!(key_action("ctrl-comma", false), Some(KeyAction::OpenSettings));
}

#[test]
fn menu_pistes_libelles_et_commandes() {
    // Pistes telles que libmpv les rapporte sur le MKV de Redouane :
    // le menu doit afficher la langue d'abord, jamais « Full SRT ».
    let audio = Track {
        id: 1,
        kind: TrackKind::Audio,
        lang: Some("fra".into()),
        title: Some("Dolby Digital 5.1 VFF".into()),
        codec: Some("eac3".into()),
        channels: Some(6),
        selected: true,
        forced: false,
    };
    let sub_forced = Track {
        id: 1,
        kind: TrackKind::Subtitle,
        lang: Some("fr".into()),
        title: Some("Forced SRT".into()),
        codec: Some("subrip".into()),
        channels: None,
        selected: true,
        forced: false,
    };
    let sub_full = Track {
        title: Some("Full ASS".into()),
        selected: false,
        ..sub_forced.clone()
    };
    assert_eq!(track_label(&audio), "Français · Dolby Digital 5.1");
    assert_eq!(track_label(&sub_forced), "Français · Forcé");
    assert_eq!(track_label(&sub_full), "Français · Complet");
    assert_eq!(track_command(TrackKind::Audio, Some(audio.id)), ["set", "aid", "1"]);
    assert_eq!(track_command(TrackKind::Subtitle, None), ["set", "sid", "no"]);
    // « Désactivés » envoie vraiment sid no + sub-visibility no.
    assert_eq!(
        track_commands(TrackKind::Subtitle, None),
        [["set", "sid", "no"], ["set", "sub-visibility", "no"]]
    );
    assert_eq!(
        track_commands(TrackKind::Subtitle, Some(1)),
        [["set", "sid", "1"], ["set", "sub-visibility", "yes"]]
    );
}

#[test]
fn seek_duree_zero_ou_nan_ne_produit_rien_d_absurde() {
    assert_eq!(seek_from_ratio(0.5, 0.0), 0.0);
    assert_eq!(seek_from_ratio(0.5, f64::NAN), 0.0);
    assert_eq!(seek_from_ratio(f64::NAN, 6509.0), 0.0);
    assert_eq!(progress_ratio(100.0, 0.0), 0.0);
    assert_eq!(progress_ratio(100.0, f64::NAN), 0.0);
    assert_eq!(seek_relative_target(100.0, 10.0, 0.0), 0.0);
    assert_eq!(seek_absolute_command(100.0, f64::NAN), ["seek", "0", "absolute"]);
}

#[test]
fn menu_vitesses_et_raccourcis() {
    // Chaque ligne du menu vitesse donne une vitesse valide
    // (appliquée via la propriété mpv `speed`, voir Mpv::set_speed).
    for (i, speed) in SPEEDS.iter().enumerate() {
        assert_eq!(speed_at(i as i32), *speed);
        assert!(!speed_label(*speed).is_empty());
    }
    assert_eq!(key_action("space", true), Some(KeyAction::TogglePause));
    assert_eq!(key_action("f", true), Some(KeyAction::ToggleFullscreen));
    assert_eq!(key_action("escape", true), Some(KeyAction::ExitFullscreenOrMenu));
    assert_eq!(SPEEDS.len(), 6);
    // Index 1× cherché dans SPEEDS, pas codé en dur.
    assert_eq!(speed_at(NORMAL_SPEED_INDEX), 1.0);
    assert_eq!(speed_short_label(1.0), "1×");
    assert_eq!(speed_index_step(2, 1), 3);
    assert_eq!(key_action("[", true), Some(KeyAction::SpeedDown));
    assert_eq!(key_action("]", true), Some(KeyAction::SpeedUp));
    assert_eq!(key_action("\\", true), Some(KeyAction::SpeedNormal));
}

#[test]
fn pilule_auto_masquage_scenarios() {
    // Film en lecture, souris immobile loin de la pilule : masquée.
    assert!(should_hide_pill(3000, true, false, false, false, false));
    // Pause plein écran : pilule toujours visible.
    assert!(!should_hide_pill(60_000, true, true, false, false, false));
    // Menu ouvert ou poignée en cours de glissement : visible.
    assert!(!should_hide_pill(60_000, true, false, true, false, false));
    assert!(!should_hide_pill(60_000, true, false, false, false, true));
}

/// Nécessite la vraie `libmpv-2.dll` à côté du prototype (Windows).
/// Lancer à la main : `cargo test -- --ignored`
#[test]
#[ignore = "nécessite Windows + vraie libmpv-2.dll à côté du prototype"]
fn vraie_dll_se_charge_et_lecteur_se_cree() {
    let _mpv = pandia_prototype::mpv::Mpv::new().expect("lecteur libmpv créé");
}

/// Nécessite Windows, la DLL et un vrai fichier MKV de test.
/// La lecture réelle (image, son, pilule) reste validée par la
/// checklist manuelle de TESTS.md, pas par ce test.
#[test]
#[ignore = "nécessite Windows + libmpv-2.dll + un vrai MKV de test"]
fn vrai_mkv_se_charge() {
    let path = std::env::var("PANDIA_TEST_MKV").expect("définir PANDIA_TEST_MKV");
    let mpv = pandia_prototype::mpv::Mpv::new().expect("lecteur libmpv créé");
    mpv.load(&path);
    mpv.set_paused(true);
}

#[test]
fn barre_blanche_et_poignee_coherentes() {
    // Chaîne complète sur le film de test (1:48:29) :
    // position -> ratio -> remplissage arrêté au centre de la poignée.
    let duration = 6509.0;
    let position = 2069.0; // 34:29, vu dans la vidéo de Redouane
    let ratio = progress_ratio(position, duration);
    let width = 560.0; // largeur utile typique de la barre dans la pilule
    assert_eq!(8.0 + fill_width(ratio, width, 8.0), thumb_center_x(ratio, width, 8.0));
    // Pendant le glissement, la cible suit exactement la poignée.
    let drag_ratio = ratio_from_pointer(8.0 + fill_width(ratio, width, 8.0), width, 8.0);
    assert!((seek_from_ratio(drag_ratio, duration) - position).abs() < 1.0);
}

// --- Mise à jour (update.rs) : fonctions pures ---

#[test]
fn repo_root_deduit_depuis_exe() {
    let base = std::env::temp_dir().join(format!("pandia-test-{}", std::process::id()));
    let exe = base.join("rust/target/release/pandia-prototype.exe");
    std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
    std::fs::create_dir_all(base.join(".git")).unwrap();
    std::fs::write(base.join("rust/Cargo.toml"), "").unwrap();
    assert_eq!(
        pandia_prototype::update::repo_root_from_with_appdata(&exe, None),
        Some(base.clone())
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn repo_root_introuvable_hors_depot() {
    let exe = std::path::Path::new("/tmp/ailleurs/pandia-prototype.exe");
    assert_eq!(pandia_prototype::update::repo_root_from_with_appdata(exe, None), None);
}

#[test]
fn repo_root_installation_hors_depot_repo_path() {
    use pandia_prototype::update::repo_root_from_with_appdata;
    let base = std::env::temp_dir().join(format!("pandia-installe-{}", std::process::id()));
    let repo = base.join("depot");
    let install = base.join("Programs/Pandia");
    let appdata = base.join("AppData/Pandia");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join("rust")).unwrap();
    std::fs::write(repo.join("rust/Cargo.toml"), "").unwrap();
    std::fs::create_dir_all(&install).unwrap();
    std::fs::create_dir_all(&appdata).unwrap();
    let exe = install.join("Pandia.exe");
    // À côté de l'exe installé, BOM PowerShell toléré.
    std::fs::write(
        install.join("repo-path.txt"),
        format!("\u{feff}{}\r\n", repo.display()),
    )
    .unwrap();
    assert_eq!(
        repo_root_from_with_appdata(&exe, None),
        Some(repo.clone())
    );
    // Fichier voisin perdu : repli AppData.
    std::fs::remove_file(install.join("repo-path.txt")).unwrap();
    let appdata_file = appdata.join("repo-path.txt");
    std::fs::write(&appdata_file, format!("{}\n", repo.display())).unwrap();
    assert_eq!(
        repo_root_from_with_appdata(&exe, Some(&appdata_file)),
        Some(repo.clone())
    );
    // Chemin qui n'est pas un dépôt : refusé.
    std::fs::write(&appdata_file, format!("{}\n", install.display())).unwrap();
    assert_eq!(
        repo_root_from_with_appdata(&exe, Some(&appdata_file)),
        None
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn parse_self_update_args() {
    let args: Vec<String> = ["pandia", "--self-update", "4242", "D:\\dev\\Pandia"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(
        pandia_prototype::update::parse_self_update(&args),
        Some((4242, std::path::PathBuf::from("D:\\dev\\Pandia"), None))
    );
    // Installation réelle : la cible à remplacer/relancer suit.
    let installed: Vec<String> = [
        "pandia",
        "--self-update",
        "4242",
        "D:\\dev\\Pandia",
        "C:\\Users\\redouane\\AppData\\Local\\Programs\\Pandia\\Pandia.exe",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(
        pandia_prototype::update::parse_self_update(&installed),
        Some((
            4242,
            std::path::PathBuf::from("D:\\dev\\Pandia"),
            Some(std::path::PathBuf::from(
                "C:\\Users\\redouane\\AppData\\Local\\Programs\\Pandia\\Pandia.exe"
            )),
        ))
    );
    assert_eq!(
        pandia_prototype::update::parse_self_update(&["pandia".to_string()]),
        None
    );
    // Chemins relatifs refusés : l'assistant tourne depuis un
    // dossier temporaire, ils désigneraient autre chose.
    for relative in [
        vec!["pandia", "--self-update", "4242", "dev\\Pandia"],
        vec!["pandia", "--self-update", "4242", "D:dev\\Pandia"],
        vec![
            "pandia",
            "--self-update",
            "4242",
            "D:\\dev\\Pandia",
            "Programs\\Pandia\\Pandia.exe",
        ],
    ] {
        let args: Vec<String> = relative.iter().map(|s| s.to_string()).collect();
        assert_eq!(pandia_prototype::update::parse_self_update(&args), None);
    }
    // UNC accepté comme absolu.
    let unc: Vec<String> = [
        "pandia",
        "--self-update",
        "4242",
        r"\\serveur\partage\Pandia",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert!(pandia_prototype::update::parse_self_update(&unc).is_some());
}

#[test]
fn decision_mise_a_jour_compare_exe_code_et_github() {
    use pandia_prototype::update::{decide, UpdateDecision};
    let hash = "84077c347a890e374433273d85e86e1714961eda";
    // Tout aligné.
    assert_eq!(decide("84077c3", hash, hash), UpdateDecision::UpToDate);
    // GitHub a avancé.
    assert_eq!(
        decide("84077c3", hash, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        UpdateDecision::PullAndBuild
    );
    // Cas réel 0.2.3 -> 0.2.4 : code téléchargé, exe ancien,
    // HEAD local = origin/main. Recompiler, pas « Déjà à jour ».
    assert_eq!(
        decide("6daf723", hash, hash),
        UpdateDecision::RebuildOnly
    );
    // Hash compilé inconnu : ne prouve rien, recompiler.
    assert_eq!(decide("inconnu", hash, hash), UpdateDecision::RebuildOnly);
    assert_eq!(decide("", hash, hash), UpdateDecision::RebuildOnly);
}

#[test]
fn identite_processus_faisceau_complet() {
    use pandia_prototype::process::{
        classify_candidate, identity_from_args, identity_matches, identity_to_args,
        CandidateClass, ProcessIdentity,
    };
    let parent = ProcessIdentity {
        pid: 4242,
        creation_filetime: 133_800_000_000_000_000,
        exe_path: r"D:\dev\Pandia\rust\target\release\pandia-prototype.exe".into(),
        exe_file: Some((0x1234_5678, 987_654)),
        sid: "S-1-5-21-1000-2000-3000-1001".into(),
        session_id: 1,
    };
    // Transmission parent -> assistant en arguments, aller-retour.
    let mut args: Vec<String> = [
        "pandia",
        "--self-update",
        "4242",
        r"D:\dev\Pandia",
        r"D:\dev\Pandia\rust\target\release\pandia-prototype.exe",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    args.extend(identity_to_args(&parent));
    // Les arguments historiques restent lisibles tels quels :
    // un assistant ancien ignore l'identité, un assistant 0.4.7
    // la relit en faisceau complet.
    assert!(pandia_prototype::update::parse_self_update(&args).is_some());
    assert_eq!(identity_from_args(&args, 4242), Some(parent.clone()));
    assert!(identity_matches(&parent, &parent));
    // PID réutilisé par un nouvel exemplaire du même exe :
    // création différente, jamais confondu avec le parent.
    let mut reused = parent.clone();
    reused.creation_filetime += 10_000_000;
    assert!(!identity_matches(&parent, &reused));
    // Autre utilisateur : jamais fermable par l'assistant.
    let mut other = parent.clone();
    other.sid = "S-1-5-21-1000-2000-3000-1002".into();
    assert_eq!(
        classify_candidate(&other, &parent.sid, parent.session_id),
        CandidateClass::OtherUserOrSession
    );
    assert_eq!(
        classify_candidate(&parent, &parent.sid, parent.session_id),
        CandidateClass::SameUserSession
    );
}

#[test]
fn drapeaux_detaches_sortie_job_object() {
    use pandia_prototype::update::detached_creation_flags;
    // Valeurs API Windows : BREAKAWAY 0x01000000, NEW_GROUP
    // 0x200, DETACHED 0x8. Sans breakaway, un assistant lancé
    // depuis `cargo run` meurt avec le Job Object du parent.
    assert_eq!(detached_creation_flags(true), 0x0100_0208);
    assert_eq!(detached_creation_flags(false), 0x0000_0208);
}

#[test]
fn handshake_et_chemins_staging_mise_a_jour() {
    use pandia_prototype::update::{
        dead_exe_for, handshake_path_in, parse_handshake, previous_exe_for, relaunch_workdir,
        staged_exe,
        staging_target_dir, RELAUNCH_VERIFY_WINDOW,
    };
    // Fenêtre de vérification de relance : 5 s, try_wait fait foi.
    assert_eq!(RELAUNCH_VERIFY_WINDOW, std::time::Duration::from_secs(5));
    let temp = std::path::Path::new("C:\\Temp");
    assert_eq!(
        handshake_path_in(temp, 4242),
        temp.join("pandia-updater-4242.ready")
    );
    assert_eq!(parse_handshake(" 9876\n"), Some(9876));
    assert_eq!(parse_handshake("pas un pid"), None);
    assert_eq!(parse_handshake(""), None);

    let repo = std::path::Path::new("D:\\dev\\Pandia");
    assert_eq!(
        staging_target_dir(repo),
        repo.join("rust/target/update-staging")
    );
    assert!(staged_exe(repo).starts_with(staging_target_dir(repo).join("release")));
    // Sauvegarde à côté de la cible, installée ou développement.
    let installed = std::path::Path::new(
        "C:\\Users\\redouane\\AppData\\Local\\Programs\\Pandia\\Pandia.exe",
    );
    assert!(previous_exe_for(installed)
        .to_string_lossy()
        .contains("Pandia.previous"));
    assert!(dead_exe_for(installed)
        .to_string_lossy()
        .ends_with("Pandia.exe.dead"));
    assert_eq!(
        relaunch_workdir(repo, installed),
        installed.parent().unwrap()
    );
    let dev_exe = repo.join("rust/target/release/pandia-prototype.exe");
    assert_eq!(relaunch_workdir(repo, &dev_exe), repo.join("rust"));
}

#[test]
fn resolution_outil_hors_path() {
    use pandia_prototype::update::resolve_in;
    let base = std::env::temp_dir().join(format!("pandia-tools-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let cargo = base.join("cargo.exe");
    std::fs::write(&cargo, "").unwrap();
    // PATH vide : l'emplacement connu de repli est utilisé.
    assert_eq!(
        resolve_in("cargo", Some(std::ffi::OsStr::new("")), &[cargo.clone()]),
        cargo
    );
    // Introuvable partout : nom nu, l'erreur le dira clairement.
    assert_eq!(
        resolve_in("cargo", None, &[]),
        std::path::PathBuf::from("cargo")
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn nettoyage_anciens_assistants_temporaires_sur() {
    use pandia_prototype::update::{
        cleanup_stale_helpers_in, is_stale_helper_name, is_stale_ready_name,
    };
    assert!(is_stale_helper_name("pandia-updater-4242.exe", 9999));
    assert!(is_stale_ready_name("pandia-updater-4242.ready", 9999));
    // Jamais l'assistant du processus courant, jamais un autre fichier.
    assert!(!is_stale_helper_name("pandia-updater-9999.exe", 9999));
    assert!(!is_stale_ready_name("pandia-updater-9999.ready", 9999));
    assert!(!is_stale_helper_name("pandia-updater-abc.exe", 9999));
    assert!(!is_stale_ready_name("pandia-updater-abc.ready", 9999));
    assert!(!is_stale_helper_name("autre-4242.exe", 9999));
    assert!(!is_stale_helper_name("pandia-updater-4242.dll", 9999));
    assert!(!is_stale_ready_name("pandia-updater-4242.exe", 9999));

    let base = std::env::temp_dir().join(format!("pandia-helpers-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    for name in [
        "pandia-updater-4242.exe",
        "pandia-updater-4242.ready",
        "pandia-updater-9999.exe",
        "pandia-updater-9999.ready",
        "pandia-update.log",
    ] {
        std::fs::write(base.join(name), "").unwrap();
    }
    // Trop récents pour le seuil production : rien ne part.
    assert_eq!(
        cleanup_stale_helpers_in(&base, 9999, std::time::Duration::from_secs(24 * 3600)),
        0
    );
    // Seuil zéro (test) : ancien assistant et son handshake
    // orphelin partent, ceux du processus courant restent.
    assert_eq!(
        cleanup_stale_helpers_in(&base, 9999, std::time::Duration::ZERO),
        2
    );
    assert!(!base.join("pandia-updater-4242.exe").exists());
    assert!(!base.join("pandia-updater-4242.ready").exists());
    assert!(base.join("pandia-updater-9999.exe").exists());
    assert!(base.join("pandia-updater-9999.ready").exists());
    assert!(base.join("pandia-update.log").exists());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn titre_propre_et_bibliotheque() {
    use pandia_prototype::library::{list_section_in, useful_resume, Section, Store};
    use pandia_prototype::logic::{clean_title, clean_title_parts};
    assert_eq!(
        clean_title("D:\\Films\\Clayface.2026.MULTi.VFF.1080p.WEB-DL.x265.mkv"),
        "Clayface 2026"
    );
    assert_eq!(
        clean_title("Ma.Serie.S01E02.VOSTFR.720p.mkv"),
        "Ma Serie S01 E02"
    );
    assert_eq!(clean_title_parts("Clayface.2026.MULTi.mkv").title, "Clayface");
    assert_eq!(
        clean_title_parts("Clayface.2026.MULTi.mkv").detail.as_deref(),
        Some("2026")
    );
    assert_eq!(useful_resume(1200.0, 6509.0), Some(1200.0));
    assert_eq!(useful_resume(5.0, 6509.0), None);

    let base = std::env::temp_dir().join(format!("pandia-lib-int-{}", std::process::id()));
    let videos = base.join("Videos");
    let downloads = base.join("Downloads");
    std::fs::create_dir_all(&videos).unwrap();
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::write(videos.join("Clayface.2026.MULTi.1080p.mkv"), b"x").unwrap();
    std::fs::write(videos.join("Clayface.2026.MULTi.1080p.jpg"), b"poster").unwrap();
    std::fs::write(downloads.join("Autre.2023.mp4"), b"x").unwrap();
    let mut store = Store::default();
    let clayface = videos
        .join("Clayface.2026.MULTi.1080p.mkv")
        .to_string_lossy()
        .into_owned();
    store.toggle_favorite(&clayface);
    store.set_resume(&clayface, 1200.0, 6509.0);
    let library = list_section_in(Section::Library, &store, Some(&videos), Some(&downloads));
    assert_eq!(library.len(), 2);
    let entry = library.iter().find(|e| e.title == "Clayface").unwrap();
    assert_eq!(entry.title_detail.as_deref(), Some("2026"));
    assert!(entry.poster_path.is_some());
    assert!(entry.favorite);
    assert_eq!(entry.resume, Some(1200.0));
    let favorites = list_section_in(Section::Favorites, &store, Some(&videos), Some(&downloads));
    assert_eq!(favorites.len(), 1);
    // Persistance JSON aller-retour sur disque.
    let store_file = base.join("config").join("library.json");
    store.library_dir = Some(videos.to_string_lossy().into_owned());
    store.save(&store_file).unwrap();
    assert_eq!(Store::load(&store_file), store);
    // Dossier choisi persistant : Bibliothèque ne scanne que lui.
    let chosen = list_section_in(Section::Library, &store, Some(&videos), Some(&downloads));
    assert_eq!(chosen.len(), 1);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn echappement_windows_et_powershell_sans_injection() {
    use pandia_prototype::update::{
        base64_encode, parse_wmi_output, powershell_encoded_command,
        powershell_single_quote, quote_windows_arg, scheduled_task_name, windows_command_line,
        wmi_create_script,
    };
    // Règles CommandLineToArgvW.
    assert_eq!(quote_windows_arg("simple"), "simple");
    assert_eq!(quote_windows_arg(""), "\"\"");
    assert_eq!(quote_windows_arg(r"D:\Mes Films\a b"), "\"D:\\Mes Films\\a b\"");
    assert_eq!(quote_windows_arg("a\"b"), "\"a\\\"b\"");
    assert_eq!(quote_windows_arg("dossier\\"), "dossier\\");
    assert_eq!(quote_windows_arg("dossier espace\\"), "\"dossier espace\\\\\"");
    // Un nom hostile ne crée pas d'argument supplémentaire.
    let line = windows_command_line(
        Path::new(r"C:\Temp\pandia-updater-1.exe"),
        &["--self-update".into(), "42".into(), "D:\\dev\\Pandia\"; calc".into()],
    );
    assert!(line.contains("\\\"; calc"), "{line}");

    // PowerShell : apostrophe doublée, rien ne sort de la chaîne.
    assert_eq!(powershell_single_quote("l'été $x `y`"), "'l''été $x `y`'");
    let script = wmi_create_script(&line, Path::new(r"D:\dev\Pandia"));
    assert!(script.contains("Win32_Process"));
    assert!(script.contains("CurrentDirectory='D:\\dev\\Pandia'"));
    assert!(script.contains("PANDIA_WMI_RETURN="));
    assert!(script.contains("PANDIA_WMI_PID="));

    // Encodage -EncodedCommand : UTF-16LE + base64 maison.
    assert_eq!(base64_encode(b""), "");
    assert_eq!(base64_encode(b"f"), "Zg==");
    assert_eq!(base64_encode(b"fo"), "Zm8=");
    assert_eq!(base64_encode(b"foo"), "Zm9v");
    // "A" en UTF-16LE = 41 00 -> "QQA=".
    assert_eq!(powershell_encoded_command("A"), "QQA=");

    assert_eq!(
        parse_wmi_output("PANDIA_WMI_RETURN=0\r\nPANDIA_WMI_PID=23660\r\n"),
        Some((0, 23660))
    );
    assert_eq!(parse_wmi_output("rien"), None);
    assert_eq!(scheduled_task_name(22472, 1797351399), "PandiaUpdate-22472-1797351399");

}
