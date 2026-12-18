//! OSD « heure actuelle » façon IINA (touche O, cahier
//! design : « raccourci O = heure courante ») et étiquette
//! de durée cliquable durée totale / temps restant.
//!
//! Logique pure et testable : l'heure locale système est
//! injectée (`local_clock` la lit, les tests la fournissent).
//! Jamais d'heure UTC affichée comme locale : si l'horloge
//! locale est illisible, le message le dit au lieu
//! d'inventer une heure fausse d'une ou deux heures.

/// Heure locale validée (0..=23, 0..=59, 0..=59 ; une
/// seconde intercalaire 60 est ramenée à 59).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl Clock {
    pub fn new(hour: u32, minute: u32, second: u32) -> Option<Self> {
        if hour > 23 || minute > 59 || second > 60 {
            return None;
        }
        Some(Self { hour, minute, second: second.min(59) })
    }

    /// « 21:47:05 » (format 24 h français).
    pub fn label(self) -> String {
        format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

/// Heure locale du système, sans dépendance fuseau :
/// `GetLocalTime` sous Windows, `localtime_r` sous Unix.
/// `None` si illisible (jamais un repli UTC mensonger).
pub fn local_clock() -> Option<Clock> {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        extern "system" {
            fn GetLocalTime(time: *mut SystemTime);
        }
        let mut time = SystemTime {
            year: 0, month: 0, day_of_week: 0, day: 0,
            hour: 0, minute: 0, second: 0, milliseconds: 0,
        };
        // Sûr : structure locale de la bonne taille, l'API
        // ne fait que la remplir.
        unsafe { GetLocalTime(&mut time) };
        if time.year == 0 {
            return None;
        }
        Clock::new(
            u32::from(time.hour),
            u32::from(time.minute),
            u32::from(time.second),
        )
    }
    #[cfg(unix)]
    {
        // Sûr : pointeurs vers des variables locales vivantes,
        // `localtime_r` est la variante réentrante, et les
        // types viennent du crate libc (forme exacte de la
        // plateforme, pas un struct tm recopié).
        unsafe {
            let now = libc::time(std::ptr::null_mut());
            if now < 0 {
                return None;
            }
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&now, &mut tm).is_null() {
                return None;
            }
            Clock::new(
                u32::try_from(tm.tm_hour).ok()?,
                u32::try_from(tm.tm_min).ok()?,
                u32::try_from(tm.tm_sec).ok()?,
            )
        }
    }
    #[cfg(not(any(windows, unix)))]
    {
        None
    }
}

fn clean(seconds: f64) -> f64 {
    if seconds.is_finite() && seconds > 0.0 { seconds } else { 0.0 }
}

/// Message OSD de la touche O / menu Lecture.
/// `media` = (position, durée) en secondes, `None` sans
/// média. Durée inconnue (flux, 0) dite honnêtement,
/// position bornée à la durée, pourcentage arrondi.
pub fn osd_message(clock: Option<Clock>, media: Option<(f64, f64)>) -> String {
    let heure = match clock {
        Some(clock) => format!("Heure : {}", clock.label()),
        None => "Heure locale illisible".to_string(),
    };
    let Some((position, duration)) = media else {
        return heure;
    };
    let duration = clean(duration);
    let position = clean(position);
    if duration <= 0.0 {
        return format!(
            "{heure} · position {} · durée inconnue",
            crate::fmt_time(position)
        );
    }
    let position = position.min(duration);
    let remaining = duration - position;
    let percent = (position / duration * 100.0).round() as u32;
    format!(
        "{heure} · {} / {} · reste {} · {percent} %",
        crate::fmt_time(position),
        crate::fmt_time(duration),
        crate::fmt_time(remaining),
    )
}

/// Étiquette de droite de l'OSC : durée totale, ou temps
/// restant préfixé « - » façon IINA quand le mode restant
/// est actif. Durée inconnue : jamais un faux restant,
/// on retombe sur l'étiquette historique « 0:00 ».
pub fn duration_label(position: f64, duration: f64, show_remaining: bool) -> String {
    let duration = clean(duration);
    if !show_remaining || duration <= 0.0 {
        return crate::fmt_time(duration);
    }
    let remaining = (duration - clean(position)).max(0.0);
    if remaining < 1.0 {
        // Fin atteinte : « 0:00 », jamais « -0:00 ».
        return crate::fmt_time(0.0);
    }
    format!("-{}", crate::fmt_time(remaining))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horloge_validee() {
        assert_eq!(Clock::new(21, 47, 5).unwrap().label(), "21:47:05");
        assert_eq!(Clock::new(0, 0, 0).unwrap().label(), "00:00:00");
        // Seconde intercalaire ramenée, le reste rejeté.
        assert_eq!(Clock::new(23, 59, 60).unwrap().label(), "23:59:59");
        assert_eq!(Clock::new(24, 0, 0), None);
        assert_eq!(Clock::new(12, 60, 0), None);
        assert_eq!(Clock::new(12, 0, 61), None);
    }

    #[test]
    fn message_heure_position_restant() {
        let clock = Clock::new(21, 47, 5);
        assert_eq!(
            osd_message(clock, Some((3723.0, 6300.0))),
            "Heure : 21:47:05 · 1:02:03 / 1:45:00 · reste 42:57 · 59 %"
        );
        // Début et fin exacts.
        assert_eq!(
            osd_message(clock, Some((0.0, 600.0))),
            "Heure : 21:47:05 · 0:00 / 10:00 · reste 10:00 · 0 %"
        );
        assert_eq!(
            osd_message(clock, Some((600.0, 600.0))),
            "Heure : 21:47:05 · 10:00 / 10:00 · reste 0:00 · 100 %"
        );
    }

    #[test]
    fn message_valeurs_aberrantes() {
        let clock = Clock::new(8, 5, 9);
        // Position au-delà de la durée : bornée, pas de
        // restant négatif ni de pourcentage > 100.
        assert_eq!(
            osd_message(clock, Some((9999.0, 600.0))),
            "Heure : 08:05:09 · 10:00 / 10:00 · reste 0:00 · 100 %"
        );
        // Flux sans durée, NaN, négatifs : honnête.
        assert_eq!(
            osd_message(clock, Some((754.0, 0.0))),
            "Heure : 08:05:09 · position 12:34 · durée inconnue"
        );
        assert_eq!(
            osd_message(clock, Some((f64::NAN, f64::INFINITY))),
            "Heure : 08:05:09 · position 0:00 · durée inconnue"
        );
        assert_eq!(
            osd_message(clock, Some((-5.0, -10.0))),
            "Heure : 08:05:09 · position 0:00 · durée inconnue"
        );
    }

    #[test]
    fn message_sans_media_ou_sans_horloge() {
        assert_eq!(
            osd_message(Clock::new(21, 47, 5), None),
            "Heure : 21:47:05"
        );
        // Jamais d'UTC déguisé en heure locale.
        assert_eq!(
            osd_message(None, Some((60.0, 120.0))),
            "Heure locale illisible · 1:00 / 2:00 · reste 1:00 · 50 %"
        );
        assert_eq!(osd_message(None, None), "Heure locale illisible");
    }

    #[test]
    fn etiquette_duree_ou_restant() {
        assert_eq!(duration_label(3723.0, 6300.0, false), "1:45:00");
        assert_eq!(duration_label(3723.0, 6300.0, true), "-42:57");
        assert_eq!(duration_label(0.0, 600.0, true), "-10:00");
        // Fin / dépassement : restant nul, jamais négatif.
        assert_eq!(duration_label(700.0, 600.0, true), "0:00");
        assert_eq!(duration_label(599.6, 600.0, true), "0:00");
        // Durée inconnue : pas de faux restant.
        assert_eq!(duration_label(754.0, 0.0, true), "0:00");
        assert_eq!(duration_label(f64::NAN, f64::NAN, true), "0:00");
    }

    #[test]
    fn horloge_systeme_lisible() {
        // Sur les plateformes de test (Linux/Windows),
        // l'heure locale doit se lire et être valide.
        let clock = local_clock().expect("heure locale");
        assert!(clock.hour <= 23 && clock.minute <= 59 && clock.second <= 59);
    }

    #[test]
    fn preference_restant_persistee() {
        // Source unique du mode restant : le réglage
        // Interface, défaut durée totale, aller-retour
        // sérialisation sans perte (clic étiquette et
        // Réglages basculent le même champ).
        let mut prefs = crate::panels::Preferences::default();
        let field = prefs.field("interface.show_remaining_time")
            .expect("réglage temps restant");
        assert_eq!(field.as_bool(), Some(false));
        prefs.field_mut("interface.show_remaining_time")
            .unwrap().set_bool(true);
        let mut relu = crate::panels::Preferences::default();
        relu.deserialize(&prefs.serialize());
        assert_eq!(
            relu.field("interface.show_remaining_time")
                .and_then(|f| f.as_bool()),
            Some(true)
        );
    }

    #[test]
    fn garde_ui_osd_et_etiquette() {
        // L'OSD reste la notice existante (aucune TouchArea :
        // les clics traversent vers la vidéo, leçon du
        // 18 déc.) et l'étiquette de durée est cliquable
        // seulement OSC visible, sans zone invisible active
        // quand la barre est masquée.
        const UI: &str = include_str!("../ui/app.slint");
        let debut_osd = UI.find("OSD : notice").expect("OSD");
        let osd = &UI[debut_osd..debut_osd + 700.min(UI.len() - debut_osd)];
        assert!(!osd.contains("TouchArea"), "OSD bloquant les clics");
        assert!(
            UI.contains("root.key-action(\"toggle-remaining\")"),
            "étiquette durée non cliquable"
        );
        assert!(
            UI.contains("enabled: root.has-media && root.osc-shown && root.osc-labels-shown;"),
            "zone durée active barre masquée"
        );
        assert!(
            UI.contains("mouse-cursor: pointer;"),
            "curseur main absent sur l'étiquette durée"
        );
    }
}
