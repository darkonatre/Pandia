//! Delogo (Vidéo ▸ Delogo…), modèle pur et testable, façon
//! IINA : zone rectangulaire (X/Y/Largeur/Hauteur) en % de
//! l'image source ou en pixels, aperçu en direct, Annuler
//! qui restaure exactement l'état précédent, Appliquer qui
//! garde (coche Delogo), Réinitialiser qui retire le filtre.
//!
//! Branchement libmpv : le filtre vidéo `delogo` de la
//! chaîne `vf` (`delogo=x=…:y=…:w=…:h=…`, interpolation des
//! pixels autour du logo, bande par défaut de libmpv). Seul
//! le segment `delogo` de la chaîne est remplacé ou retiré :
//! les autres filtres (miroirs `hflip`/`vflip`…) sont
//! préservés tels quels, dans leur ordre, et Annuler/Échap
//! réécrivent la chaîne `vf` capturée à l'ouverture, mot
//! pour mot. Un éventuel libellé `@nom:` du filtre existant
//! est conservé lors d'un remplacement.
//!
//! Borne libavfilter vérifiée (ffmpeg 8.1, 18 déc. 2026) :
//! la zone doit laisser au moins 1 px de bord tout autour
//! (`x ≥ 1`, `y ≥ 1`, `x + w ≤ largeur − 1`,
//! `y + h ≤ hauteur − 1`), sinon le filtre refuse de se
//! configurer (« Logo area is outside of the frame »). La
//! validation refuse donc ces zones avec un message clair
//! plutôt que d'envoyer à libmpv un filtre qui casserait
//! l'image. NaN, infini, négatif et texte non numérique
//! sont rejetés à l'analyse des champs, comme le rognage.

use crate::custom_crop::{format_value, parse_field, CropUnit, MAX_SOURCE_DIM};

/// Zone proposée à l'ouverture quand aucun delogo n'existe :
/// logo classique en haut à droite. Aucun aperçu n'est écrit
/// à l'ouverture (l'image ne saute pas) ; Appliquer sans
/// toucher aux champs applique cette zone, Annuler ne
/// change rien.
pub const DEFAULT_ZONE_PERCENT: DelogoZone = DelogoZone {
    x: 80.0,
    y: 5.0,
    w: 15.0,
    h: 10.0,
};

/// Zone du logo, dans l'unité courante. X/Largeur sont
/// relatifs à la largeur source, Y/Hauteur à sa hauteur.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DelogoZone {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl DelogoZone {
    pub const ZERO: DelogoZone = DelogoZone {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    };

    pub fn is_zero(self) -> bool {
        self.x == 0.0 && self.y == 0.0 && self.w == 0.0 && self.h == 0.0
    }

    /// Ordre des champs de l'éditeur : X, Y, Largeur, Hauteur.
    pub fn as_array(self) -> [f64; 4] {
        [self.x, self.y, self.w, self.h]
    }

    pub fn from_array(values: [f64; 4]) -> Self {
        Self {
            x: values[0],
            y: values[1],
            w: values[2],
            h: values[3],
        }
    }
}

/// Rectangle en pixels envoyé à libmpv.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DelogoRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl DelogoRect {
    /// Segment de filtre `vf` (bande par défaut de libmpv).
    pub fn filter_value(self) -> String {
        format!("delogo=x={}:y={}:w={}:h={}", self.x, self.y, self.w, self.h)
    }
}

fn valid_source(source: (u32, u32)) -> bool {
    // Au moins 3×3 : une zone d'1 px avec 1 px de bord
    // tout autour, exigé par libavfilter.
    source.0 >= 3
        && source.1 >= 3
        && source.0 <= MAX_SOURCE_DIM
        && source.1 <= MAX_SOURCE_DIM
}

const FIELD_NAMES: [&str; 4] = ["X", "Y", "Largeur", "Hauteur"];

/// Analyse les quatre champs texte. Mêmes règles que le
/// rognage : virgule décimale et suffixes `%`/`px` acceptés ;
/// vide, NaN, infini, négatif (même `-0`) et texte non
/// numérique rejetés, avec le nom du champ fautif.
pub fn parse_fields(fields: [&str; 4]) -> Result<DelogoZone, String> {
    let mut values = [0.0; 4];
    for (i, field) in fields.iter().enumerate() {
        values[i] = parse_field(field).ok_or_else(|| {
            format!(
                "{} : valeur invalide « {} » (nombre ≥ 0 attendu)",
                FIELD_NAMES[i],
                field.trim()
            )
        })?;
    }
    Ok(DelogoZone::from_array(values))
}

/// Valide une zone contre la taille source et produit le
/// rectangle libmpv, ou `None` si les quatre champs sont à
/// zéro (aucun delogo : c'est la forme « retiré »). Les
/// bords sont arrondis vers l'extérieur (début vers le bas,
/// fin vers le haut) pour couvrir toute la zone demandée,
/// puis la borne libavfilter est vérifiée sur le rectangle
/// final : au moins 1 px de bord tout autour.
pub fn validate(
    zone: DelogoZone,
    unit: CropUnit,
    source: (u32, u32),
) -> Result<Option<DelogoRect>, String> {
    if !valid_source(source) {
        return Err("Dimensions de la vidéo inconnues pour le moment".to_string());
    }
    for (i, v) in zone.as_array().into_iter().enumerate() {
        // `-0.0` aussi refusé (parse_field le rejette déjà
        // côté champs, validate reste stricte en direct).
        if !v.is_finite() || v < 0.0 || (v == 0.0 && v.is_sign_negative()) {
            return Err(format!(
                "{} : valeur invalide (nombre ≥ 0 attendu, NaN refusé)",
                FIELD_NAMES[i]
            ));
        }
    }
    if zone.is_zero() {
        return Ok(None);
    }
    if zone.w == 0.0 || zone.h == 0.0 {
        return Err(
            "Largeur et hauteur doivent être supérieures à 0 (ou tout à zéro pour retirer le delogo)"
                .to_string(),
        );
    }
    let (sw, sh) = (source.0 as f64, source.1 as f64);
    // Bords en pixels, avant arrondi.
    let (left, right, top, bottom) = match unit {
        CropUnit::Pixels => (zone.x, zone.x + zone.w, zone.y, zone.y + zone.h),
        CropUnit::Percent => (
            zone.x / 100.0 * sw,
            (zone.x + zone.w) / 100.0 * sw,
            zone.y / 100.0 * sh,
            (zone.y + zone.h) / 100.0 * sh,
        ),
    };
    if right > sw || bottom > sh {
        return Err(match unit {
            CropUnit::Percent => {
                "Zone hors image : X + Largeur et Y + Hauteur doivent rester sous 100 %"
                    .to_string()
            }
            CropUnit::Pixels => format!(
                "Zone hors image : X + Largeur ≤ {} px et Y + Hauteur ≤ {} px",
                source.0, source.1
            ),
        });
    }
    let x = left.floor() as u32;
    let y = top.floor() as u32;
    let right_edge = right.ceil() as u32;
    let bottom_edge = bottom.ceil() as u32;
    // Borne libavfilter : les pixels juste à l'extérieur du
    // rectangle servent à interpoler, il en faut tout autour.
    if x < 1 || y < 1 || right_edge > source.0 - 1 || bottom_edge > source.1 - 1 {
        return Err(
            "Zone trop au bord : laisser au moins 1 px tout autour (libmpv l'exige)"
                .to_string(),
        );
    }
    let w = right_edge - x;
    let h = bottom_edge - y;
    if w < 1 || h < 1 {
        return Err("Zone trop petite : delogo refusé".to_string());
    }
    Ok(Some(DelogoRect { x, y, w, h }))
}

/// Convertit la zone d'une unité à l'autre, par les bords :
/// % → px couvre exactement le rectangle que les % auraient
/// produit (début vers le bas, fin vers le haut) ; px → %
/// tronque les bords au centième vers le bas, donc un état
/// valide reste valide après bascule (la zone peut perdre
/// au plus 1 px de couverture, jamais déborder).
pub fn convert(
    zone: DelogoZone,
    from: CropUnit,
    to: CropUnit,
    source: (u32, u32),
) -> DelogoZone {
    if from == to || !valid_source(source) || zone.is_zero() {
        return zone;
    }
    let (sw, sh) = (source.0 as f64, source.1 as f64);
    match (from, to) {
        (CropUnit::Percent, CropUnit::Pixels) => {
            let x = (zone.x / 100.0 * sw).floor();
            let right = ((zone.x + zone.w) / 100.0 * sw).ceil();
            let y = (zone.y / 100.0 * sh).floor();
            let bottom = ((zone.y + zone.h) / 100.0 * sh).ceil();
            DelogoZone {
                x,
                y,
                w: (right - x).max(0.0),
                h: (bottom - y).max(0.0),
            }
        }
        (CropUnit::Pixels, CropUnit::Percent) => {
            let trunc2 = |v: f64| (v * 100.0).floor() / 100.0;
            let x = trunc2(zone.x / sw * 100.0);
            let right = trunc2((zone.x + zone.w) / sw * 100.0);
            let y = trunc2(zone.y / sh * 100.0);
            let bottom = trunc2((zone.y + zone.h) / sh * 100.0);
            DelogoZone {
                x,
                y,
                w: (right - x).max(0.0),
                h: (bottom - y).max(0.0),
            }
        }
        _ => zone,
    }
}

pub fn format_fields(zone: DelogoZone, unit: CropUnit) -> [String; 4] {
    zone.as_array().map(|v| format_value(v, unit))
}

/// Découpe une chaîne `vf` en segments de filtres, en
/// respectant les crochets (`lavfi=[…]`), les guillemets,
/// les échappements et le quoting `%longueur%…` de mpv :
/// une virgule dans un paramètre ne coupe pas un filtre.
/// Les segments sont rendus élagués, les vides écartés.
pub fn split_vf_filters(vf: &str) -> Vec<String> {
    // Parcours en octets : le quoting %n% de mpv compte des
    // octets, pas des caractères. Les séparateurs cherchés
    // sont ASCII, les coupes tombent donc toujours sur des
    // frontières de caractères valides.
    let bytes = vf.as_bytes();
    let mut segments = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if let Some(q) = quote {
            if c == b'\\' {
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match c {
            b'\\' => i += 2,
            b'\'' | b'"' => {
                quote = Some(c);
                i += 1;
            }
            b'[' => {
                depth += 1;
                i += 1;
            }
            b']' => {
                depth = (depth - 1).max(0);
                i += 1;
            }
            b'%' if depth == 0 => {
                // Quoting mpv %n%<n octets> : sauté tel quel,
                // virgules comprises.
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > i + 1 && j < bytes.len() && bytes[j] == b'%' {
                    if let Ok(len) = vf[i + 1..j].parse::<usize>() {
                        i = (j + 1 + len).min(bytes.len());
                        continue;
                    }
                }
                i += 1;
            }
            b',' if depth == 0 => {
                let segment = vf[start..i].trim();
                if !segment.is_empty() {
                    segments.push(segment.to_string());
                }
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    let segment = vf[start..].trim();
    if !segment.is_empty() {
        segments.push(segment.to_string());
    }
    segments
}

/// Décompose un segment : désactivé (`!` initial), libellé
/// (`@nom:`) et nom du filtre. `None` si le segment ne
/// ressemble pas à un filtre nommé.
fn filter_parts(segment: &str) -> Option<(bool, Option<String>, &str)> {
    let mut rest = segment.trim();
    let disabled = rest.starts_with('!');
    if disabled {
        rest = rest[1..].trim_start();
    }
    let mut label = None;
    if let Some(after_at) = rest.strip_prefix('@') {
        let (name, after) = after_at.split_once(':')?;
        if name.is_empty() || name.contains(['=', ',', ' ']) {
            return None;
        }
        label = Some(name.to_string());
        rest = after.trim_start();
        // `!` aussi accepté après le libellé (@nom:!delogo).
        if let Some(after_bang) = rest.strip_prefix('!') {
            return filter_parts_named(true, label, after_bang.trim_start());
        }
    }
    filter_parts_named(disabled, label, rest)
}

fn filter_parts_named<'a>(
    disabled: bool,
    label: Option<String>,
    rest: &'a str,
) -> Option<(bool, Option<String>, &'a str)> {
    let name = rest.split('=').next()?.trim();
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    Some((disabled, label, name))
}

fn is_delogo_segment(segment: &str) -> bool {
    matches!(filter_parts(segment), Some((_, _, "delogo")))
}

/// Un delogo actif (non désactivé par `!`) est-il dans la
/// chaîne ? C'est la coche du menu Vidéo ▸ Delogo….
pub fn has_active_delogo(vf: &str) -> bool {
    split_vf_filters(vf)
        .iter()
        .any(|s| matches!(filter_parts(s), Some((false, _, "delogo"))))
}

/// Rectangle du premier segment `delogo` lisible (paramètres
/// nommés ou positionnels `x:y:w:h[:bande[:show]]`), ou
/// `None` si aucun delogo ou paramètres illisibles (valeurs
/// non entières, clé inconnue, doublon, manquant). Un
/// delogo illisible reste un delogo : la session le garde
/// tel quel tant qu'on ne modifie pas la zone.
pub fn parse_delogo_rect(vf: &str) -> Option<DelogoRect> {
    let segment = split_vf_filters(vf)
        .into_iter()
        .find(|s| is_delogo_segment(s))?;
    parse_delogo_segment(&segment)
}

fn parse_delogo_segment(segment: &str) -> Option<DelogoRect> {
    let (_, _, name) = filter_parts(segment)?;
    if name != "delogo" {
        return None;
    }
    let rest = segment.trim().trim_start_matches('!').trim_start();
    let rest = match rest.strip_prefix('@') {
        Some(after_at) => after_at.split_once(':')?.1,
        None => rest,
    };
    let rest = rest.trim_start().trim_start_matches('!').trim_start();
    let params = rest.split_once('=')?.1;
    if params.trim().is_empty() {
        return None;
    }
    let mut values: [Option<i64>; 4] = [None; 4];
    let mut band_seen = false;
    let mut show_seen = false;
    for (position, param) in params.split(':').enumerate() {
        let param = param.trim();
        if param.is_empty() {
            return None;
        }
        let (key, value) = match param.split_once('=') {
            Some((key, value)) => (key.trim(), value.trim()),
            None => (
                match position {
                    0 => "x",
                    1 => "y",
                    2 => "w",
                    3 => "h",
                    4 => "band",
                    5 => "show",
                    _ => return None,
                },
                param,
            ),
        };
        match key {
            "x" | "y" | "w" | "h" => {
                let index = ["x", "y", "w", "h"].iter().position(|k| *k == key)?;
                if values[index].is_some() {
                    return None;
                }
                values[index] = Some(value.parse::<i64>().ok()?);
            }
            "band" | "t" => {
                if band_seen || value.parse::<i64>().ok()? < 0 {
                    return None;
                }
                band_seen = true;
            }
            "show" => {
                if show_seen
                    || !matches!(
                        value.to_ascii_lowercase().as_str(),
                        "0" | "1" | "yes" | "no" | "true" | "false" | "on" | "off"
                    )
                {
                    return None;
                }
                show_seen = true;
            }
            _ => return None,
        }
    }
    let [x, y, w, h] = values;
    let rect = DelogoRect {
        x: u32::try_from(x?).ok()?,
        y: u32::try_from(y?).ok()?,
        w: u32::try_from(w?).ok()?,
        h: u32::try_from(h?).ok()?,
    };
    if rect.w < 1 || rect.h < 1 {
        return None;
    }
    Some(rect)
}

/// Chaîne `vf` avec le delogo demandé : tous les segments
/// `delogo` existants sont retirés, le nouveau (si `rect`)
/// prend la place du premier retiré — ou la fin de chaîne
/// s'il n'y en avait aucun — avec son éventuel libellé
/// `@nom:` conservé. Les autres filtres sont recopiés tels
/// quels, dans leur ordre. Chaîne vide = aucun filtre.
pub fn build_vf(previous_vf: &str, rect: Option<DelogoRect>) -> String {
    let segments = split_vf_filters(previous_vf);
    let mut out: Vec<String> = Vec::new();
    let mut insert_at: Option<usize> = None;
    let mut label: Option<String> = None;
    for segment in &segments {
        if is_delogo_segment(segment) {
            if insert_at.is_none() {
                insert_at = Some(out.len());
                label = filter_parts(segment).and_then(|(_, label, _)| label);
            }
        } else {
            out.push(segment.clone());
        }
    }
    if let Some(rect) = rect {
        let filter = match label {
            Some(label) => format!("@{label}:{}", rect.filter_value()),
            None => rect.filter_value(),
        };
        out.insert(insert_at.unwrap_or(out.len()), filter);
    }
    out.join(",")
}

/// Zone initiale de l'éditeur, en % : delogo existant relu
/// (borné à l'image pour l'affichage), sinon zone par
/// défaut haut-droite. Aucun aperçu n'est écrit à
/// l'ouverture, donc même un delogo illisible ne change
/// rien tant qu'on ne touche pas aux champs.
pub fn initial_zone(previous_vf: &str, source: (u32, u32)) -> DelogoZone {
    if !valid_source(source) {
        return DEFAULT_ZONE_PERCENT;
    }
    match parse_delogo_rect(previous_vf) {
        Some(rect) => {
            let (sw, sh) = (source.0 as f64, source.1 as f64);
            let x = (rect.x as f64 / sw * 100.0).min(100.0);
            let y = (rect.y as f64 / sh * 100.0).min(100.0);
            DelogoZone {
                x,
                y,
                w: (rect.w as f64 / sw * 100.0).min(100.0 - x),
                h: (rect.h as f64 / sh * 100.0).min(100.0 - y),
            }
        }
        None => DEFAULT_ZONE_PERCENT,
    }
}

/// Résultat d'Appliquer : chaîne `vf` à écrire, delogo
/// actif ou non (coche), et si rien n'a changé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplyOutcome {
    pub vf: String,
    pub active: bool,
    pub unchanged: bool,
}

/// Session d'édition ouverte depuis le menu. Capture la
/// chaîne `vf` exacte à l'ouverture ; l'aperçu n'écrit
/// dans libmpv qu'après une première modification valide,
/// Annuler restaure la chaîne capturée telle quelle
/// (miroirs et autres filtres compris), Appliquer sans
/// modification garde un delogo existant au lieu de le
/// réécrire en rectangle approché — et applique la zone
/// par défaut s'il n'y en avait aucun.
#[derive(Clone, Debug, PartialEq)]
pub struct DelogoEditorSession {
    previous_vf: String,
    source: (u32, u32),
    unit: CropUnit,
    zone: DelogoZone,
    /// Zone d'ouverture en % : revenir exactement à ces
    /// valeurs (retaper, basculer d'unité) n'est pas une
    /// modification quand un delogo actif existait déjà.
    initial: DelogoZone,
    /// Dimensions à l'ouverture : si le fichier change, les
    /// mêmes % ne sont plus « sans modification », ils se
    /// réinterprètent sur la nouvelle image.
    initial_source: (u32, u32),
    edited: bool,
    /// Un segment delogo existait à l'ouverture (actif,
    /// désactivé ou illisible) : le retirer est un
    /// changement, même si les champs reviennent à zéro.
    previous_any: bool,
    /// Un delogo actif existait : Appliquer sans
    /// modification le garde tel quel, coche comprise.
    previous_active: bool,
}

impl DelogoEditorSession {
    /// Ouvre l'éditeur ; `None` si les dimensions source
    /// sont inconnues, aberrantes ou trop petites pour une
    /// zone avec bord (pas d'éditeur à l'aveugle).
    pub fn open(previous_vf: &str, source: (u32, u32)) -> Option<Self> {
        if !valid_source(source) {
            return None;
        }
        let initial = initial_zone(previous_vf, source);
        Some(Self {
            // Chaîne d'origine conservée mot pour mot, espaces
            // compris : Annuler la réécrit telle quelle.
            previous_vf: previous_vf.to_string(),
            source,
            unit: CropUnit::Percent,
            zone: initial,
            initial,
            initial_source: source,
            edited: false,
            previous_any: split_vf_filters(previous_vf)
                .iter()
                .any(|s| is_delogo_segment(s)),
            previous_active: has_active_delogo(previous_vf),
        })
    }

    pub fn source(&self) -> (u32, u32) {
        self.source
    }

    pub fn unit(&self) -> CropUnit {
        self.unit
    }

    pub fn zone(&self) -> DelogoZone {
        self.zone
    }

    pub fn edited(&self) -> bool {
        self.edited
    }

    /// La zone est-elle exactement celle d'ouverture, dans
    /// l'unité courante (troncatures d'affichage et de
    /// conversion comprises) ?
    fn matches_initial(
        &self,
        zone: DelogoZone,
        unit: CropUnit,
        source: (u32, u32),
    ) -> bool {
        if source != self.initial_source {
            return false;
        }
        let expected = match unit {
            CropUnit::Percent => DelogoZone::from_array(
                self.initial
                    .as_array()
                    .map(|v| (v * 100.0).floor() / 100.0),
            ),
            CropUnit::Pixels => convert(
                // Depuis les % affichés (tronqués au
                // centième) : basculer d'unité seule sur un
                // delogo existant ne décale pas sa zone d'1 px.
                DelogoZone::from_array(
                    self.initial
                        .as_array()
                        .map(|v| (v * 100.0).floor() / 100.0),
                ),
                CropUnit::Percent,
                CropUnit::Pixels,
                source,
            ),
        };
        zone.as_array()
            .into_iter()
            .zip(expected.as_array())
            .all(|(a, b)| (a - b).abs() < 1e-9)
    }

    /// Chaîne d'aperçu pour une zone validée : zéro retire
    /// le delogo (autres filtres gardés), retour aux valeurs
    /// d'ouverture avec delogo actif préexistant restaure la
    /// chaîne exacte, sinon le nouveau rectangle remplace
    /// l'ancien segment.
    fn preview_vf(
        &mut self,
        zone: DelogoZone,
        rect: Option<DelogoRect>,
        source: (u32, u32),
    ) -> String {
        self.source = source;
        self.zone = zone;
        if zone.is_zero() {
            self.edited = self.previous_any;
            if self.previous_any {
                build_vf(&self.previous_vf, None)
            } else {
                self.previous_vf.clone()
            }
        } else if self.previous_active && self.matches_initial(zone, self.unit, source) {
            self.edited = false;
            self.previous_vf.clone()
        } else {
            self.edited = true;
            build_vf(&self.previous_vf, rect)
        }
    }

    /// Aperçu en direct : analyse + valide les champs contre
    /// les dimensions courantes (le fichier a pu changer
    /// pendant l'édition : les % se réinterprètent, les px
    /// sont revalidés) et rend la chaîne `vf` à écrire. En
    /// cas d'erreur, rien n'est à écrire : le dernier aperçu
    /// valide reste à l'écran, mais la session est marquée
    /// modifiée pour qu'Appliquer refuse aussi au lieu de
    /// fermer en silence sur des champs invalides.
    pub fn preview(
        &mut self,
        fields: [&str; 4],
        current_source: Option<(u32, u32)>,
    ) -> Result<String, String> {
        let source = current_source
            .filter(|s| valid_source(*s))
            .unwrap_or(self.source);
        let zone = match parse_fields(fields) {
            Ok(zone) => zone,
            Err(e) => {
                self.edited = true;
                return Err(e);
            }
        };
        match validate(zone, self.unit, source) {
            Ok(rect) => Ok(self.preview_vf(zone, rect, source)),
            Err(e) => {
                self.edited = true;
                Err(e)
            }
        }
    }

    /// Réinitialiser : champs à zéro, aperçu sans delogo
    /// (les autres filtres restent). Annuler après un reset
    /// restaure toujours la chaîne d'ouverture ; Appliquer
    /// après un reset retire le delogo (coche enlevée).
    pub fn reset(&mut self) -> String {
        self.zone = DelogoZone::ZERO;
        self.edited = self.previous_any;
        if self.previous_any {
            build_vf(&self.previous_vf, None)
        } else {
            self.previous_vf.clone()
        }
    }

    /// Bascule % ↔ px : convertit les champs courants et
    /// rend les nouveaux textes + la chaîne d'aperçu (même
    /// zone, aux arrondis près). Champs invalides = erreur
    /// et unité inchangée. La bascule seule sur les valeurs
    /// d'ouverture ne compte pas comme modification et
    /// n'écrit aucun aperçu surprise : sans delogo
    /// préexistant, la zone par défaut ne s'applique qu'à
    /// Appliquer (ou à une vraie modification des champs).
    pub fn switch_unit(
        &mut self,
        fields: [&str; 4],
        to: CropUnit,
        current_source: Option<(u32, u32)>,
    ) -> Result<([String; 4], String), String> {
        let source = current_source
            .filter(|s| valid_source(*s))
            .unwrap_or(self.source);
        let zone = parse_fields(fields)?;
        let converted = convert(zone, self.unit, to, source);
        if !zone.is_zero() && converted.is_zero() {
            return Err(match to {
                CropUnit::Percent => {
                    "Zone trop petite pour les % : rester en pixels".to_string()
                }
                CropUnit::Pixels => {
                    "Zone trop petite pour les pixels : rester en %".to_string()
                }
            });
        }
        let rect = validate(converted, to, source)?;
        let was_edited = self.edited;
        self.unit = to;
        // Bascule seule sur l'ouverture, sans modification
        // en cours : aucun aperçu écrit, chaîne d'origine
        // exacte gardée à l'écran (delogo existant, zone par
        // défaut pas encore appliquée, ou zéro).
        let value = if !was_edited
            && (converted.is_zero() || self.matches_initial(converted, to, source))
        {
            self.source = source;
            self.zone = converted;
            self.edited = false;
            self.previous_vf.clone()
        } else {
            self.preview_vf(converted, rect, source)
        };
        Ok((format_fields(converted, to), value))
    }

    /// Appliquer : les champs font foi. Tout à zéro retire
    /// le delogo (ou ne change rien s'il n'y en avait
    /// aucun) ; valeurs d'ouverture avec delogo actif
    /// préexistant gardent la chaîne exacte ; sinon la zone
    /// est revalidée (invalide = erreur, l'éditeur reste
    /// ouvert) et remplace l'ancien segment. Sans delogo
    /// préexistant, la zone par défaut inchangée s'applique.
    pub fn apply(
        &mut self,
        fields: [&str; 4],
        current_source: Option<(u32, u32)>,
    ) -> Result<ApplyOutcome, String> {
        let source = current_source
            .filter(|s| valid_source(*s))
            .unwrap_or(self.source);
        let zone = parse_fields(fields)?;
        if zone.is_zero() {
            self.source = source;
            self.zone = zone;
            return Ok(if self.previous_any {
                ApplyOutcome {
                    vf: build_vf(&self.previous_vf, None),
                    active: false,
                    unchanged: false,
                }
            } else {
                ApplyOutcome {
                    vf: self.previous_vf.clone(),
                    active: false,
                    unchanged: true,
                }
            });
        }
        if self.previous_active && self.matches_initial(zone, self.unit, source) {
            self.edited = false;
            return Ok(ApplyOutcome {
                vf: self.previous_vf.clone(),
                active: true,
                unchanged: true,
            });
        }
        let rect = validate(zone, self.unit, source)?;
        self.source = source;
        self.zone = zone;
        Ok(ApplyOutcome {
            vf: build_vf(&self.previous_vf, rect),
            active: true,
            unchanged: false,
        })
    }

    /// Annuler (bouton ou Échap) : chaîne `vf` exacte à
    /// réécrire pour retrouver l'état d'ouverture, quoi
    /// qu'ait montré l'aperçu entre-temps. Chaîne vide =
    /// aucun filtre (l'appelant vide la chaîne libmpv).
    pub fn cancel(&self) -> String {
        self.previous_vf.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HD: (u32, u32) = (1920, 1080);

    #[test]
    fn analyse_champs_virgule_suffixes_espaces() {
        let zone = parse_fields([" 80,5 ", "5%", "15 px", "10"]).unwrap();
        assert_eq!(zone, DelogoZone { x: 80.5, y: 5.0, w: 15.0, h: 10.0 });
    }

    #[test]
    fn analyse_champs_rejette_nan_infini_negatif_texte() {
        for invalide in ["NaN", "nan", "inf", "-inf", "-1", "-0", "", "  ", "abc", "1.2.3", "1e999"] {
            let err = parse_fields([invalide, "0", "0", "0"]).unwrap_err();
            assert!(err.starts_with('X'), "{invalide:?} : {err}");
        }
        let err = parse_fields(["0", "0", "0", "x"]).unwrap_err();
        assert!(err.starts_with("Hauteur"), "{err}");
    }

    #[test]
    fn rectangle_depuis_pourcentages_et_pixels() {
        let rect = validate(DEFAULT_ZONE_PERCENT, CropUnit::Percent, HD)
            .unwrap()
            .unwrap();
        assert_eq!(rect, DelogoRect { x: 1536, y: 54, w: 288, h: 108 });
        assert_eq!(rect.filter_value(), "delogo=x=1536:y=54:w=288:h=108");
        // Pixels fractionnaires : bords vers l'extérieur,
        // la zone demandée est entièrement couverte.
        let rect = validate(
            DelogoZone { x: 100.2, y: 50.9, w: 200.1, h: 80.0 },
            CropUnit::Pixels,
            HD,
        )
        .unwrap()
        .unwrap();
        assert_eq!(rect, DelogoRect { x: 100, y: 50, w: 201, h: 81 });
    }

    #[test]
    fn zero_vaut_aucun_delogo_et_partiel_refuse() {
        assert_eq!(validate(DelogoZone::ZERO, CropUnit::Percent, HD).unwrap(), None);
        assert_eq!(validate(DelogoZone::ZERO, CropUnit::Pixels, (64, 64)).unwrap(), None);
        // Largeur ou hauteur seule à zéro : zone incomplète.
        assert!(validate(
            DelogoZone { x: 80.0, y: 5.0, w: 0.0, h: 10.0 },
            CropUnit::Percent, HD).is_err());
        assert!(validate(
            DelogoZone { x: 80.0, y: 5.0, w: 15.0, h: 0.0 },
            CropUnit::Percent, HD).is_err());
    }

    #[test]
    fn bord_d_un_pixel_exige_partout() {
        // Borne libavfilter vérifiée : x=0, y=0, bord droit
        // ou bas collé à l'image = filtre refusé par libmpv,
        // donc refusé ici avec message explicite.
        for zone in [
            DelogoZone { x: 0.0, y: 10.0, w: 10.0, h: 10.0 },
            DelogoZone { x: 10.0, y: 0.0, w: 10.0, h: 10.0 },
            DelogoZone { x: 90.0, y: 10.0, w: 10.0, h: 10.0 },
            DelogoZone { x: 10.0, y: 90.0, w: 10.0, h: 10.0 },
            // X minuscule mais arrondi à 0 px : refusé aussi.
            DelogoZone { x: 0.01, y: 5.0, w: 10.0, h: 10.0 },
        ] {
            let err = validate(zone, CropUnit::Percent, HD).unwrap_err();
            assert!(err.contains("1 px"), "{zone:?} : {err}");
        }
        // En pixels : 1 px de bord exactement, accepté,
        // jusqu'à la zone maximale intérieure.
        let rect = validate(
            DelogoZone { x: 1.0, y: 1.0, w: 1918.0, h: 1078.0 },
            CropUnit::Pixels, HD).unwrap().unwrap();
        assert_eq!(rect, DelogoRect { x: 1, y: 1, w: 1918, h: 1078 });
        // Hors image franchement.
        assert!(validate(
            DelogoZone { x: 95.0, y: 5.0, w: 10.0, h: 10.0 },
            CropUnit::Percent, HD).is_err());
        assert!(validate(
            DelogoZone { x: 1900.0, y: 5.0, w: 100.0, h: 10.0 },
            CropUnit::Pixels, HD).is_err());
    }

    #[test]
    fn nan_direct_et_source_inconnue_refuses() {
        assert!(validate(
            DelogoZone { x: f64::NAN, ..DEFAULT_ZONE_PERCENT },
            CropUnit::Percent, HD).is_err());
        assert!(validate(
            DelogoZone { w: f64::INFINITY, ..DEFAULT_ZONE_PERCENT },
            CropUnit::Percent, HD).is_err());
        // `-0.0` en direct aussi refusé, pas seulement en texte.
        assert!(validate(
            DelogoZone { x: -0.0, ..DEFAULT_ZONE_PERCENT },
            CropUnit::Percent, HD).is_err());
        assert!(validate(DEFAULT_ZONE_PERCENT, CropUnit::Percent, (0, 0)).is_err());
        // 2×2 : aucune zone avec bord possible.
        assert!(DelogoEditorSession::open("", (2, 1080)).is_none());
        assert!(DelogoEditorSession::open("", (999_999, 1080)).is_none());
        assert!(DelogoEditorSession::open("", (3, 3)).is_some());
    }

    #[test]
    fn chaine_vf_preserve_les_autres_filtres() {
        let rect = DelogoRect { x: 1536, y: 54, w: 288, h: 108 };
        // Ajout en fin, miroirs gardés dans leur ordre.
        assert_eq!(
            build_vf("hflip,vflip", Some(rect)),
            "hflip,vflip,delogo=x=1536:y=54:w=288:h=108"
        );
        assert_eq!(build_vf("", Some(rect)), "delogo=x=1536:y=54:w=288:h=108");
        // Remplacement à la même place, libellé conservé.
        assert_eq!(
            build_vf("hflip,@logo:delogo=x=1:y=1:w=10:h=10,vflip", Some(rect)),
            "hflip,@logo:delogo=x=1536:y=54:w=288:h=108,vflip"
        );
        // Retrait : seuls les autres filtres restent.
        assert_eq!(build_vf("hflip,delogo=x=1:y=1:w=10:h=10", None), "hflip");
        assert_eq!(build_vf("delogo=x=1:y=1:w=10:h=10", None), "");
        // Plusieurs delogo : un seul reste, à la première place.
        assert_eq!(
            build_vf("delogo=x=1:y=1:w=10:h=10,hflip,delogo=x=20:y=20:w=5:h=5", Some(rect)),
            "delogo=x=1536:y=54:w=288:h=108,hflip"
        );
        // Un delogo dans un lavfi n'est pas le nôtre : ni
        // coche, ni remplacement, segment recopié tel quel
        // malgré ses virgules internes.
        let lavfi = "lavfi=[delogo=x=1:y=1:w=10:h=10,scale=1280:720],hflip";
        assert!(!has_active_delogo(lavfi));
        assert_eq!(
            build_vf(lavfi, Some(rect)),
            "lavfi=[delogo=x=1:y=1:w=10:h=10,scale=1280:720],hflip,delogo=x=1536:y=54:w=288:h=108"
        );
    }

    #[test]
    fn coche_et_lecture_du_delogo_existant() {
        assert!(has_active_delogo("hflip,delogo=x=1:y=1:w=10:h=10"));
        assert!(!has_active_delogo("hflip,vflip"));
        assert!(!has_active_delogo(""));
        // Désactivé par ! : présent mais pas actif, pas coché.
        assert!(!has_active_delogo("!delogo=x=1:y=1:w=10:h=10"));
        // Paramètres nommés, positionnels, bande et show.
        assert_eq!(
            parse_delogo_rect("delogo=x=100:y=50:w=200:h=80"),
            Some(DelogoRect { x: 100, y: 50, w: 200, h: 80 })
        );
        assert_eq!(
            parse_delogo_rect("@logo:delogo=100:50:200:80:4:1"),
            Some(DelogoRect { x: 100, y: 50, w: 200, h: 80 })
        );
        assert_eq!(
            parse_delogo_rect("delogo=w=200:h=80:y=50:x=100:band=2"),
            Some(DelogoRect { x: 100, y: 50, w: 200, h: 80 })
        );
        // Illisibles : aucun rectangle, mais delogo présent.
        for vf in [
            "delogo",
            "delogo=x=100:y=50:w=200",
            "delogo=x=abc:y=50:w=200:h=80",
            "delogo=x=100:x=101:y=50:w=200:h=80",
            "delogo=x=100:y=50:w=0:h=80",
            "delogo=x=100:y=50:w=200:h=80:foo=1",
        ] {
            assert_eq!(parse_delogo_rect(vf), None, "{vf}");
            assert!(has_active_delogo(vf), "{vf}");
        }
    }

    #[test]
    fn zone_initiale_existante_ou_defaut() {
        // Existant relu en % : aucun saut à l'ouverture.
        let zone = initial_zone("delogo=x=1536:y=54:w=288:h=108", HD);
        assert_eq!(zone, DEFAULT_ZONE_PERCENT);
        // Aucun ou illisible : zone par défaut haut-droite.
        assert_eq!(initial_zone("hflip", HD), DEFAULT_ZONE_PERCENT);
        assert_eq!(initial_zone("delogo=foo", HD), DEFAULT_ZONE_PERCENT);
    }

    #[test]
    fn session_annuler_restaure_exactement_la_chaine() {
        let mut session =
            DelogoEditorSession::open("hflip,delogo=x=100:y=50:w=200:h=80,vflip", HD)
                .unwrap();
        let preview = session.preview(["80", "5", "15", "10"], None).unwrap();
        assert_eq!(preview, "hflip,delogo=x=1536:y=54:w=288:h=108,vflip");
        // Annuler/Échap : chaîne d'origine mot pour mot.
        assert_eq!(session.cancel(), "hflip,delogo=x=100:y=50:w=200:h=80,vflip");
        // Sans aucun filtre à l'origine : chaîne vide.
        let mut session = DelogoEditorSession::open("", HD).unwrap();
        session.preview(["80", "5", "15", "10"], None).unwrap();
        assert_eq!(session.cancel(), "");
        // Espaces d'origine conservés mot pour mot à l'annulation.
        let session =
            DelogoEditorSession::open("  hflip , delogo=x=1:y=1:w=10:h=10  ", HD)
                .unwrap();
        assert_eq!(session.cancel(), "  hflip , delogo=x=1:y=1:w=10:h=10  ");
    }

    #[test]
    fn session_appliquer_defaut_coche_et_preserve_miroirs() {
        // Aucun delogo, champs par défaut inchangés :
        // Appliquer applique la zone proposée.
        let mut session = DelogoEditorSession::open("hflip", HD).unwrap();
        let outcome = session.apply(["80", "5", "15", "10"], None).unwrap();
        assert_eq!(outcome.vf, "hflip,delogo=x=1536:y=54:w=288:h=108");
        assert!(outcome.active && !outcome.unchanged);
        assert!(has_active_delogo(&outcome.vf));
    }

    #[test]
    fn session_appliquer_sans_modification_garde_l_existant() {
        // Delogo existant : pas réécrit en rectangle approché,
        // même avec bande/show que l'éditeur ne gère pas.
        let vf = "delogo=x=1536:y=54:w=288:h=108:band=4:show=1";
        let mut session = DelogoEditorSession::open(vf, HD).unwrap();
        let outcome = session.apply(["80", "5", "15", "10"], None).unwrap();
        assert_eq!(outcome.vf, vf);
        assert!(outcome.active && outcome.unchanged);
        // Illisible : gardé tel quel sans modification,
        // remplacé dès qu'on modifie la zone.
        let mut session = DelogoEditorSession::open("delogo=foo", HD).unwrap();
        let outcome = session.apply(["80", "5", "15", "10"], None).unwrap();
        assert_eq!(outcome.vf, "delogo=foo");
        assert!(outcome.active && outcome.unchanged);
        let mut session = DelogoEditorSession::open("delogo=foo", HD).unwrap();
        let outcome = session.apply(["70", "5", "15", "10"], None).unwrap();
        assert_eq!(outcome.vf, "delogo=x=1344:y=54:w=288:h=108");
        assert!(!outcome.unchanged);
        // Désactivé : Appliquer l'active au lieu de le garder.
        let mut session =
            DelogoEditorSession::open("!delogo=x=1536:y=54:w=288:h=108", HD).unwrap();
        let outcome = session.apply(["80", "5", "15", "10"], None).unwrap();
        assert_eq!(outcome.vf, "delogo=x=1536:y=54:w=288:h=108");
        assert!(outcome.active && !outcome.unchanged);
    }

    #[test]
    fn session_reinitialiser_puis_appliquer_ou_annuler() {
        let mut session =
            DelogoEditorSession::open("hflip,delogo=x=100:y=50:w=200:h=80", HD).unwrap();
        // Aperçu reset : delogo retiré, miroir gardé.
        assert_eq!(session.reset(), "hflip");
        let outcome = session.apply(["0", "0", "0", "0"], None).unwrap();
        assert_eq!(outcome.vf, "hflip");
        assert!(!outcome.active && !outcome.unchanged);
        // Reset puis Annuler : l'ancien delogo revient.
        let mut session =
            DelogoEditorSession::open("hflip,delogo=x=100:y=50:w=200:h=80", HD).unwrap();
        session.reset();
        assert_eq!(session.cancel(), "hflip,delogo=x=100:y=50:w=200:h=80");
        // Zéro manuel sans delogo préexistant : inchangé.
        let mut session = DelogoEditorSession::open("hflip", HD).unwrap();
        let outcome = session.apply(["0", "0", "0", "0"], None).unwrap();
        assert_eq!(outcome.vf, "hflip");
        assert!(!outcome.active && outcome.unchanged);
    }

    #[test]
    fn session_apercu_invalide_garde_le_dernier_valide() {
        let mut session = DelogoEditorSession::open("", HD).unwrap();
        session.preview(["80", "5", "15", "10"], None).unwrap();
        let valid_zone = session.zone();
        assert!(session.preview(["", "5", "15", "10"], None).is_err());
        assert_eq!(session.zone(), valid_zone);
        // Zone au bord : erreur, rien à écrire.
        assert!(session.preview(["0", "5", "15", "10"], None).is_err());
        assert_eq!(session.zone(), valid_zone);
        // Appliquer sur champs invalides refuse aussi.
        assert!(session.apply(["NaN", "5", "15", "10"], None).is_err());
        assert_eq!(session.cancel(), "");
    }

    #[test]
    fn conversion_unites_par_les_bords() {
        let pixels = convert(DEFAULT_ZONE_PERCENT, CropUnit::Percent, CropUnit::Pixels, HD);
        assert_eq!(pixels, DelogoZone { x: 1536.0, y: 54.0, w: 288.0, h: 108.0 });
        let back = convert(pixels, CropUnit::Pixels, CropUnit::Percent, HD);
        assert_eq!(back, DEFAULT_ZONE_PERCENT);
        // % impairs : début vers le bas, fin vers le haut,
        // le rectangle converti couvre celui des %.
        let pixels = convert(
            DelogoZone { x: 10.0, y: 10.0, w: 10.0, h: 10.0 },
            CropUnit::Percent, CropUnit::Pixels, (1366, 768));
        assert_eq!(pixels, DelogoZone { x: 136.0, y: 76.0, w: 138.0, h: 78.0 });
        // Format français, zéros retirés.
        assert_eq!(
            format_fields(DEFAULT_ZONE_PERCENT, CropUnit::Percent),
            ["80", "5", "15", "10"]
        );
    }

    #[test]
    fn session_bascule_unite_sans_apercu_surprise() {
        // Aucun delogo : basculer en px sur la zone par
        // défaut n'écrit aucun aperçu, Appliquer l'applique.
        let mut session = DelogoEditorSession::open("hflip", HD).unwrap();
        let (fields, vf) = session
            .switch_unit(["80", "5", "15", "10"], CropUnit::Pixels, None)
            .unwrap();
        assert_eq!(fields, ["1536", "54", "288", "108"]);
        assert_eq!(vf, "hflip");
        assert!(!session.edited());
        let outcome = session.apply(["1536", "54", "288", "108"], None).unwrap();
        assert_eq!(outcome.vf, "hflip,delogo=x=1536:y=54:w=288:h=108");
        assert!(outcome.active && !outcome.unchanged);
        // Zone modifiée puis bascule : aperçu converti gardé.
        let mut session = DelogoEditorSession::open("", HD).unwrap();
        session.preview(["70", "5", "15", "10"], None).unwrap();
        let (fields, vf) = session
            .switch_unit(["70", "5", "15", "10"], CropUnit::Pixels, None)
            .unwrap();
        assert_eq!(fields, ["1344", "54", "288", "108"]);
        assert_eq!(vf, "delogo=x=1344:y=54:w=288:h=108");
        assert!(session.edited());
        // Champs invalides : pas de bascule.
        let mut session = DelogoEditorSession::open("", HD).unwrap();
        assert!(session
            .switch_unit(["abc", "5", "15", "10"], CropUnit::Pixels, None)
            .is_err());
        assert_eq!(session.unit(), CropUnit::Percent);
    }

    #[test]
    fn session_retour_valeurs_initiales_restaure_l_origine() {
        // Delogo existant : retaper les mêmes valeurs
        // restaure la chaîne exacte, plus de modification.
        let vf = "delogo=x=1536:y=54:w=288:h=108:band=4";
        let mut session = DelogoEditorSession::open(vf, HD).unwrap();
        session.preview(["70", "5", "15", "10"], None).unwrap();
        assert_eq!(session.preview(["80", "5", "15", "10"], None).unwrap(), vf);
        assert!(!session.edited());
        // Sans delogo : revenir au défaut montre l'aperçu
        // en attente d'Appliquer, pas l'absence de filtre.
        let mut session = DelogoEditorSession::open("", HD).unwrap();
        session.preview(["70", "5", "15", "10"], None).unwrap();
        assert_eq!(
            session.preview(["80", "5", "15", "10"], None).unwrap(),
            "delogo=x=1536:y=54:w=288:h=108"
        );
        assert!(session.edited());
    }

    #[test]
    fn bascule_unite_delogo_existant_sans_decalage() {
        // % affichés tronqués (100/1920 = 5,208… -> 5,2) :
        // basculer en px seule garde la chaîne exacte, et
        // Appliquer les px affichés ne réécrit rien.
        let vf = "delogo=x=100:y=50:w=200:h=80";
        let mut session = DelogoEditorSession::open(vf, HD).unwrap();
        let fields = format_fields(session.zone(), CropUnit::Percent);
        assert_eq!(fields, ["5,2", "4,62", "10,41", "7,4"]);
        let (px_fields, preview) = session
            .switch_unit(
                [&fields[0], &fields[1], &fields[2], &fields[3]],
                CropUnit::Pixels,
                None,
            )
            .unwrap();
        assert_eq!(preview, vf);
        assert!(!session.edited());
        let outcome = session
            .apply(
                [&px_fields[0], &px_fields[1], &px_fields[2], &px_fields[3]],
                None,
            )
            .unwrap();
        assert_eq!(outcome.vf, vf);
        assert!(outcome.unchanged);
        // Libellé + désactivation après libellé, quoting %n%.
        assert!(!has_active_delogo("@logo:!delogo=x=1:y=1:w=10:h=10"));
        assert_eq!(
            build_vf("@logo:!delogo=x=1:y=1:w=10:h=10", Some(DelogoRect {
                x: 1536, y: 54, w: 288, h: 108,
            })),
            "@logo:delogo=x=1536:y=54:w=288:h=108"
        );
        let quoted = "lavfi=%13%scale=640:480,hflip";
        assert_eq!(split_vf_filters(quoted), ["lavfi=%13%scale=640:480", "hflip"]);
    }

    #[test]
    fn session_fichier_change_pendant_edition() {
        // Les % se réinterprètent sur la nouvelle image.
        let mut session = DelogoEditorSession::open("", HD).unwrap();
        let vf = session
            .preview(["80", "5", "15", "10"], Some((1280, 720)))
            .unwrap();
        assert_eq!(vf, "delogo=x=1024:y=36:w=192:h=72");
        assert_eq!(session.source(), (1280, 720));
        // Des px valides en HD peuvent sortir d'une petite
        // image : refusés, pas de filtre cassé envoyé.
        let mut session = DelogoEditorSession::open("", HD).unwrap();
        session
            .switch_unit(["80", "5", "15", "10"], CropUnit::Pixels, None)
            .unwrap();
        assert!(session
            .preview(["1536", "54", "288", "108"], Some((1280, 720)))
            .is_err());
        // Mêmes % qu'à l'ouverture mais autre fichier : pas
        // « sans modification », le rectangle est recalculé.
        let mut session =
            DelogoEditorSession::open("delogo=x=1536:y=54:w=288:h=108", HD).unwrap();
        let vf = session
            .preview(["80", "5", "15", "10"], Some((1280, 720)))
            .unwrap();
        assert_eq!(vf, "delogo=x=1024:y=36:w=192:h=72");
        assert!(session.edited());
    }
}
