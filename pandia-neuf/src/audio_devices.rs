//! Périphériques de sortie audio façon IINA : modèle pur.
//!
//! La liste réelle vient de la propriété libmpv
//! `audio-device-list` : une liste de maps `name` /
//! `description`, où `name` est l'identifiant à passer à la
//! propriété `audio-device` (préfixé par le pilote, ex.
//! `wasapi/{…}` sous Windows) et `description` le libellé
//! lisible. La lecture FFI du nœud libmpv vit dans `mpv.rs` ;
//! ce module ne reçoit que des maps déjà copiées en chaînes
//! possédées, donc tout est testable sans libmpv ni écran.
//!
//! Le pseudo-périphérique `auto` de libmpv n'est pas une
//! entrée de la liste affichée : le menu le représente par
//! « Par défaut (automatique) », comme IINA.

/// Nombre maximal de périphériques affichés : une liste
/// aberrante de libmpv ne doit pas figer l'ouverture du menu.
pub const MAX_AUDIO_DEVICES: usize = 64;

/// Longueur maximale d'un identifiant de périphérique, en
/// caractères. Les identifiants réels (GUID WASAPI, noms
/// PulseAudio/ALSA) sont très en dessous.
pub const MAX_DEVICE_NAME_CHARS: usize = 512;

/// Longueur maximale d'une description conservée, en
/// caractères ; le menu la nettoie et la borne encore
/// (`menus::clean_menu_label`, 80 caractères affichés).
pub const MAX_DEVICE_DESCRIPTION_CHARS: usize = 512;

/// Nom libmpv du choix automatique (périphérique par défaut
/// du système), aussi valeur persistée du réglage existant
/// `audio.output_device` (vide vaut aussi `auto` côté
/// `panels::Preferences::mpv_properties`).
pub const AUTO_DEVICE: &str = "auto";

/// Un périphérique de sortie réel, prêt pour le menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioDevice {
    /// Identifiant libmpv exact, à passer à `audio-device`.
    pub name: String,
    /// Description libmpv brute (peut être vide).
    pub description: String,
}

impl AudioDevice {
    /// Libellé de menu avant nettoyage/bornage par `menus` :
    /// la description si elle existe, sinon l'identifiant
    /// (jamais un nom inventé).
    pub fn label(&self) -> &str {
        if self.description.trim().is_empty() {
            &self.name
        } else {
            &self.description
        }
    }
}

/// Sélection courante déduite de la valeur libmpv
/// `audio-device` et de la liste affichée.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AudioDeviceSelection {
    /// `auto`, vide ou illisible : « Par défaut » est coché.
    #[default]
    Default,
    /// Périphérique de la liste, par indice base 0.
    Device(usize),
    /// Valeur non automatique absente de la liste
    /// (périphérique débranché, réglage manuel…) : rien
    /// n'est coché, plutôt qu'une fausse coche.
    Unknown,
}

/// Identifiant affichable et applicable : non vide après
/// blancs de bord, borné, sans caractère de contrôle (un
/// identifiant contenant un saut de ligne ou un NUL ne peut
/// ni être passé proprement à libmpv ni persisté).
fn clean_device_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    if name.is_empty()
        || name.chars().count() > MAX_DEVICE_NAME_CHARS
        || name.chars().any(|c| c.is_control())
    {
        return None;
    }
    Some(name.to_string())
}

/// Description bornée ; le nettoyage d'affichage (contrôles,
/// marques de direction, blancs, ellipse) est fait par le
/// menu, comme pour les libellés de pistes.
fn clean_description(raw: &str) -> String {
    raw.trim()
        .chars()
        .take(MAX_DEVICE_DESCRIPTION_CHARS)
        .collect()
}

/// Analyse les maps `name`/`description` de
/// `audio-device-list` : entrées sans `name` valable ou
/// `auto` écartées, doublons d'identifiant dédoublonnés
/// (première occurrence gagne), liste bornée à
/// [`MAX_AUDIO_DEVICES`]. L'ordre libmpv est conservé.
pub fn parse_audio_devices(maps: &[Vec<(String, String)>]) -> Vec<AudioDevice> {
    let mut out: Vec<AudioDevice> = Vec::new();
    for map in maps {
        if out.len() >= MAX_AUDIO_DEVICES {
            break;
        }
        let field = |key: &str| {
            map.iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        let Some(name) = field("name").and_then(clean_device_name) else {
            continue;
        };
        if name == AUTO_DEVICE || out.iter().any(|d| d.name == name) {
            continue;
        }
        out.push(AudioDevice {
            name,
            description: field("description").map(clean_description).unwrap_or_default(),
        });
    }
    out
}

/// Sélection cochée pour la valeur courante libmpv
/// `audio-device` (`None` = illisible, traitée comme le
/// défaut : c'est le repli que libmpv applique lui-même
/// quand aucun périphérique n'est forcé).
pub fn selection_for_current(
    current: Option<&str>,
    devices: &[AudioDevice],
) -> AudioDeviceSelection {
    let Some(current) = current.map(str::trim).filter(|v| !v.is_empty()) else {
        return AudioDeviceSelection::Default;
    };
    if current == AUTO_DEVICE {
        return AudioDeviceSelection::Default;
    }
    match devices.iter().position(|d| d.name == current) {
        Some(index) => AudioDeviceSelection::Device(index),
        None => AudioDeviceSelection::Unknown,
    }
}

/// Le périphérique choisi dans le menu existe-t-il encore
/// dans une liste relue au moment du clic ? (Débranché entre
/// l'ouverture du menu et le clic : l'appelant affiche un
/// message clair et ne change rien.)
pub fn device_still_present(devices: &[AudioDevice], name: &str) -> bool {
    devices.iter().any(|d| d.name == name)
}

/// Valeur à persister dans le réglage existant
/// `audio.output_device` pour un choix de menu : `auto`
/// pour le défaut, sinon l'identifiant exact. C'est la même
/// valeur que `mpv_properties` réémettra en `audio-device`
/// au prochain lancement, donc menu et Réglages restent
/// cohérents.
pub fn preference_value(name: &str) -> &str {
    let name = name.trim();
    if name.is_empty() || name == AUTO_DEVICE {
        AUTO_DEVICE
    } else {
        name
    }
}

/// Résultat vérifié d'une tentative d'application libmpv.
/// Seul [`AudioApplyOutcome::Applied`] autorise la
/// persistance : dans les deux cas de refus, l'appelant ne
/// doit rien enregistrer, même si le retour arrière a
/// réussi (le réglage persisté reste celui d'avant).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioApplyOutcome {
    /// Code libmpv accepté ET relecture exacte du choix.
    Applied,
    /// Choix refusé (code `< 0` ou relecture différente),
    /// puis précédent réappliqué ET relu à l'identique :
    /// l'état libmpv est redevenu celui d'avant, prouvé.
    RefusedRolledBack {
        /// Valeur précédente restaurée et vérifiée.
        previous: String,
    },
    /// Choix refusé et retour arrière non vérifié : la
    /// relecture après retour arrière ne redonne pas le
    /// précédent (ou le précédent était illisible avant la
    /// tentative, donc impossible à restaurer avec
    /// certitude). État audio possiblement incohérent :
    /// notice claire obligatoire, rien à persister.
    RefusedRollbackFailed {
        /// Précédent connu avant la tentative, si lisible.
        previous: Option<String>,
        /// Valeur relue après la tentative de retour
        /// arrière (`None` = illisible).
        current: Option<String>,
    },
}

impl AudioApplyOutcome {
    /// La persistance n'est autorisée que sur application
    /// vérifiée par relecture.
    pub fn should_persist(&self) -> bool {
        matches!(self, AudioApplyOutcome::Applied)
    }
}

fn normalized(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// Applique `requested` via les fermetures libmpv fournies
/// (`set` = `mpv_set_property` texte, code `< 0` = refus ;
/// `get` = relecture de `audio-device`), avec retour
/// arrière vérifié en cas de refus. Logique pure : les
/// fermetures sont les seuls effets de bord, donc tous les
/// chemins sont testables sans libmpv.
///
/// - Succès seulement si code accepté ET relecture exacte
///   (une normalisation libmpv de la valeur vaut refus).
/// - Refus : le précédent est réappliqué puis relu ; la
///   relecture fait foi pour le retour arrière (un code
///   refusé mais une relecture redevenue le précédent,
///   ex. libmpv n'avait rien changé, est un état cohérent
///   prouvé).
/// - Précédent illisible (`None`/vide) : retour tenté vers
///   `auto`, mais classé échec de retour arrière, car rien
///   ne prouve que `auto` était bien la valeur d'avant.
pub fn apply_with_verified_rollback(
    requested: &str,
    previous: Option<&str>,
    mut set: impl FnMut(&str) -> i32,
    mut get: impl FnMut() -> Option<String>,
) -> AudioApplyOutcome {
    let requested = normalized(Some(requested))
        .unwrap_or_else(|| AUTO_DEVICE.to_string());
    let previous = normalized(previous);
    let rc = set(&requested);
    if rc >= 0 && normalized(get().as_deref()).as_deref() == Some(requested.as_str()) {
        return AudioApplyOutcome::Applied;
    }
    // Refus : retour arrière systématique, même si libmpv
    // semble n'avoir rien changé — seule la relecture après
    // réapplication prouve l'état restauré.
    let target = previous.as_deref().unwrap_or(AUTO_DEVICE);
    let _rollback_rc = set(target);
    let current = normalized(get().as_deref());
    match &previous {
        Some(previous) if current.as_deref() == Some(previous.as_str()) => {
            AudioApplyOutcome::RefusedRolledBack {
                previous: previous.clone(),
            }
        }
        _ => AudioApplyOutcome::RefusedRollbackFailed { previous, current },
    }
}

/// Notice utilisateur d'un refus, `None` si appliqué. Le
/// cas retour arrière échoué dit explicitement l'état
/// incohérent et que rien n'a été enregistré, au lieu du
/// rassurant mais faux « rien n'a été changé ».
pub fn refusal_notice(label: &str, outcome: &AudioApplyOutcome) -> Option<String> {
    match outcome {
        AudioApplyOutcome::Applied => None,
        AudioApplyOutcome::RefusedRolledBack { .. } => Some(format!(
            "Sortie audio refusée par libmpv : {label}. \
             Retour au périphérique précédent vérifié, rien n'a été enregistré."
        )),
        AudioApplyOutcome::RefusedRollbackFailed {
            previous: Some(_),
            ..
        } => Some(format!(
            "Sortie audio refusée par libmpv : {label}. \
             Le retour au périphérique précédent a échoué : état audio incohérent, \
             rien n'a été enregistré. Vérifiez Audio > Périphérique de sortie."
        )),
        AudioApplyOutcome::RefusedRollbackFailed { previous: None, .. } => Some(format!(
            "Sortie audio refusée par libmpv : {label}. \
             Périphérique précédent illisible, retour au défaut tenté sans garantie : \
             état audio possiblement incohérent, rien n'a été enregistré. \
             Vérifiez Audio > Périphérique de sortie."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn device(name: &str, description: &str) -> AudioDevice {
        AudioDevice {
            name: name.to_string(),
            description: description.to_string(),
        }
    }

    #[test]
    fn liste_reelle_auto_ecarte_et_ordre_conserve() {
        // Forme Windows/WASAPI typique de libmpv.
        let devices = parse_audio_devices(&[
            map(&[("name", "auto"), ("description", "Autoselect device")]),
            map(&[
                ("name", "wasapi/{11111111-2222-3333-4444-555555555555}"),
                ("description", "Haut-parleurs (Realtek Audio)"),
            ]),
            map(&[
                ("name", "wasapi/{aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee}"),
                ("description", "Casque USB"),
            ]),
        ]);
        assert_eq!(
            devices,
            vec![
                device(
                    "wasapi/{11111111-2222-3333-4444-555555555555}",
                    "Haut-parleurs (Realtek Audio)"
                ),
                device(
                    "wasapi/{aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee}",
                    "Casque USB"
                ),
            ]
        );
        assert_eq!(devices[0].label(), "Haut-parleurs (Realtek Audio)");
    }

    #[test]
    fn entrees_invalides_et_doublons_ecartes() {
        let devices = parse_audio_devices(&[
            map(&[("description", "Sans nom")]),
            map(&[("name", "  "), ("description", "Vide")]),
            map(&[("name", "wasapi/{x}\nmalveillant"), ("description", "Contrôle")]),
            map(&[("name", "wasapi/{a}"), ("description", "Premier")]),
            // Même identifiant : la première occurrence gagne.
            map(&[("name", "wasapi/{a}"), ("description", "Doublon")]),
            // Description absente : repli sur l'identifiant.
            map(&[("name", "wasapi/{b}")]),
            // Clés en trop ignorées, blancs de bord retirés.
            map(&[
                ("name", "  wasapi/{c}  "),
                ("description", "  Écran HDMI  "),
                ("autre", "ignoré"),
            ]),
        ]);
        assert_eq!(
            devices,
            vec![
                device("wasapi/{a}", "Premier"),
                device("wasapi/{b}", ""),
                device("wasapi/{c}", "Écran HDMI"),
            ]
        );
        assert_eq!(devices[1].label(), "wasapi/{b}");
    }

    #[test]
    fn bornes_liste_nom_et_description() {
        let maps: Vec<Vec<(String, String)>> = (0..MAX_AUDIO_DEVICES + 20)
            .map(|i| map(&[("name", &format!("wasapi/{{{i}}}")), ("description", "D")]))
            .collect();
        assert_eq!(parse_audio_devices(&maps).len(), MAX_AUDIO_DEVICES);

        let long_name = "x".repeat(MAX_DEVICE_NAME_CHARS + 1);
        let devices = parse_audio_devices(&[
            map(&[("name", &long_name), ("description", "Trop long")]),
            map(&[
                ("name", "wasapi/{ok}"),
                ("description", &"é".repeat(MAX_DEVICE_DESCRIPTION_CHARS + 50)),
            ]),
        ]);
        assert_eq!(devices.len(), 1);
        assert_eq!(
            devices[0].description.chars().count(),
            MAX_DEVICE_DESCRIPTION_CHARS
        );
        // Liste vide ou illisible : aucun périphérique, pas de panique.
        assert!(parse_audio_devices(&[]).is_empty());
    }

    #[test]
    fn selection_cochee_selon_courant() {
        let devices = vec![
            device("wasapi/{a}", "Haut-parleurs"),
            device("wasapi/{b}", "Casque"),
        ];
        for defaut in [None, Some(""), Some("  "), Some("auto"), Some(" auto ")] {
            assert_eq!(
                selection_for_current(defaut, &devices),
                AudioDeviceSelection::Default,
                "{defaut:?}"
            );
        }
        assert_eq!(
            selection_for_current(Some("wasapi/{b}"), &devices),
            AudioDeviceSelection::Device(1)
        );
        // Périphérique débranché ou réglage manuel inconnu :
        // aucune fausse coche.
        assert_eq!(
            selection_for_current(Some("wasapi/{disparu}"), &devices),
            AudioDeviceSelection::Unknown
        );
        assert_eq!(
            selection_for_current(Some("wasapi/{a}"), &[]),
            AudioDeviceSelection::Unknown
        );
    }

    #[test]
    fn presence_au_clic_et_valeur_persistee() {
        let devices = vec![device("wasapi/{a}", "Haut-parleurs")];
        assert!(device_still_present(&devices, "wasapi/{a}"));
        assert!(!device_still_present(&devices, "wasapi/{b}"));
        assert!(!device_still_present(&[], "wasapi/{a}"));

        assert_eq!(preference_value("auto"), "auto");
        assert_eq!(preference_value(""), "auto");
        assert_eq!(preference_value("  "), "auto");
        assert_eq!(preference_value("wasapi/{a}"), "wasapi/{a}");
    }

    /// Faux libmpv scripté : `set` applique seulement les
    /// valeurs acceptées, `get` relit l'état (ou `None` si
    /// `readable` est faux). Journalise chaque `set`.
    struct FakeMpv {
        state: std::rc::Rc<std::cell::RefCell<Option<String>>>,
        sets: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    }

    fn fake_mpv(
        initial: Option<&str>,
        accepted: &[&str],
        readable: bool,
    ) -> (FakeMpv, impl FnMut(&str) -> i32, impl FnMut() -> Option<String>) {
        let state = std::rc::Rc::new(std::cell::RefCell::new(
            initial.map(str::to_string),
        ));
        let sets = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let accepted: Vec<String> = accepted.iter().map(|s| s.to_string()).collect();
        let (set_state, set_log) = (state.clone(), sets.clone());
        let set = move |value: &str| {
            set_log.borrow_mut().push(value.to_string());
            if accepted.iter().any(|a| a == value) {
                *set_state.borrow_mut() = Some(value.to_string());
                0
            } else {
                -1
            }
        };
        let get_state = state.clone();
        let get = move || {
            if readable {
                get_state.borrow().clone()
            } else {
                None
            }
        };
        (FakeMpv { state, sets }, set, get)
    }

    #[test]
    fn application_verifiee_par_relecture_seule_persistee() {
        let (fake, set, get) =
            fake_mpv(Some("wasapi/{a}"), &["wasapi/{b}"], true);
        let outcome =
            apply_with_verified_rollback("wasapi/{b}", Some("wasapi/{a}"), set, get);
        assert_eq!(outcome, AudioApplyOutcome::Applied);
        assert!(outcome.should_persist());
        assert_eq!(refusal_notice("Casque", &outcome), None);
        assert_eq!(fake.sets.borrow().as_slice(), ["wasapi/{b}"]);
        assert_eq!(fake.state.borrow().as_deref(), Some("wasapi/{b}"));
    }

    #[test]
    fn refus_retour_arriere_reapplique_et_verifie() {
        // libmpv refuse le nouveau (code < 0, état inchangé) :
        // le précédent est quand même réappliqué et relu.
        let (fake, set, get) =
            fake_mpv(Some("wasapi/{a}"), &["wasapi/{a}"], true);
        let outcome =
            apply_with_verified_rollback("wasapi/{b}", Some("wasapi/{a}"), set, get);
        assert_eq!(
            outcome,
            AudioApplyOutcome::RefusedRolledBack {
                previous: "wasapi/{a}".into()
            }
        );
        assert!(!outcome.should_persist(), "refus : rien à persister");
        assert_eq!(
            fake.sets.borrow().as_slice(),
            ["wasapi/{b}", "wasapi/{a}"],
            "tentative puis réapplication du précédent"
        );
        let notice = refusal_notice("Casque", &outcome).expect("notice refus");
        assert!(notice.contains("Retour au périphérique précédent vérifié"), "{notice}");
        assert!(notice.contains("rien n'a été enregistré"), "{notice}");
    }

    #[test]
    fn refus_malgre_etat_change_retour_arriere_verifie() {
        // Code accepté mais relecture normalisée différente
        // du demandé = refus ; retour arrière vérifié.
        let state = std::rc::Rc::new(std::cell::RefCell::new(
            Some("wasapi/{a}".to_string()),
        ));
        let set_state = state.clone();
        let set = move |value: &str| {
            *set_state.borrow_mut() = Some(if value == "wasapi/{b}" {
                "wasapi/{normalise}".to_string()
            } else {
                value.to_string()
            });
            0
        };
        let get_state = state.clone();
        let get = move || get_state.borrow().clone();
        let outcome =
            apply_with_verified_rollback("wasapi/{b}", Some("wasapi/{a}"), set, get);
        assert_eq!(
            outcome,
            AudioApplyOutcome::RefusedRolledBack {
                previous: "wasapi/{a}".into()
            }
        );
        assert_eq!(state.borrow().as_deref(), Some("wasapi/{a}"));
    }

    #[test]
    fn retour_arriere_echoue_etat_incoherent_rien_persiste() {
        // Le nouveau est appliqué malgré un code refusé et
        // le précédent (débranché entre-temps) est refusé à
        // son tour : relecture != précédent, état incohérent.
        let state = std::rc::Rc::new(std::cell::RefCell::new(
            Some("wasapi/{a}".to_string()),
        ));
        let set_state = state.clone();
        let set = move |value: &str| {
            if value == "wasapi/{b}" {
                *set_state.borrow_mut() = Some(value.to_string());
            }
            -1
        };
        let get_state = state.clone();
        let get = move || get_state.borrow().clone();
        let outcome =
            apply_with_verified_rollback("wasapi/{b}", Some("wasapi/{a}"), set, get);
        assert_eq!(
            outcome,
            AudioApplyOutcome::RefusedRollbackFailed {
                previous: Some("wasapi/{a}".into()),
                current: Some("wasapi/{b}".into()),
            }
        );
        assert!(!outcome.should_persist());
        let notice = refusal_notice("Casque", &outcome).expect("notice incohérent");
        assert!(notice.contains("état audio incohérent"), "{notice}");
        assert!(notice.contains("rien n'a été enregistré"), "{notice}");
        assert!(!notice.contains("Rien n'a été changé"), "{notice}");
    }

    #[test]
    fn retour_arriere_illisible_ou_precedent_inconnu() {
        // Relecture impossible après retour arrière : échec,
        // jamais un succès supposé.
        let (_fake, set, get) =
            fake_mpv(Some("wasapi/{a}"), &["wasapi/{a}"], false);
        let outcome =
            apply_with_verified_rollback("wasapi/{b}", Some("wasapi/{a}"), set, get);
        assert_eq!(
            outcome,
            AudioApplyOutcome::RefusedRollbackFailed {
                previous: Some("wasapi/{a}".into()),
                current: None,
            }
        );
        assert!(!outcome.should_persist());

        // Précédent illisible avant tentative : retour vers
        // auto tenté, mais non prouvable = échec annoncé.
        let (fake, set, get) = fake_mpv(None, &["auto"], true);
        let outcome = apply_with_verified_rollback("wasapi/{b}", None, set, get);
        assert_eq!(
            outcome,
            AudioApplyOutcome::RefusedRollbackFailed {
                previous: None,
                current: Some("auto".into()),
            }
        );
        assert_eq!(fake.sets.borrow().as_slice(), ["wasapi/{b}", "auto"]);
        let notice = refusal_notice("Casque", &outcome).expect("notice précédent");
        assert!(notice.contains("précédent illisible"), "{notice}");
        assert!(notice.contains("possiblement incohérent"), "{notice}");
    }

    #[test]
    fn meme_valeur_refusee_etat_inchange_verifie() {
        // Redemander la valeur courante et être refusé :
        // réapplication refusée aussi, mais relecture =
        // précédent, donc état cohérent prouvé.
        let (_fake, set, get) =
            fake_mpv(Some("wasapi/{a}"), &[], true);
        let outcome =
            apply_with_verified_rollback(" wasapi/{a} ", Some(" wasapi/{a} "), set, get);
        assert_eq!(
            outcome,
            AudioApplyOutcome::RefusedRolledBack {
                previous: "wasapi/{a}".into()
            }
        );
    }
}

/// Libellé affiché façon Nami : « Auto (périphérique
/// par défaut) » pour le choix automatique, description
/// du périphérique sinon, identifiant si inconnu de la
/// liste (jamais un nom inventé).
pub fn display_label(
    current: Option<&str>,
    devices: &[AudioDevice],
    lang_en: bool,
) -> String {
    match selection_for_current(current, devices) {
        AudioDeviceSelection::Default => {
            if lang_en {
                "Auto (default device)".to_string()
            } else {
                "Auto (périphérique par défaut)".to_string()
            }
        }
        AudioDeviceSelection::Device(index) => {
            devices[index].label().to_string()
        }
        AudioDeviceSelection::Unknown => {
            current.unwrap_or(AUTO_DEVICE).trim().to_string()
        }
    }
}

/// Entrées de la liste déroulante façon Nami
/// (ComboBox « Output device ») : Auto en tête, puis
/// chaque périphérique dans l'ordre libmpv, coche sur
/// le courant. Courant inconnu (débranché) : aucune
/// coche, jamais une fausse sélection, Auto reste
/// le retour sûr. Rend (identifiant, libellé, coché).
pub fn dropdown_entries(
    current: Option<&str>,
    devices: &[AudioDevice],
    lang_en: bool,
) -> Vec<(String, String, bool)> {
    let selection = selection_for_current(current, devices);
    let mut entries = vec![(
        AUTO_DEVICE.to_string(),
        display_label(Some(AUTO_DEVICE), devices, lang_en),
        selection == AudioDeviceSelection::Default,
    )];
    for (index, device) in devices.iter().enumerate() {
        entries.push((
            device.name.clone(),
            device.label().to_string(),
            selection == AudioDeviceSelection::Device(index),
        ));
    }
    entries
}

/// État d'interface partagé : liste et courant relus par
/// les événements libmpv, consommés par la ligne des
/// réglages rapides. `dirty` = republication due.
#[derive(Default)]
pub struct AudioDeviceUiState {
    pub current: Option<String>,
    pub devices: Vec<AudioDevice>,
    pub dirty: bool,
}

#[cfg(test)]
mod tests_nami {
    use super::*;

    fn devices() -> Vec<AudioDevice> {
        vec![
            AudioDevice {
                name: "wasapi/{a}".into(),
                description: "Casque".into(),
            },
            AudioDevice {
                name: "wasapi/{b}".into(),
                description: String::new(),
            },
        ]
    }

    #[test]
    fn libelle_auto_et_peripheriques() {
        let d = devices();
        assert_eq!(display_label(Some("auto"), &d, false),
                   "Auto (périphérique par défaut)");
        assert_eq!(display_label(None, &d, true),
                   "Auto (default device)");
        assert_eq!(display_label(Some("wasapi/{a}"), &d, false),
                   "Casque");
        assert_eq!(display_label(Some("wasapi/{b}"), &d, false),
                   "wasapi/{b}");
        assert_eq!(display_label(Some("wasapi/{z}"), &d, false),
                   "wasapi/{z}");
    }

    #[test]
    fn liste_deroulante_auto_coche_courant() {
        let d = devices();
        let entries = dropdown_entries(Some("auto"), &d, false);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].0, "auto");
        assert_eq!(entries[0].1, "Auto (périphérique par défaut)");
        assert!(entries[0].2);
        assert!(!entries[1].2 && !entries[2].2);
        let entries =
            dropdown_entries(Some("wasapi/{b}"), &d, true);
        assert!(!entries[0].2 && !entries[1].2);
        assert!(entries[2].2);
        assert_eq!(entries[2].1, "wasapi/{b}");
        // Débranché : aucune coche, Auto en tête.
        let entries =
            dropdown_entries(Some("wasapi/{z}"), &d, false);
        assert!(entries.iter().all(|e| !e.2));
        assert_eq!(entries[0].0, "auto");
        // Liste vide : Auto seul, coché.
        let entries = dropdown_entries(None, &[], false);
        assert_eq!(entries.len(), 1);
        assert!(entries[0].2);
    }
}
