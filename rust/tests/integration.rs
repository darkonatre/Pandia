//! Tests d'intégration : les composants travaillent ensemble,
//! sans exiger Windows ni une vraie DLL libmpv.
//!
//! Les tests qui ont besoin de la vraie DLL / d'un vrai film sont
//! marqués `#[ignore]` avec la raison : ils se lancent à la main
//! sous Windows avec `cargo test -- --ignored` (voir TESTS.md).

use std::path::{Path, PathBuf};

use pandia_prototype::logic::{
    clamp_volume, dll_candidates, drag_time_label, fill_width, format_remaining, format_time, is_supported_video, key_action,
    load_command, progress_ratio, ratio_from_pointer, seek_absolute_command, seek_from_ratio,
    seek_relative_command, seek_relative_target, should_hide_pill, speed_at, speed_command,
    speed_label, stop_command, thumb_center_x, track_command, track_label, video_arg,
    volume_from_ratio, volume_percent_label, KeyAction, PlaybackState, Track, TrackKind,
    MPV_OPTIONS, SPEEDS, VIDEO_EXTENSIONS,
};
use pandia_prototype::mpv::check_dll;

#[test]
fn dll_absente_erreur_propre_pas_de_crash() {
    let candidates = vec![
        PathBuf::from("dossier-inexistant-pandia/libmpv-2.dll"),
        PathBuf::from("autre-dossier-inexistant/libmpv-2.dll"),
    ];
    let err = check_dll(&candidates).expect_err("une DLL absente doit donner une erreur");
    assert!(err.contains("libmpv-2.dll introuvable"), "message clair attendu : {err}");
    assert!(err.contains("README"), "le message doit dire quoi faire : {err}");
}

#[test]
fn chemins_dll_et_chargement_absent_coherents() {
    // Les chemins construits par logic, pointés vers un dossier vide,
    // doivent produire la même erreur propre via mpv::check_dll.
    let dir = Path::new("dossier-vide-pandia/target/release");
    let err = check_dll(&dll_candidates(Some(dir))).expect_err("aucune DLL dans un dossier vide");
    assert!(err.contains("introuvable"));
}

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
fn enchainement_ouverture_lecture_pause_retour() {
    // Le scénario complet de la pilule, côté logique pure.
    let args = vec!["pandia".to_string(), "D:/videos/Clayface.mkv".to_string()];
    let path = video_arg(&args).expect("vidéo passée en argument");
    assert!(is_supported_video(Path::new(&path)));
    assert_eq!(load_command(&path), ["loadfile", "D:/videos/Clayface.mkv"]);

    let mut state = PlaybackState::open();
    assert!(state.is_playing() && !state.is_paused());
    state = state.toggle_pause();
    assert!(state.is_paused());
    state = state.toggle_pause();
    assert!(!state.is_paused());
    assert_eq!(stop_command(), ["stop"]);
    assert_eq!(state.back_home(), PlaybackState::Home);
}

#[test]
fn enchainement_progression_seek_volume_affichage() {
    // Film de 1 h 48 min 29 s, comme le MKV de test de Redouane.
    let duration = 6509.0;
    let position = seek_from_ratio(0.5, duration);
    assert_eq!(progress_ratio(position, duration), 0.5);
    assert_eq!(format_time(position), "54:14");
    assert_eq!(format_time(duration), "1:48:29");

    // +10 s près de la fin : borné, et la commande mpv suit.
    let target = seek_relative_target(duration - 3.0, 10.0, duration);
    assert_eq!(target, duration);
    assert_eq!(
        seek_absolute_command(target, duration),
        ["seek", "6509", "absolute"]
    );
    assert_eq!(seek_relative_command(10.0), ["seek", "10", "relative"]);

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
    assert_eq!(drag_time_label(ratio, duration), format_time(target));
    assert_eq!(
        seek_absolute_command(target, duration),
        ["seek", target.to_string().as_str(), "absolute"]
    );
    // Extrémités : début et fin exacts du film.
    assert_eq!(drag_time_label(ratio_from_pointer(0.0, 600.0, 8.0), duration), "0:00");
    assert_eq!(
        drag_time_label(ratio_from_pointer(600.0, 600.0, 8.0), duration),
        "1:48:29"
    );
}

#[test]
fn enchainement_poignee_volume_pourcentage() {
    // Mini-barre de 104 px : pointeur -> ratio -> volume -> étiquette,
    // et la poignée revient exactement sous le pointeur.
    let ratio = ratio_from_pointer(52.0, 104.0, 8.0);
    assert_eq!(thumb_center_x(ratio, 104.0, 8.0), 52.0);
    let volume = volume_from_ratio(ratio);
    assert_eq!(volume_percent_label(volume), "50 %");
    assert_eq!(volume_percent_label(volume_from_ratio(1.0)), "100 %");
    assert_eq!(volume_percent_label(volume_from_ratio(0.0)), "0 %");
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
}

#[test]
fn menu_vitesses_et_raccourcis() {
    // Chaque ligne du menu vitesse donne une commande mpv valide.
    for (i, speed) in SPEEDS.iter().enumerate() {
        assert_eq!(speed_at(i as i32), *speed);
        assert_eq!(
            speed_command(*speed),
            ["set", "speed", speed.to_string().as_str()]
        );
        assert!(!speed_label(*speed).is_empty());
    }
    assert_eq!(key_action("space", true), Some(KeyAction::TogglePause));
    assert_eq!(key_action("f", true), Some(KeyAction::ToggleFullscreen));
    assert_eq!(key_action("escape", true), Some(KeyAction::ExitFullscreenOrMenu));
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
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.to_path_buf()));
    check_dll(&dll_candidates(exe_dir.as_deref())).expect("DLL présente");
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
fn barre_blanche_temps_restant_et_poignee_coherents() {
    // Chaîne complète façon MacLC sur le film de test (1:48:29) :
    // position -> ratio -> remplissage blanc arrêté au centre de la
    // poignée, et temps restant en négatif à droite.
    let duration = 6509.0;
    let position = 2069.0; // 34:29, vu dans la vidéo de Redouane
    let ratio = progress_ratio(position, duration);
    let width = 560.0; // largeur utile typique de la barre dans la pilule
    assert_eq!(8.0 + fill_width(ratio, width, 8.0), thumb_center_x(ratio, width, 8.0));
    assert_eq!(format_time(position), "34:29");
    assert_eq!(format_remaining(position, duration), "-1:14:00");
    // Pendant le glissement, l'étiquette unique suit la poignée.
    let drag_ratio = ratio_from_pointer(8.0 + fill_width(ratio, width, 8.0), width, 8.0);
    assert_eq!(drag_time_label(drag_ratio, duration), "34:29");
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
        pandia_prototype::update::repo_root_from(&exe),
        Some(base.clone())
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn repo_root_introuvable_hors_depot() {
    let exe = std::path::Path::new("/tmp/ailleurs/pandia-prototype.exe");
    assert_eq!(pandia_prototype::update::repo_root_from(exe), None);
}

#[test]
fn parse_self_update_args() {
    let args: Vec<String> = ["pandia", "--self-update", "4242", "D:\\dev\\Pandia"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(
        pandia_prototype::update::parse_self_update(&args),
        Some((4242, std::path::PathBuf::from("D:\\dev\\Pandia")))
    );
    assert_eq!(
        pandia_prototype::update::parse_self_update(&["pandia".to_string()]),
        None
    );
}
