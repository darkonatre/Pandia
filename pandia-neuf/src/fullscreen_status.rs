//! Heure + batterie en plein écran façon IINA : quand les
//! contrôles sont visibles en plein écran, le haut de
//! l'écran dit l'heure locale et, sur un portable,
//! l'état de la batterie. Sur un PC fixe sans batterie,
//! l'heure seule est affichée, honnêtement : jamais un
//! pourcentage inventé.
//!
//! Logique pure et testable : l'heure vient de
//! `osd_time::local_clock` (déjà validée, jamais d'UTC
//! déguisé) et la batterie de `GetSystemPowerStatus`
//! sous Windows, décodée par `decode_power`. Hors
//! Windows, pas de batterie lue : heure seule.

use crate::osd_time::Clock;

/// Batterie réelle lue sur le système : pourcentage
/// borné 0–100 et charge en cours dite, jamais devinée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
    /// Secteur branché (`None` si Windows ne sait pas).
    pub on_ac: Option<bool>,
}

/// Décode les trois octets utiles de `SYSTEM_POWER_STATUS`
/// (documentation Microsoft) :
/// - `ac_line` : 0 batterie, 1 secteur, 255 inconnu ;
/// - `battery_flag` : 8 = en charge, 128 = pas de batterie
///   système (PC fixe), 255 = état inconnu, les bits
///   1/2/4 (pleine/faible/critique) ne changent rien ici,
///   et 0 = niveau moyen (33–66 %, aucun bit de niveau) :
///   une vraie batterie, pas un inconnu ;
/// - `percent` : 0–100, 255 = inconnu.
///
/// `None` dès qu'il n'y a pas de batterie ou que l'état
/// est inconnu : l'appelant affiche alors l'heure seule
/// plutôt qu'un chiffre faux. Un pourcentage hors plage
/// (101–254, jamais documenté) est borné à 100.
pub fn decode_power(ac_line: u8, battery_flag: u8, percent: u8) -> Option<Battery> {
    if battery_flag == 255 || battery_flag & 128 != 0 || percent == 255 {
        return None;
    }
    Some(Battery {
        percent: percent.min(100),
        charging: battery_flag & 8 != 0,
        on_ac: match ac_line {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
    })
}

/// Batterie du système, sans dépendance : Windows lit
/// `GetSystemPowerStatus`, les autres plateformes ne
/// prétendent rien (`None`, heure seule).
pub fn system_battery() -> Option<Battery> {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemPowerStatus {
            ac_line_status: u8,
            battery_flag: u8,
            battery_life_percent: u8,
            system_status_flag: u8,
            battery_life_time: u32,
            battery_full_life_time: u32,
        }
        // Forme documentée verrouillée à la compilation :
        // 4 octets + 2 DWORD = 12 octets, jamais une taille
        // devinée qui lirait de travers.
        const _: () = assert!(std::mem::size_of::<SystemPowerStatus>() == 12);
        extern "system" {
            fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
        }
        let mut status = SystemPowerStatus {
            ac_line_status: 255,
            battery_flag: 255,
            battery_life_percent: 255,
            system_status_flag: 0,
            battery_life_time: 0,
            battery_full_life_time: 0,
        };
        // Sûr : structure locale de la forme documentée
        // (12 octets), l'API ne fait que la remplir et
        // rend 0 en cas d'échec, auquel cas on ne lit rien.
        let ok = unsafe { GetSystemPowerStatus(&mut status) };
        if ok == 0 {
            return None;
        }
        decode_power(
            status.ac_line_status,
            status.battery_flag,
            status.battery_life_percent,
        )
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Libellé de la pilule plein écran : « 21:47 » sur PC
/// fixe, « 21:47 · Batterie 82 % » sur portable,
/// « · en charge » quand ça charge, « · branchée » quand
/// le secteur est là sans charge (pleine ou en maintien).
/// Heure illisible : batterie seule si elle existe,
/// sinon chaîne vide (rien d'affiché, rien d'inventé).
pub fn status_label(clock: Option<Clock>, battery: Option<Battery>, lang_en: bool) -> String {
    let heure = clock.map(|c| format!("{:02}:{:02}", c.hour, c.minute));
    let batterie = battery.map(|b| {
        let etat = if b.charging {
            if lang_en { " · charging" } else { " · en charge" }
        } else if b.on_ac == Some(true) {
            if lang_en { " · plugged in" } else { " · branchée" }
        } else {
            ""
        };
        if lang_en {
            format!("Battery {} %{etat}", b.percent)
        } else {
            format!("Batterie {} %{etat}", b.percent)
        }
    });
    match (heure, batterie) {
        (Some(h), Some(b)) => format!("{h} · {b}"),
        (Some(h), None) => h,
        (None, Some(b)) => b,
        (None, None) => String::new(),
    }
}

/// La pilule ne vit qu'en plein écran avec un média,
/// liée à la visibilité des contrôles : elle suit
/// l'auto-masquage de l'OSC, sauf en dockée haute où
/// titre, menus et barre sont permanents (elle l'est
/// donc aussi, posée sous la barre côté interface).
/// Musique et mini/PiP exclus : leur fenêtre n'est pas
/// un plein écran vidéo.
pub fn should_show(
    fullscreen: bool,
    has_media: bool,
    osc_visible: bool,
    osc_position: i32,
    music: bool,
    mini: bool,
) -> bool {
    fullscreen && has_media && !music && !mini && (osc_visible || osc_position == 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodage_batterie_windows() {
        // Portable sur batterie, 82 %.
        assert_eq!(
            decode_power(0, 1, 82),
            Some(Battery { percent: 82, charging: false, on_ac: Some(false) })
        );
        // En charge : bit 8, secteur branché.
        assert_eq!(
            decode_power(1, 8 | 1, 82),
            Some(Battery { percent: 82, charging: true, on_ac: Some(true) })
        );
        // Pleine branchée, plus en charge.
        assert_eq!(
            decode_power(1, 1, 100),
            Some(Battery { percent: 100, charging: false, on_ac: Some(true) })
        );
        // Moyen (33–66 %) : drapeau 0, vraie batterie.
        assert_eq!(
            decode_power(0, 0, 50),
            Some(Battery { percent: 50, charging: false, on_ac: Some(false) })
        );
        // Faible/critique : le pourcentage dit tout.
        assert_eq!(decode_power(0, 2, 20).unwrap().percent, 20);
        assert_eq!(decode_power(0, 4, 5).unwrap().percent, 5);
        // Secteur inconnu : dit comme inconnu, pas deviné.
        assert_eq!(decode_power(255, 1, 50).unwrap().on_ac, None);
    }

    #[test]
    fn pc_fixe_et_inconnus_heure_seule() {
        // PC fixe : drapeau 128, même avec un pourcentage
        // résiduel, aucune batterie n'est prétendue.
        assert_eq!(decode_power(1, 128, 255), None);
        assert_eq!(decode_power(1, 128, 100), None);
        // État ou pourcentage inconnu : rien d'inventé.
        assert_eq!(decode_power(0, 255, 82), None);
        assert_eq!(decode_power(0, 1, 255), None);
        // Hors plage documentée : borné, jamais > 100.
        assert_eq!(decode_power(0, 1, 254).unwrap().percent, 100);
        assert_eq!(decode_power(0, 1, 0).unwrap().percent, 0);
    }

    #[test]
    fn libelle_heure_et_batterie() {
        let clock = Clock::new(21, 47, 5);
        // PC fixe : heure seule, sans secondes (barre IINA).
        assert_eq!(status_label(clock, None, false), "21:47");
        assert_eq!(status_label(Clock::new(8, 5, 9), None, false), "08:05");
        // Portable : pourcentage, charge et secteur dits.
        let sur_batterie = decode_power(0, 1, 82);
        assert_eq!(
            status_label(clock, sur_batterie, false),
            "21:47 · Batterie 82 %"
        );
        let en_charge = decode_power(1, 8, 82);
        assert_eq!(
            status_label(clock, en_charge, false),
            "21:47 · Batterie 82 % · en charge"
        );
        let branchee = decode_power(1, 1, 100);
        assert_eq!(
            status_label(clock, branchee, false),
            "21:47 · Batterie 100 % · branchée"
        );
        // Anglais distinct, mêmes chiffres.
        assert_eq!(
            status_label(clock, en_charge, true),
            "21:47 · Battery 82 % · charging"
        );
        assert_eq!(
            status_label(clock, branchee, true),
            "21:47 · Battery 100 % · plugged in"
        );
        // Heure illisible : batterie seule ; rien de lisible :
        // vide, la pilule se retire au lieu d'inventer.
        assert_eq!(status_label(None, sur_batterie, false), "Batterie 82 %");
        assert_eq!(status_label(None, None, false), "");
    }

    #[test]
    fn visibilite_liee_osc() {
        // Plein écran + média + contrôles visibles : là.
        assert!(should_show(true, true, true, 0, false, false));
        // Auto-masquage OSC : elle part avec les contrôles,
        // flottante comme dockée bas.
        assert!(!should_show(true, true, false, 0, false, false));
        assert!(!should_show(true, true, false, 1, false, false));
        // Dockée haute permanente : elle reste, sous la barre.
        assert!(should_show(true, true, false, 2, false, false));
        // Hors plein écran ou sans média : jamais.
        assert!(!should_show(false, true, true, 0, false, false));
        assert!(!should_show(true, false, true, 0, false, false));
        // Musique et mini exclus même en plein écran forcé.
        assert!(!should_show(true, true, true, 0, true, false));
        assert!(!should_show(true, true, true, 0, false, true));
        // Position inconnue = flottante, pas permanente.
        assert!(!should_show(true, true, false, 7, false, false));
    }

    #[test]
    fn garde_ui_pilule_sans_zone_tactile() {
        // Pilule haut plein écran : aucune TouchArea (les
        // clics traversent vers la vidéo, leçon du 18 déc.),
        // fondu du réglage Animations, dockée haute posée
        // sous titre + menus + barre (122 × k, comme l'OSD)
        // sans recouvrement, sidebar décalée, musique/mini
        // exclus dans la condition même.
        let ui = include_str!("../ui/app.slint").replace("\r\n", "\n");
        let debut = ui.find("Heure + batterie plein écran façon IINA : pilule").expect("pilule");
        let reste = &ui[debut..];
        let fin = reste.find("\n    // Deux sidebars").expect("fin pilule");
        let pilule = &reste[..fin];
        assert!(!pilule.contains("TouchArea {"), "pilule bloquant les clics");
        assert!(
            pilule.contains("root.fullscreen && root.has-media && !root.music-mode && !root.mini-mode"),
            "condition plein écran/musique/mini absente"
        );
        assert!(
            pilule.contains("(root.osc-visible || root.osc-position == 2)"),
            "lien visibilité OSC absent"
        );
        assert!(
            pilule.contains("animate opacity { duration: root.fade-dur;"),
            "fondu animations absent"
        );
        assert!(
            pilule.contains("root.osc-position == 2 ? root.osc-top-y + root.osc-dock-h + 10px * root.k : root.osc-top-y + 8px * root.k"),
            "dockée haute recouverte"
        );
        assert!(
            pilule.contains("root.video-zone-x + root.video-zone-w"),
            "sidebar recouvrant la pilule"
        );
        assert!(
            ui.contains("in-out property <bool> fullscreen: false;")
                && ui.contains("in-out property <string> fullscreen-status: \"\";"),
            "propriétés pilule absentes"
        );
    }
}
