//! Bouton Réglages > Général « Choisir Pandia par défaut
//! dans Windows… », façon IINA/distribuable : on ouvre la
//! page Windows *Applications par défaut*, on ne force
//! jamais l'association. Aucun registre n'est écrit ici,
//! `UserChoice` n'est jamais touché : le choix appartient
//! à l'utilisateur dans les réglages Windows.
//!
//! URI documentée par Microsoft : `ms-settings:defaultapps`
//! ouvre la page générale ; depuis Windows 11 21H2/22H2
//! (mise à jour cumulative 2023-04) et 23H2+, le paramètre
//! `registeredAppUser=<nom>` ouvre directement la page de
//! l'application enregistrée par utilisateur sous
//! `HKCU\Software\RegisteredApplications`. C'est exactement
//! l'enregistrement opt-in posé par `install.ps1
//! -RegisterAssociations` (voir `install::registry_plan`,
//! valeur `PandiaNeuf`). Si l'ouverture ciblée échoue
//! (Windows plus ancien, politique, shell en erreur), on
//! retombe sur la page générale ; si elle échoue aussi,
//! l'échec est dit, jamais avalé. Pandia absent de la page
//! (copie non installée ou associations non demandées) :
//! la notice le dit et renvoie à l'installation avec les
//! associations proposées.

/// Page générale *Applications par défaut* de Windows.
pub const GENERAL_URI: &str = "ms-settings:defaultapps";

/// Page ciblée sur Pandia. Le nom est celui de la valeur
/// `HKCU\Software\RegisteredApplications` posée par
/// l'installation opt-in : `install::APP_NAME`
/// (`PandiaNeuf`), sans caractère à échapper en URI.
/// Un test verrouille l'égalité avec le plan de registre.
pub const TARGETED_URI: &str =
    "ms-settings:defaultapps?registeredAppUser=PandiaNeuf";

/// Résultat d'une demande d'ouverture, dit tel quel à
/// l'utilisateur (notice FR/EN ci-dessous).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchOutcome {
    /// URI ciblée acceptée par le shell. Sur un Windows
    /// qui ignore le paramètre (avant la mise à jour
    /// 2023-04) ou sans enregistrement opt-in, la page
    /// générale s'ouvre à la place : le succès du shell
    /// ne prouve pas la page ciblée, et la notice ne le
    /// prétend pas (« choisis Pandia », absent dit).
    Opened,
    /// Ouverture ciblée refusée, page générale ouverte :
    /// l'utilisateur doit y chercher Pandia.
    GeneralFallback,
    /// Hors Windows : rien n'a été tenté.
    Unsupported,
    /// Les deux ouvertures ont échoué : codes d'erreur
    /// Windows (`GetLastError`) des deux tentatives.
    Failed { targeted: u32, general: u32 },
}

/// Enchaînement pur et testable : URI ciblée d'abord,
/// page générale seulement si la ciblée échoue, échec
/// complet dit avec les deux codes d'erreur Windows.
/// `open` rend `Ok(())` ou le code d'erreur du shell.
pub fn launch_with<F: FnMut(&str) -> Result<(), u32>>(
    mut open: F,
) -> LaunchOutcome {
    let targeted = match open(TARGETED_URI) {
        Ok(()) => return LaunchOutcome::Opened,
        Err(code) => code,
    };
    match open(GENERAL_URI) {
        Ok(()) => LaunchOutcome::GeneralFallback,
        Err(general) => LaunchOutcome::Failed { targeted, general },
    }
}

/// Ouvre les *Applications par défaut* Windows. Hors
/// Windows, aucun appel système n'est tenté.
pub fn open_default_apps() -> LaunchOutcome {
    #[cfg(windows)]
    {
        launch_with(shell_execute_open)
    }
    #[cfg(not(windows))]
    {
        LaunchOutcome::Unsupported
    }
}

#[cfg(windows)]
#[link(name = "shell32")]
extern "system" {
    /// `info` pointe sur un `SHELLEXECUTEINFOW` complet
    /// (défini dans `shell_execute_open`, taille assertée).
    fn ShellExecuteExW(
        info: *mut std::ffi::c_void,
    ) -> i32;
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetLastError() -> u32;
}

/// `ShellExecuteExW` lié directement à `shell32`
/// (bibliothèque système connue de Windows, aucun
/// chargement dynamique par nom, aucune dépendance
/// ajoutée), drapeau `SEE_MASK_FLAG_NO_UI` : en cas
/// d'échec, Windows n'affiche pas sa propre boîte de
/// dialogue, notre notice dit l'erreur avec son code.
/// Appelants : URI constante du module, adresse
/// http/https validée par `launch::is_browser_url`, ou
/// capture réservée et identité revérifiée par
/// `screenshot::open_for_edit` — jamais une saisie brute.
/// Le verbe est une constante de l'appelant (`open`/`edit`).
#[cfg(windows)]
pub(crate) fn shell_execute_open(uri: &str) -> Result<(), u32> {
    shell_execute_verb("open", uri)
}

#[cfg(windows)]
pub(crate) fn shell_execute_verb(
    verb_name: &str,
    uri: &str,
) -> Result<(), u32> {
    use std::ffi::c_void;

    /// `SHELLEXECUTEINFOW` de `shellapi.h`, disposition
    /// vérifiée par l'assert de taille ci-dessous : une
    /// dérive casse la compilation, pas l'exécution.
    #[repr(C)]
    struct ShellExecuteInfoW {
        cb_size: u32,
        mask: u32,
        hwnd: *mut c_void,
        verb: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show: i32,
        inst_app: *mut c_void,
        id_list: *mut c_void,
        class: *const u16,
        key_class: *mut c_void,
        hot_key: u32,
        icon_or_monitor: *mut c_void,
        process: *mut c_void,
    }
    const _: () = assert!(
        std::mem::size_of::<ShellExecuteInfoW>()
            == if cfg!(target_pointer_width = "64") { 112 } else { 60 }
    );
    // Décalages des champs utilisés, disposition
    // `shellapi.h` : taille seule ne suffit pas, l'ordre
    // `repr(C)` et ces offsets verrouillent le layout.
    const _: () = assert!(
        std::mem::offset_of!(ShellExecuteInfoW, verb)
            == if cfg!(target_pointer_width = "64") { 16 } else { 12 }
    );
    const _: () = assert!(
        std::mem::offset_of!(ShellExecuteInfoW, file)
            == if cfg!(target_pointer_width = "64") { 24 } else { 16 }
    );
    const _: () = assert!(
        std::mem::offset_of!(ShellExecuteInfoW, show)
            == if cfg!(target_pointer_width = "64") { 48 } else { 28 }
    );
    const _: () = assert!(
        std::mem::offset_of!(ShellExecuteInfoW, process)
            == if cfg!(target_pointer_width = "64") { 104 } else { 56 }
    );
    const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0400;
    const SW_SHOWNORMAL: i32 = 1;

    let verb: Vec<u16> =
        verb_name.encode_utf16().chain([0]).collect();
    let file: Vec<u16> = uri.encode_utf16().chain([0]).collect();
    let mut info = ShellExecuteInfoW {
        cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        mask: SEE_MASK_FLAG_NO_UI,
        hwnd: std::ptr::null_mut(),
        verb: verb.as_ptr(),
        file: file.as_ptr(),
        parameters: std::ptr::null(),
        directory: std::ptr::null(),
        show: SW_SHOWNORMAL,
        inst_app: std::ptr::null_mut(),
        id_list: std::ptr::null_mut(),
        class: std::ptr::null(),
        key_class: std::ptr::null_mut(),
        hot_key: 0,
        icon_or_monitor: std::ptr::null_mut(),
        process: std::ptr::null_mut(),
    };
    // SAFETY : `info` est initialisée champ par champ,
    // `verb`/`file` vivent jusqu'au retour de l'appel,
    // aucun pointeur ne désigne de mémoire libérée.
    let ok = unsafe {
        ShellExecuteExW(&mut info as *mut ShellExecuteInfoW
            as *mut c_void)
    };
    if ok != 0 {
        Ok(())
    } else {
        // SAFETY : lecture du code d'erreur du thread,
        // juste après l'appel qui vient d'échouer.
        Err(unsafe { GetLastError() })
    }
}

/// Libellé du bouton (Réglages > Général, pied de panneau).
pub fn button_label(lang_en: bool) -> &'static str {
    if lang_en {
        "Choose Pandia as default in Windows…"
    } else {
        "Choisir Pandia par défaut dans Windows…"
    }
}

/// Aide sous le bouton : où ça mène, et le fait que
/// Pandia ne force jamais ce choix.
pub fn hint(lang_en: bool) -> &'static str {
    if lang_en {
        "Opens Windows Settings > Default apps. Pandia never forces this choice."
    } else {
        "Ouvre Paramètres Windows > Applications par défaut. Pandia ne force jamais ce choix."
    }
}

/// Notice affichée après le clic, dans la langue courante.
/// Succès ciblé et repli général sont distingués ; Pandia
/// absent de la page (non installé avec les associations)
/// est dit dans les deux cas ; échec et hors-Windows sont
/// des refus clairs, jamais un silence.
pub fn notice(outcome: LaunchOutcome, lang_en: bool) -> String {
    match (outcome, lang_en) {
        (LaunchOutcome::Opened, false) => {
            "Applications par défaut Windows ouvertes : choisis Pandia. \
             Absent ? Réinstalle avec les associations proposées."
                .into()
        }
        (LaunchOutcome::Opened, true) => {
            "Windows Default apps opened: choose Pandia. \
             Not listed? Reinstall with the proposed file associations."
                .into()
        }
        (LaunchOutcome::GeneralFallback, false) => {
            "Page Applications par défaut ouverte : cherche Pandia. \
             Absent ? Réinstalle avec les associations proposées."
                .into()
        }
        (LaunchOutcome::GeneralFallback, true) => {
            "Default apps page opened: look for Pandia. \
             Not listed? Reinstall with the proposed file associations."
                .into()
        }
        (LaunchOutcome::Unsupported, false) => {
            "Applications par défaut : Windows seulement. \
             Choisis Pandia dans les réglages de ton système."
                .into()
        }
        (LaunchOutcome::Unsupported, true) => {
            "Default apps: Windows only. \
             Choose Pandia in your system settings."
                .into()
        }
        (LaunchOutcome::Failed { targeted, general }, false) => {
            format!(
                "Ouverture des Applications par défaut impossible \
                 (codes Windows {} / {}). Ouvre Paramètres > \
                 Applications > Applications par défaut.",
                targeted, general,
            )
        }
        (LaunchOutcome::Failed { targeted, general }, true) => {
            format!(
                "Could not open Default apps (Windows codes {} / {}). \
                 Open Settings > Apps > Default apps.",
                targeted, general,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_ciblee_alignee_sur_enregistrement_opt_in() {
        // Le nom ciblé est exactement la valeur
        // RegisteredApplications du plan de registre :
        // sans cet alignement, la page ciblée serait vide.
        assert_eq!(
            TARGETED_URI,
            format!(
                "ms-settings:defaultapps?registeredAppUser={}",
                crate::install::APP_NAME
            )
        );
        assert_eq!(GENERAL_URI, "ms-settings:defaultapps");
        let plan = crate::install::registry_plan(
            r"C:\Users\exemple\AppData\Local\Programs\PandiaNeuf\PandiaNeuf.exe",
            r"C:\Users\exemple\AppData\Local\Programs\PandiaNeuf\panda.ico",
        )
        .expect("plan de registre");
        assert!(plan.iter().any(|e| {
            e.key == r"Software\RegisteredApplications"
                && e.value_name.as_deref()
                    == Some(crate::install::APP_NAME)
        }));
        // Jamais de défaut forcé : ni UserChoice ni HKLM
        // dans le plan, et l'URI ne contient que le nom
        // d'application (rien à échapper, rien d'injectable).
        assert!(plan.iter().all(|e| e.hive == "HKCU"));
        assert!(plan.iter().all(|e| !e.key.contains("UserChoice")));
        assert!(TARGETED_URI
            .chars()
            .all(|c| c.is_ascii_alphanumeric()
                || matches!(c, '-' | ':' | '?' | '=')));
    }

    #[test]
    fn enchainement_ciblee_puis_repli_general() {
        // Ciblée acceptée : la page générale n'est pas tentée.
        let mut seen = Vec::new();
        let outcome = launch_with(|uri| {
            seen.push(uri.to_string());
            Ok(())
        });
        assert_eq!(outcome, LaunchOutcome::Opened);
        assert_eq!(seen, [TARGETED_URI]);

        // Ciblée refusée : repli général ouvert.
        let mut seen = Vec::new();
        let outcome = launch_with(|uri| {
            seen.push(uri.to_string());
            if uri == TARGETED_URI { Err(2) } else { Ok(()) }
        });
        assert_eq!(outcome, LaunchOutcome::GeneralFallback);
        assert_eq!(seen, [TARGETED_URI, GENERAL_URI]);

        // Double refus : échec dit, les deux codes gardés.
        let mut calls = 0;
        let outcome = launch_with(|_| {
            calls += 1;
            Err(if calls == 1 { 2 } else { 31 })
        });
        assert_eq!(
            outcome,
            LaunchOutcome::Failed {
                targeted: 2,
                general: 31
            }
        );
    }

    #[test]
    fn libelles_et_notices_fr_en() {
        assert!(button_label(false).contains("par défaut"));
        assert!(button_label(true).contains("as default"));
        assert!(hint(false).contains("ne force jamais"));
        assert!(hint(true).contains("never forces"));
        for lang_en in [false, true] {
            for outcome in [
                LaunchOutcome::Opened,
                LaunchOutcome::GeneralFallback,
                LaunchOutcome::Unsupported,
                LaunchOutcome::Failed {
                    targeted: 2,
                    general: 31,
                },
            ] {
                assert!(!notice(outcome, lang_en).is_empty());
            }
        }
        // Succès : Pandia absent de la page est dit, pas caché.
        assert!(notice(LaunchOutcome::Opened, false)
            .contains("associations proposées"));
        assert!(notice(LaunchOutcome::GeneralFallback, true)
            .contains("look for Pandia"));
        // Échec : codes et chemin manuel, dans les deux langues.
        let fr = notice(
            LaunchOutcome::Failed {
                targeted: 2,
                general: 31,
            },
            false,
        );
        assert!(fr.contains("2 / 31"));
        assert!(fr.contains("Paramètres > Applications"));
        let en = notice(
            LaunchOutcome::Failed {
                targeted: 2,
                general: 31,
            },
            true,
        );
        assert!(en.contains("2 / 31"));
        assert!(en.contains("Settings > Apps > Default apps"));
        assert!(notice(LaunchOutcome::Unsupported, false)
            .contains("Windows seulement"));
    }

    #[test]
    fn bouton_branche_sans_overlay_invisible() {
        // Garde source : bouton en fin de liste de la fenêtre
        // Réglages > Général seulement, clic gaté
        // pareil (jamais d'overlay invisible qui avale les
        // clics, leçon delogo), callback branché côté Rust
        // sur l'ouverture réelle + notice langue courante,
        // aucun champ de réglage factice persisté.
        let ui = include_str!("../ui/app.slint");
        assert!(ui.contains("callback open-default-apps();"));
        assert!(ui.contains(
            "if root.default-apps-visible: FocusScope"
        ));
        assert!(ui.contains(
            "enabled: root.default-apps-visible;"
        ));
        assert!(ui.contains("clicked => { root.open-default-apps(); }"));
        assert!(ui.contains(
            "root.lang-en ? \"Choose Pandia as default in Windows…\""
        ));
        let main = include_str!("main.rs");
        assert!(main.contains("settings_window.on_open_default_apps(move || {"));
        assert!(main.contains(
            "pandia_neuf::default_apps::open_default_apps()"
        ));
        assert!(main.contains("pandia_neuf::default_apps::notice("));
        assert!(main.contains("outcome, app.get_lang_en())"));
        let panels = include_str!("panels.rs");
        assert!(!panels.contains("default_apps"));
    }
}
