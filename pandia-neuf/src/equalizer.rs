//! Égaliseur audio 10 bandes façon IINA (cahier
//! `docs/design-iina/fenetres-ecrans.md` §5 Audio :
//! « égaliseur 10 bandes ±12 dB, préréglages »).
//!
//! Valeurs relevées dans le code public d'IINA
//! (`SidebarAudioPane.swift`, `PlayerCore.setAudioEq`,
//! `Equalizations.swift`, lus le 21 déc. 2026) et réécrites
//! en Rust, jamais collées : fréquences centrales
//! 32/64/125/250/500/1k/2k/4k/8k/16k Hz, curseurs
//! −12…+12 dB, filtre peaking FFmpeg `equalizer` par bande
//! (`t=h`, largeur = fréquence / 1,224744871, soit une
//! octave entre bandes voisines), 22 préréglages aux gains
//! exacts d'IINA. IINA passe par un graphe `lavfi=[…]` ;
//! Pandia émet les mêmes filtres `equalizer` directement
//! dans la chaîne `af` de mpv (forme documentée par mpv),
//! pour que la chaîne reste enregistrable comme filtre
//! audio enregistré : `saved_filters.rs` refuse `lavfi`
//! entier, qui peut embarquer un chargement de fichier.
//!
//! Aucun préampli anti-écrêtage, comme IINA : les
//! préréglages positifs peuvent écrêter sur des crêtes
//! fortes, choix assumé et documenté ici.
//!
//! Modèle pur, sans effet de bord : les gains vivent dans
//! `Preferences` (panels.rs, ligne `audio.equalizer_gains`
//! du fichier de préférences), le panneau rapide Audio les
//! règle par pas de 1 dB, et la chaîne gérée
//! égaliseur + normalisation reste unique
//! ([`managed_audio_chain`]).

/// Fréquences centrales des 10 bandes, en Hz (IINA).
pub const EQ_FREQUENCIES_HZ: [u32; 10] =
    [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

/// Étiquettes courtes des bandes, comme sous les curseurs
/// d'IINA (`1k` plutôt que `1000`).
pub const EQ_BAND_LABELS: [&str; 10] =
    ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

/// Bornes des curseurs IINA, en dB.
pub const EQ_GAIN_MIN_DB: f64 = -12.0;
pub const EQ_GAIN_MAX_DB: f64 = 12.0;
/// Pas du panneau rapide (boutons −/+, Narrator) : 1 dB.
/// Les préréglages portent des gains fractionnaires exacts ;
/// un pas les décale d'1 dB sans les arrondir.
pub const EQ_STEP_DB: f64 = 1.0;

/// Diviseur de largeur relevé chez IINA : largeur en Hz =
/// fréquence / 1,224744871 (≈ √1,5, bande d'une octave).
const EQ_WIDTH_DIVISOR: f64 = 1.224744871;

/// Gains de migration de l'ancien interrupteur
/// `audio.equalizer_enabled` (courbe fixe `superequalizer`
/// 18 bandes [3,3,2,2,1,0,0,0,0,0,0,0,1,1,2,2,3,3]).
/// Chaque bande 10-bandes prend le gain de la bande
/// 18-bandes couvrant sa fréquence centrale (plages
/// Shibatch : 0–65, 65–93, 93–131, 131–185, 185–262,
/// 262–370, 370–523, 523–740, 740–1047, 1047–1480,
/// 1480–2093, 2093–2960, 2960–4186, 4186–5920,
/// 5920–8372, 8372–11840, 11840–16744, 16744–22000 Hz).
/// La courbe entendue est donc proche, pas identique :
/// filtre peaking par bande au lieu du FIR 18 bandes.
pub const EQ_LEGACY_GAINS_DB: [f64; 10] =
    [3.0, 3.0, 2.0, 1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0];

/// Un préréglage nommé : identifiant stable, libellé
/// français affiché, gains exacts relevés chez IINA.
pub struct EqPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub label_en: &'static str,
    pub gains: [f64; 10],
}

/// Les 22 préréglages d'IINA, dans son ordre (Plat en
/// tête). Gains en dB, bornés ±12 par construction.
pub const EQ_PRESETS: &[EqPreset] = &[
    EqPreset { id: "flat", label: "Plat", label_en: "Flat",
        gains: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] },
    EqPreset { id: "acoustic", label: "Acoustique", label_en: "Acoustic",
        gains: [5.0, 4.9, 3.95, 1.05, 2.15, 1.75, 3.5, 4.1, 3.55, 2.15] },
    EqPreset { id: "classical", label: "Classique", label_en: "Classical",
        gains: [4.75, 3.75, 3.0, 2.5, -1.5, -1.5, 0.0, 2.25, 3.25, 3.75] },
    EqPreset { id: "dance", label: "Danse", label_en: "Dance",
        gains: [3.57, 6.55, 4.99, 0.0, 1.92, 3.65, 5.15, 4.54, 3.59, 0.0] },
    EqPreset { id: "deep", label: "Profond", label_en: "Deep",
        gains: [4.95, 3.55, 1.75, 1.0, 2.85, 2.5, 1.45, -2.15, -3.55, -4.6] },
    EqPreset { id: "electronic", label: "Électronique", label_en: "Electronic",
        gains: [4.25, 3.8, 1.2, 0.0, -2.15, 2.25, 0.85, 1.25, 3.95, 4.8] },
    EqPreset { id: "hip_hop", label: "Hip-hop", label_en: "Hip-Hop",
        gains: [5.0, 4.25, 1.5, 3.0, -1.0, -1.0, 1.5, -0.5, 2.0, 3.0] },
    EqPreset { id: "increase_bass", label: "Basses renforcées", label_en: "Bass Booster",
        gains: [5.5, 4.25, 3.5, 2.5, 1.25, 0.0, 0.0, 0.0, 0.0, 0.0] },
    EqPreset { id: "increase_treble", label: "Aigus renforcés", label_en: "Treble Booster",
        gains: [0.0, 0.0, 0.0, 0.0, 0.0, 1.25, 2.5, 3.5, 4.25, 5.5] },
    EqPreset { id: "increase_vocal", label: "Voix renforcée", label_en: "Vocal Booster",
        gains: [-1.5, -3.0, -3.0, 1.5, 3.75, 3.75, 3.0, 1.5, 0.0, -1.5] },
    EqPreset { id: "jazz", label: "Jazz", label_en: "Jazz",
        gains: [4.0, 3.0, 1.5, 2.25, -1.5, -1.5, 0.0, 1.5, 3.0, 3.75] },
    EqPreset { id: "latin", label: "Latin", label_en: "Latin",
        gains: [4.5, 3.0, 0.0, 0.0, -1.5, -1.5, -1.5, 0.0, 3.0, 4.5] },
    // Clé IINA « loundness » (sic) ; libellé affiché corrigé.
    EqPreset { id: "loudness", label: "Loudness", label_en: "Loudness",
        gains: [6.0, 4.0, 0.0, 0.0, -2.0, 0.0, -1.0, -5.0, 5.0, 1.0] },
    EqPreset { id: "lounge", label: "Lounge", label_en: "Lounge",
        gains: [-3.0, -1.5, -0.5, 1.5, 4.0, 2.5, 0.0, -1.5, 2.0, 1.0] },
    EqPreset { id: "piano", label: "Piano", label_en: "Piano",
        gains: [3.0, 2.0, 0.0, 2.5, 3.0, 1.5, 3.5, 4.5, 3.0, 3.5] },
    EqPreset { id: "pop", label: "Pop", label_en: "Pop",
        gains: [-1.5, -1.0, 0.0, 2.0, 4.0, 4.0, 2.0, 0.0, -1.0, -1.5] },
    EqPreset { id: "rnb", label: "R&B", label_en: "R&B",
        gains: [2.62, 6.92, 5.65, 1.33, -2.19, -1.5, 2.32, 2.65, 3.0, 3.75] },
    EqPreset { id: "reduce_bass", label: "Basses réduites", label_en: "Bass Reducer",
        gains: [-5.5, -4.25, -3.5, -2.5, -1.25, 0.0, 0.0, 0.0, 0.0, 0.0] },
    EqPreset { id: "reduce_treble", label: "Aigus réduits", label_en: "Treble Reducer",
        gains: [0.0, 0.0, 0.0, 0.0, 0.0, -1.25, -2.5, -3.5, -4.25, -5.5] },
    EqPreset { id: "rock", label: "Rock", label_en: "Rock",
        gains: [5.0, 4.0, 3.0, 1.5, -0.5, -1.0, 0.5, 2.5, 3.5, 4.5] },
    EqPreset { id: "small_speaker", label: "Petit haut-parleur", label_en: "Small Speakers",
        gains: [5.5, 4.25, 3.5, 2.5, 1.25, 0.0, -1.25, -2.5, -3.5, -4.25] },
    EqPreset { id: "spoken_word", label: "Parole", label_en: "Spoken Word",
        gains: [-3.46, -0.47, 0.0, 0.69, 3.46, 4.61, 4.84, 4.28, 2.54, 0.0] },
];

/// Libellé affiché quand les gains ne correspondent à
/// aucun préréglage (bande réglée à la main, migration) :
/// le « Custom » du menu IINA.
pub const EQ_CUSTOM_LABEL: &str = "Personnalisé";
pub const EQ_CUSTOM_LABEL_EN: &str = "Custom";

/// Gain assaini : borné ±12 dB, non fini (NaN, infini,
/// mutation directe corrompue) ramené à 0, jamais une
/// valeur que mpv/FFmpeg refuserait.
pub fn sanitize_gain(gain: f64) -> f64 {
    if gain.is_finite() {
        gain.clamp(EQ_GAIN_MIN_DB, EQ_GAIN_MAX_DB)
    } else {
        0.0
    }
}

/// Les 10 gains assainis un par un.
pub fn sanitize_gains(gains: [f64; 10]) -> [f64; 10] {
    gains.map(sanitize_gain)
}

/// `true` si tous les gains assainis sont nuls : aucun
/// filtre émis (un peaking à 0 dB est transparent, autant
/// ne pas payer son calcul ni salir la chaîne).
pub fn is_flat(gains: [f64; 10]) -> bool {
    sanitize_gains(gains).iter().all(|g| *g == 0.0)
}

/// Index du préréglage dont les gains correspondent
/// exactement (à l'arrondi de persistance près), `None`
/// pour un réglage personnalisé. Le nom affiché est donc
/// toujours dérivé des gains réels, jamais stocké à part :
/// régler une bande à la main fait passer en
/// « Personnalisé » tout seul, comme chez IINA.
pub fn preset_index(gains: [f64; 10]) -> Option<usize> {
    let gains = sanitize_gains(gains);
    EQ_PRESETS.iter().position(|preset| {
        preset
            .gains
            .iter()
            .zip(gains.iter())
            .all(|(want, got)| (want - got).abs() < 0.005)
    })
}

/// Nom affiché du réglage courant : préréglage exact ou
/// « Personnalisé ».
pub fn preset_label(gains: [f64; 10]) -> &'static str {
    preset_label_lang(gains, false)
}

/// Même nom dans la langue de l'interface : les noms
/// anglais sont ceux du menu IINA, les gains ne bougent
/// jamais avec la langue.
pub fn preset_label_lang(gains: [f64; 10], lang_en: bool) -> &'static str {
    preset_index(gains)
        .map(|index| {
            if lang_en {
                EQ_PRESETS[index].label_en
            } else {
                EQ_PRESETS[index].label
            }
        })
        .unwrap_or(if lang_en {
            EQ_CUSTOM_LABEL_EN
        } else {
            EQ_CUSTOM_LABEL
        })
}

/// Préréglage suivant (`delta` positif) ou précédent
/// (négatif), en bouclant aux extrémités comme le menu
/// déroulant IINA parcouru au pas à pas. Depuis un
/// réglage personnalisé, avancer repart de Plat (tête de
/// liste IINA), reculer du dernier préréglage.
pub fn cycle_preset(gains: [f64; 10], delta: i32) -> [f64; 10] {
    let count = EQ_PRESETS.len() as i32;
    let index = match preset_index(gains) {
        Some(current) => (current as i32 + delta.signum()).rem_euclid(count),
        None if delta >= 0 => 0,
        None => count - 1,
    };
    EQ_PRESETS[index as usize].gains
}

/// Profil égaliseur enregistré par l'utilisateur : nom
/// affiché dans le parcours des préréglages et gains
/// exacts. Le nom est généré (« Mon réglage N »), jamais
/// saisi librement : aucun échappement à inventer dans le
/// fichier de préférences, aucun doublon de nom possible.
#[derive(Clone, Debug, PartialEq)]
pub struct EqUserPreset {
    pub name: String,
    pub gains: [f64; 10],
}

/// Nombre maximal de profils utilisateur gardés : borne
/// le fichier de préférences et le parcours au pas à pas.
pub const EQ_USER_PRESETS_MAX: usize = 12;

/// Préfixe des noms générés, suivi du numéro.
pub const EQ_USER_PRESET_PREFIX: &str = "Mon réglage ";

/// Gains égaux à l'arrondi de persistance près, même
/// tolérance que la reconnaissance des préréglages.
fn gains_match(a: [f64; 10], b: [f64; 10]) -> bool {
    sanitize_gains(a)
        .iter()
        .zip(sanitize_gains(b).iter())
        .all(|(x, y)| (x - y).abs() < 0.005)
}

/// Index du profil utilisateur dont les gains
/// correspondent exactement, `None` sinon.
pub fn user_preset_index(
    gains: [f64; 10],
    user: &[EqUserPreset],
) -> Option<usize> {
    user.iter().position(|preset| gains_match(preset.gains, gains))
}

/// Nom affiché du réglage courant en tenant compte des
/// profils utilisateur : préréglage IINA exact, sinon
/// profil utilisateur exact, sinon « Personnalisé ».
pub fn preset_label_with_user(
    gains: [f64; 10],
    user: &[EqUserPreset],
) -> String {
    preset_label_with_user_lang(gains, user, false)
}

/// Nom affiché d'un profil utilisateur dans la langue de
/// l'interface, sans jamais changer le nom stocké :
/// « Mon réglage N » devient « My Setting N » en anglais,
/// tout autre nom reste tel quel.
pub fn user_preset_display_name(name: &str, lang_en: bool) -> String {
    if lang_en {
        if let Some(number) = name.strip_prefix(EQ_USER_PRESET_PREFIX) {
            if number.parse::<usize>().is_ok() {
                return format!("My Setting {number}");
            }
        }
    }
    name.to_string()
}

/// Même nom courant, profils utilisateur compris, dans la
/// langue de l'interface.
pub fn preset_label_with_user_lang(
    gains: [f64; 10],
    user: &[EqUserPreset],
    lang_en: bool,
) -> String {
    if let Some(index) = preset_index(gains) {
        return if lang_en {
            EQ_PRESETS[index].label_en.to_string()
        } else {
            EQ_PRESETS[index].label.to_string()
        };
    }
    if let Some(index) = user_preset_index(gains, user) {
        return user_preset_display_name(&user[index].name, lang_en);
    }
    if lang_en {
        EQ_CUSTOM_LABEL_EN.to_string()
    } else {
        EQ_CUSTOM_LABEL.to_string()
    }
}

/// Parcours complet : les 22 préréglages IINA puis les
/// profils utilisateur, en bouclant aux extrémités.
/// Depuis un réglage personnalisé non enregistré,
/// avancer repart de Plat et reculer du dernier élément
/// du parcours (dernier profil, sinon dernier IINA).
pub fn cycle_preset_with_user(
    gains: [f64; 10],
    user: &[EqUserPreset],
    delta: i32,
) -> [f64; 10] {
    let total = EQ_PRESETS.len() + user.len();
    let current = preset_index(gains)
        .or_else(|| {
            user_preset_index(gains, user)
                .map(|index| EQ_PRESETS.len() + index)
        });
    let index = match current {
        Some(current) => {
            (current as i32 + delta.signum())
                .rem_euclid(total as i32) as usize
        }
        None if delta >= 0 => 0,
        None => total - 1,
    };
    if index < EQ_PRESETS.len() {
        EQ_PRESETS[index].gains
    } else {
        user[index - EQ_PRESETS.len()].gains
    }
}

/// Enregistre les gains courants comme nouveau profil
/// utilisateur et renvoie son nom. Refus (`None`) si le
/// réglage est déjà un préréglage IINA ou un profil
/// enregistré (aucun doublon), ou si le plafond est
/// atteint. Le numéro suit le plus grand suffixe
/// existant : un nom supprimé n'est jamais réattribué à
/// une autre courbe dans la même liste.
pub fn save_user_preset(
    user: &mut Vec<EqUserPreset>,
    gains: [f64; 10],
) -> Option<String> {
    let mut next = 0;
    save_user_preset_counted(user, gains, &mut next)
}

/// Même enregistrement, avec compteur persistant du
/// prochain numéro : supprimer le profil au plus grand
/// numéro puis en enregistrer un autre ne réattribue
/// jamais le même nom à une autre courbe, même après
/// redémarrage. Le compteur est relevé au moins au-delà
/// du plus grand suffixe existant (ancien fichier sans
/// compteur, compteur corrompu trop bas).
pub fn save_user_preset_counted(
    user: &mut Vec<EqUserPreset>,
    gains: [f64; 10],
    next_number: &mut usize,
) -> Option<String> {
    if user.len() >= EQ_USER_PRESETS_MAX
        || preset_index(gains).is_some()
        || user_preset_index(gains, user).is_some()
    {
        return None;
    }
    let next = (*next_number).max(
        user.iter()
            .filter_map(|preset| {
                preset
                    .name
                    .strip_prefix(EQ_USER_PRESET_PREFIX)?
                    .parse::<usize>()
                    .ok()
            })
            .max()
            .unwrap_or(0)
            + 1,
    );
    *next_number = next + 1;
    let name = format!("{EQ_USER_PRESET_PREFIX}{next}");
    user.push(EqUserPreset {
        name: name.clone(),
        gains: sanitize_gains(gains),
    });
    Some(name)
}

/// Supprime le profil utilisateur correspondant aux
/// gains courants et renvoie son nom, `None` si le
/// réglage courant n'est aucun profil enregistré. Les
/// gains courants eux-mêmes ne changent pas : le son
/// entendu reste, seul le nom disparaît du parcours.
pub fn delete_user_preset(
    user: &mut Vec<EqUserPreset>,
    gains: [f64; 10],
) -> Option<String> {
    let index = user_preset_index(gains, user)?;
    Some(user.remove(index).name)
}

/// Sérialisation persistée d'un profil : « nom|gains »,
/// gains au format de [`serialize_gains`]. Le nom
/// généré ne contient ni `|` ni retour de ligne.
pub fn serialize_user_preset(preset: &EqUserPreset) -> String {
    format!("{}|{}", preset.name, serialize_gains(preset.gains))
}

/// Relecture défensive d'un profil persisté : nom au
/// format généré exact (« Mon réglage N », N ≥ 1) et
/// 10 gains relus par [`parse_gains`]. Tout le reste
/// refuse la ligne entière, jamais un profil deviné.
pub fn parse_user_preset(text: &str) -> Option<EqUserPreset> {
    let (name, gains) = text.trim().split_once('|')?;
    let number: usize = name
        .strip_prefix(EQ_USER_PRESET_PREFIX)?
        .parse()
        .ok()?;
    if number == 0 || name.len() > 32 {
        return None;
    }
    Some(EqUserPreset {
        name: name.to_string(),
        gains: parse_gains(gains)?,
    })
}

/// Décale une bande de `steps` pas d'1 dB, borné ±12
/// sans rebouclage (au bord, le pas est sans effet, la
/// ligne l'annonce). Renvoie le nouveau gain assaini,
/// `None` si la bande n'existe pas.
pub fn step_band(gains: &mut [f64; 10], band: usize, steps: i32) -> Option<f64> {
    let slot = gains.get_mut(band)?;
    *slot = sanitize_gain(sanitize_gain(*slot) + steps as f64 * EQ_STEP_DB);
    Some(*slot)
}

/// Pose une bande à un gain absolu (curseur glissant du
/// panneau rapide) : borné ±12 sans rebouclage, valeur
/// aberrante = plat pour cette bande, les autres bandes
/// intactes. Le glisser arrondit au décibel entier en
/// amont (`panels::slider_value_from_fraction`) ; poser
/// une fraction de préréglage reste possible ici et la
/// conserve telle quelle. `None` si la bande n'existe pas.
pub fn set_band(gains: &mut [f64; 10], band: usize, gain: f64) -> Option<f64> {
    let slot = gains.get_mut(band)?;
    *slot = sanitize_gain(gain);
    Some(*slot)
}

/// Nombre pour mpv : pas de zéros inutiles, pas de « -0 »,
/// point décimal (syntaxe filtre), 3 décimales au plus.
fn fmt_filter_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    let mut s = format!("{value:.3}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s == "-0" {
        "0".to_string()
    } else {
        s
    }
}

/// Segment `af` de l'égaliseur seul : 10 filtres peaking
/// FFmpeg `equalizer`, le premier étiqueté `@pandia-eq`
/// (reconnu par `saved_filters::contains_managed_audio`
/// pour annoncer le remplacement). Plat = chaîne vide.
pub fn equalizer_filter_chain(gains: [f64; 10]) -> String {
    let gains = sanitize_gains(gains);
    if gains.iter().all(|g| *g == 0.0) {
        return String::new();
    }
    EQ_FREQUENCIES_HZ
        .iter()
        .zip(gains.iter())
        .enumerate()
        .map(|(i, (freq, gain))| {
            let label = if i == 0 { "@pandia-eq:" } else { "" };
            format!(
                "{label}equalizer=f={freq}:t=h:width={}:g={}",
                fmt_filter_number(*freq as f64 / EQ_WIDTH_DIVISOR),
                fmt_filter_number(*gain),
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Chaîne `af` gérée complète, en une seule propriété
/// (émettre deux `af` s'écraserait l'une l'autre) :
/// égaliseur d'abord (mise en forme), normalisation
/// `dynaudnorm` ensuite (niveau final), comme avant.
/// Ni l'un ni l'autre : chaîne vide, qui efface les
/// filtres gérés.
pub fn managed_audio_chain(normalize: bool, gains: [f64; 10]) -> String {
    let mut filters: Vec<String> = Vec::new();
    let eq = equalizer_filter_chain(gains);
    if !eq.is_empty() {
        filters.push(eq);
    }
    if normalize {
        filters.push("@pandia-normalize:dynaudnorm".to_string());
    }
    filters.join(",")
}

/// Valeur seule du gain, sans suffixe : « +3 »,
/// « −2,5 », « 0 » (virgule décimale, vrai signe
/// moins). C'est le champ noir étroit au-dessus de
/// chaque curseur vertical du bloc égaliseur ; la
/// saisie relue par `panels::parse_slider_input`
/// accepte exactement cette forme.
pub fn format_gain_value(gain: f64) -> String {
    let gain = sanitize_gain(gain);
    if gain == 0.0 {
        return "0".to_string();
    }
    let mut number = format!("{:.2}", gain.abs());
    while number.ends_with('0') {
        number.pop();
    }
    if number.ends_with('.') {
        number.pop();
    }
    let number = number.replace('.', ",");
    if gain > 0.0 {
        format!("+{number}")
    } else {
        format!("−{number}")
    }
}

/// Gain affiché en français : « +3 dB », « −2,5 dB »,
/// « 0 dB ».
pub fn format_gain(gain: f64) -> String {
    format!("{} dB", format_gain_value(gain))
}

/// Sérialisation persistée : 10 gains séparés par des
/// virgules, point décimal, sans zéros inutiles.
pub fn serialize_gains(gains: [f64; 10]) -> String {
    sanitize_gains(gains)
        .iter()
        .map(|g| fmt_filter_number(*g))
        .collect::<Vec<_>>()
        .join(",")
}

/// Relecture persistée défensive : exactement 10 nombres
/// finis séparés par des virgules, chacun borné ±12.
/// Tout le reste (compte faux, texte, NaN, infini) refuse
/// la ligne entière plutôt que d'appliquer une courbe
/// à moitié devinée.
pub fn parse_gains(text: &str) -> Option<[f64; 10]> {
    let parts: Vec<&str> = text.trim().split(',').collect();
    if parts.len() != 10 {
        return None;
    }
    let mut gains = [0.0; 10];
    for (slot, part) in gains.iter_mut().zip(parts.iter()) {
        let value: f64 = part.trim().parse().ok()?;
        if !value.is_finite() {
            return None;
        }
        *slot = sanitize_gain(value);
    }
    Some(gains)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequences_et_bornes_iina() {
        assert_eq!(
            EQ_FREQUENCIES_HZ,
            [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]
        );
        assert_eq!(EQ_BAND_LABELS[5], "1k");
        assert_eq!(EQ_BAND_LABELS[9], "16k");
        assert_eq!((EQ_GAIN_MIN_DB, EQ_GAIN_MAX_DB), (-12.0, 12.0));
    }

    #[test]
    fn prereglages_iina_complets_et_bornes() {
        assert_eq!(EQ_PRESETS.len(), 22);
        assert_eq!(EQ_PRESETS[0].label, "Plat");
        assert!(is_flat(EQ_PRESETS[0].gains));
        let mut ids: Vec<&str> = EQ_PRESETS.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 22, "identifiants en double");
        for preset in EQ_PRESETS {
            for gain in preset.gains {
                assert!(
                    gain.is_finite()
                        && (EQ_GAIN_MIN_DB..=EQ_GAIN_MAX_DB).contains(&gain),
                    "{} : gain {gain} hors bornes",
                    preset.id
                );
            }
            // Chaque préréglage se reconnaît lui-même.
            assert_eq!(
                preset_label(preset.gains),
                preset.label,
                "{} non reconnu",
                preset.id
            );
        }
        // Gains exacts relevés, témoins par famille.
        assert_eq!(EQ_PRESETS[1].gains[2], 3.95, "acoustique 125 Hz");
        assert_eq!(EQ_PRESETS[16].gains[1], 6.92, "R&B 64 Hz");
        assert_eq!(EQ_PRESETS[21].gains[6], 4.84, "parole 2 kHz");
    }

    #[test]
    fn cycle_prereglages_boucle_et_personnalise() {
        let flat = EQ_PRESETS[0].gains;
        assert_eq!(preset_label(cycle_preset(flat, 1)), "Acoustique");
        assert_eq!(preset_label(cycle_preset(flat, -1)), "Parole");
        let parole = EQ_PRESETS[21].gains;
        assert_eq!(preset_label(cycle_preset(parole, 1)), "Plat");
        // Personnalisé : avancer repart de Plat, reculer du dernier.
        let custom = EQ_LEGACY_GAINS_DB;
        assert_eq!(preset_label(custom), EQ_CUSTOM_LABEL);
        assert_eq!(preset_label(cycle_preset(custom, 1)), "Plat");
        assert_eq!(preset_label(cycle_preset(custom, -1)), "Parole");
    }

    #[test]
    fn pas_bande_borne_sans_rebouclage() {
        let mut gains = [0.0; 10];
        assert_eq!(step_band(&mut gains, 0, 1), Some(1.0));
        assert_eq!(step_band(&mut gains, 0, -3), Some(-2.0));
        assert_eq!(step_band(&mut gains, 0, 99), Some(12.0));
        assert_eq!(step_band(&mut gains, 0, 1), Some(12.0), "bord sans effet");
        assert_eq!(step_band(&mut gains, 0, -99), Some(-12.0));
        assert_eq!(step_band(&mut gains, 10, 1), None);
        // Fraction de préréglage préservée par le pas.
        let mut preset = EQ_PRESETS[1].gains;
        assert_eq!(step_band(&mut preset, 2, 1), Some(4.95));
        assert_eq!(preset_label(preset), EQ_CUSTOM_LABEL);
        // Valeur corrompue assainie avant le pas.
        let mut corrupt = [f64::NAN; 10];
        assert_eq!(step_band(&mut corrupt, 3, 1), Some(1.0));
        // Pose absolue du curseur glissant : bornée, autres
        // bandes intactes, aberrante = plat, bande absente.
        let mut gains = EQ_PRESETS[1].gains;
        let before = gains;
        assert_eq!(set_band(&mut gains, 0, 7.0), Some(7.0));
        assert_eq!(gains[1..], before[1..]);
        assert_eq!(set_band(&mut gains, 0, 99.0), Some(12.0));
        assert_eq!(set_band(&mut gains, 0, f64::NAN), Some(0.0));
        assert_eq!(set_band(&mut gains, 10, 3.0), None);
    }

    #[test]
    fn chaine_filtre_exacte_et_plat_vide() {
        assert_eq!(equalizer_filter_chain([0.0; 10]), "");
        assert_eq!(managed_audio_chain(false, [0.0; 10]), "");
        assert_eq!(
            managed_audio_chain(true, [0.0; 10]),
            "@pandia-normalize:dynaudnorm"
        );
        let mut gains = [0.0; 10];
        gains[0] = 3.0;
        gains[9] = -2.5;
        let chain = managed_audio_chain(true, gains);
        // 10 filtres equalizer, premier étiqueté, largeurs
        // f/1,224744871, normalisation en dernier.
        assert_eq!(chain.matches("equalizer=f=").count(), 10, "{chain}");
        assert!(
            chain.starts_with("@pandia-eq:equalizer=f=32:t=h:width=26.128:g=3,"),
            "{chain}"
        );
        assert!(chain.contains("equalizer=f=1000:t=h:width=816.497:g=0"), "{chain}");
        assert!(
            chain.ends_with(
                "equalizer=f=16000:t=h:width=13063.945:g=-2.5,\
                 @pandia-normalize:dynaudnorm"
            ),
            "{chain}"
        );
        assert!(!chain.contains("lavfi"), "chaîne enregistrable : {chain}");
        assert!(!chain.contains("superequalizer"), "ancien filtre : {chain}");
        // Gains corrompus/hors bornes assainis dans la chaîne.
        let mut corrupt = [0.0; 10];
        corrupt[4] = 99.0;
        corrupt[5] = f64::INFINITY;
        let chain = equalizer_filter_chain(corrupt);
        assert!(chain.contains("f=500:t=h:width=408.248:g=12"), "{chain}");
        assert!(chain.contains("f=1000:t=h:width=816.497:g=0"), "{chain}");
    }

    #[test]
    fn persistance_aller_retour_et_refus() {
        for preset in EQ_PRESETS {
            let text = serialize_gains(preset.gains);
            assert_eq!(parse_gains(&text), Some(preset.gains), "{}", preset.id);
        }
        assert_eq!(serialize_gains([0.0; 10]), "0,0,0,0,0,0,0,0,0,0");
        assert_eq!(
            parse_gains("3,3,2,1,0,0,0,1,2,3"),
            Some(EQ_LEGACY_GAINS_DB)
        );
        // Bornes assainies, espaces tolérés.
        assert_eq!(
            parse_gains(" 99 ,-99,0,0,0,0,0,0,0,0 "),
            Some([12.0, -12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])
        );
        // Refus entiers : compte faux, texte, NaN, infini, vide.
        for bad in [
            "",
            "1,2,3",
            "1,2,3,4,5,6,7,8,9,10,11",
            "a,0,0,0,0,0,0,0,0,0",
            "NaN,0,0,0,0,0,0,0,0,0",
            "inf,0,0,0,0,0,0,0,0,0",
            "1;2;3;4;5;6;7;8;9;10",
        ] {
            assert_eq!(parse_gains(bad), None, "{bad:?} accepté");
        }
    }


    #[test]
    fn profils_utilisateur_cycle_persistance_et_refus() {
        let mut user: Vec<EqUserPreset> = Vec::new();
        let custom = EQ_LEGACY_GAINS_DB;
        // Enregistrement, nom généré, aucun doublon.
        assert_eq!(
            save_user_preset(&mut user, custom).as_deref(),
            Some("Mon réglage 1")
        );
        assert_eq!(save_user_preset(&mut user, custom), None);
        // Un préréglage IINA ne se réenregistre pas.
        assert_eq!(save_user_preset(&mut user, EQ_PRESETS[1].gains), None);
        assert_eq!(preset_label_with_user(custom, &user), "Mon réglage 1");
        // Parcours complet : dernier IINA -> profil -> Plat,
        // et retour arrière depuis Plat vers le profil.
        let parole = EQ_PRESETS[21].gains;
        assert_eq!(cycle_preset_with_user(parole, &user, 1), custom);
        assert_eq!(
            cycle_preset_with_user(custom, &user, 1),
            EQ_PRESETS[0].gains
        );
        assert_eq!(
            cycle_preset_with_user(EQ_PRESETS[0].gains, &user, -1),
            custom
        );
        // Personnalisé non enregistré : reculer vise le
        // dernier élément du parcours.
        let mut other = custom;
        other[0] += 1.0;
        assert_eq!(preset_label_with_user(other, &user), EQ_CUSTOM_LABEL);
        assert_eq!(cycle_preset_with_user(other, &user, -1), custom);
        // Persistance aller-retour et refus entiers.
        let text = serialize_user_preset(&user[0]);
        assert_eq!(parse_user_preset(&text), Some(user[0].clone()));
        for bad in [
            "Mon réglage 0|0,0,0,0,0,0,0,0,0,0",
            "Libre|0,0,0,0,0,0,0,0,0,0",
            "Mon réglage 2|1,2,3",
            "Mon réglage 2",
            "Mon réglage x|0,0,0,0,0,0,0,0,0,0",
        ] {
            assert_eq!(parse_user_preset(bad), None, "{bad:?} accepté");
        }
        // Suppression du profil courant, nom jamais
        // réattribué dans la même liste après suppression
        // d'un profil plus ancien.
        assert_eq!(
            save_user_preset(&mut user, other).as_deref(),
            Some("Mon réglage 2")
        );
        assert_eq!(
            delete_user_preset(&mut user, custom).as_deref(),
            Some("Mon réglage 1")
        );
        assert_eq!(delete_user_preset(&mut user, custom), None);
        let mut third = other;
        third[1] += 1.0;
        assert_eq!(
            save_user_preset(&mut user, third).as_deref(),
            Some("Mon réglage 3")
        );
        // Compteur persistant : supprimer le plus grand
        // numéro ne le réattribue jamais.
        let mut counted: Vec<EqUserPreset> = Vec::new();
        let mut next_number = 0;
        assert_eq!(
            save_user_preset_counted(&mut counted, custom, &mut next_number)
                .as_deref(),
            Some("Mon réglage 1")
        );
        assert_eq!(next_number, 2);
        delete_user_preset(&mut counted, custom);
        assert_eq!(
            save_user_preset_counted(&mut counted, other, &mut next_number)
                .as_deref(),
            Some("Mon réglage 2")
        );
        // Plafond dur.
        let mut full: Vec<EqUserPreset> = (0..EQ_USER_PRESETS_MAX)
            .map(|i| EqUserPreset {
                name: format!("{EQ_USER_PRESET_PREFIX}{}", i + 1),
                gains: [i as f64 * 0.5 + 0.25; 10],
            })
            .collect();
        assert_eq!(save_user_preset(&mut full, custom), None);
    }

    #[test]
    fn libelles_anglais_prereglages_et_profils() {
        assert_eq!(preset_label_lang([0.0; 10], true), "Flat");
        assert_eq!(
            preset_label_lang(EQ_PRESETS[7].gains, true),
            "Bass Booster"
        );
        assert_eq!(
            preset_label_lang(EQ_LEGACY_GAINS_DB, true),
            EQ_CUSTOM_LABEL_EN
        );
        let user = vec![EqUserPreset {
            name: "Mon réglage 3".into(),
            gains: EQ_LEGACY_GAINS_DB,
        }];
        assert_eq!(
            preset_label_with_user_lang(EQ_LEGACY_GAINS_DB, &user, true),
            "My Setting 3"
        );
        assert_eq!(
            preset_label_with_user_lang(EQ_LEGACY_GAINS_DB, &user, false),
            "Mon réglage 3"
        );
        assert_eq!(user_preset_display_name("Libre", true), "Libre");
        for preset in EQ_PRESETS {
            assert!(!preset.label_en.is_empty(), "{}", preset.id);
        }
    }

    #[test]
    fn affichage_gains_francais() {
        assert_eq!(format_gain(0.0), "0 dB");
        assert_eq!(format_gain(-0.0), "0 dB");
        assert_eq!(format_gain(3.0), "+3 dB");
        assert_eq!(format_gain(-2.5), "−2,5 dB");
        assert_eq!(format_gain(3.95), "+3,95 dB");
        assert_eq!(format_gain(99.0), "+12 dB");
        assert_eq!(format_gain(f64::NAN), "0 dB");
        // Champ noir du curseur vertical : même valeur
        // exacte sans suffixe, relisible telle quelle.
        assert_eq!(format_gain_value(0.0), "0");
        assert_eq!(format_gain_value(3.95), "+3,95");
        assert_eq!(format_gain_value(-12.0), "−12");
        assert_eq!(
            crate::panels::parse_slider_input(
                &format_gain_value(-2.5)),
            Some(-2.5));
    }
}
