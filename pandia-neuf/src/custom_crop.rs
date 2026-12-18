//! Rognage personnalisé (Vidéo ▸ Rognage ▸ Personnalisé…),
//! modèle pur et testable, façon IINA : quatre marges
//! (gauche/droite/haut/bas) en % de l'image source ou en
//! pixels depuis chaque bord, aperçu en direct, Annuler qui
//! restaure exactement l'état précédent, Appliquer qui garde,
//! Réinitialiser qui remet les marges à zéro.
//!
//! Branchement libmpv : la même propriété `video-crop` que les
//! rognages par ratio existants (`16:9`, `4:3`…), sous sa
//! forme rectangle `WxH+X+Y` documentée par mpv. Conséquences
//! voulues : un rognage personnalisé remplace un rognage ratio
//! (et inversement, même propriété), « Aucun » vaut `no`, et
//! les miroirs horizontal/vertical (`vf toggle hflip/vflip`)
//! ne sont jamais touchés par ce module ni par l'éditeur.
//!
//! Aucune image vide : il doit rester au moins
//! [`MIN_REMAINING_PX`] pixels de large et de haut (ou toute
//! l'image si elle est plus petite, auquel cas seul le zéro
//! passe). NaN, infini, négatif et texte non numérique sont
//! rejetés à l'analyse des champs. Le rectangle envoyé à
//! libmpv est arrondi à des coordonnées paires (sous-
//! échantillonnage chromatique), toujours en rognant moins ou
//! autant que demandé, jamais plus.

/// Largeur/hauteur minimale restante après rognage.
pub const MIN_REMAINING_PX: u32 = 16;
/// Dimension source maximale acceptée (garde anti-aberration,
/// comme le plafond du verrou d'aspect).
pub const MAX_SOURCE_DIM: u32 = 65_536;

/// Unité des quatre marges de l'éditeur.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CropUnit {
    /// Pourcentage de la dimension correspondante
    /// (gauche/droite : largeur, haut/bas : hauteur).
    #[default]
    Percent,
    /// Pixels depuis chaque bord de l'image source.
    Pixels,
}

impl CropUnit {
    pub fn is_pixels(self) -> bool {
        self == CropUnit::Pixels
    }
    pub fn from_is_pixels(is_pixels: bool) -> Self {
        if is_pixels {
            CropUnit::Pixels
        } else {
            CropUnit::Percent
        }
    }
}

/// Marges rognées depuis chaque bord, dans l'unité courante.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CropInsets {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

impl CropInsets {
    pub const ZERO: CropInsets = CropInsets {
        left: 0.0,
        right: 0.0,
        top: 0.0,
        bottom: 0.0,
    };

    pub fn is_zero(self) -> bool {
        self.left == 0.0 && self.right == 0.0 && self.top == 0.0 && self.bottom == 0.0
    }

    /// Ordre des champs de l'éditeur : gauche, droite, haut, bas.
    pub fn as_array(self) -> [f64; 4] {
        [self.left, self.right, self.top, self.bottom]
    }

    pub fn from_array(values: [f64; 4]) -> Self {
        Self {
            left: values[0],
            right: values[1],
            top: values[2],
            bottom: values[3],
        }
    }
}

/// Rectangle visible envoyé à libmpv (`video-crop=WxH+X+Y`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl CropRect {
    pub fn mpv_value(self) -> String {
        format!("{}x{}+{}+{}", self.w, self.h, self.x, self.y)
    }
}

/// Ce que vaut la propriété `video-crop` actuelle de libmpv.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VideoCropClass {
    /// Aucun rognage (`no`, vide ou propriété absente).
    None,
    /// Rognage par ratio (`16:9`…), ratio largeur/hauteur.
    Ratio(f64),
    /// Rognage personnalisé rectangle (`1920x800+0+140`).
    Custom(CropRect),
    /// Valeur non vide inconnue : un rognage existe, mais ni
    /// ratio ni rectangle lisibles. L'éditeur part de zéro et
    /// Annuler/Appliquer sans modification la restaurent
    /// exactement, jamais écrasée en silence.
    Other,
}

/// Classe une valeur brute de `video-crop`.
pub fn classify_video_crop(raw: Option<&str>) -> VideoCropClass {
    let Some(raw) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return VideoCropClass::None;
    };
    if raw == "no" {
        return VideoCropClass::None;
    }
    if let Some(rect) = parse_rect(raw) {
        return VideoCropClass::Custom(rect);
    }
    if let Some((a, b)) = raw.split_once(':') {
        if let (Ok(a), Ok(b)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
            if a.is_finite() && b.is_finite() && a > 0.0 && b > 0.0 {
                return VideoCropClass::Ratio(a / b);
            }
        }
    }
    VideoCropClass::Other
}

/// Analyse stricte `WxH+X+Y` (entiers positifs, rien d'autre).
fn parse_rect(raw: &str) -> Option<CropRect> {
    let (size, pos) = raw.split_once('+')?;
    let (w, h) = size.split_once('x')?;
    let (x, y) = pos.split_once('+')?;
    let parse = |v: &str| -> Option<u32> {
        if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        v.parse().ok()
    };
    let rect = CropRect {
        x: parse(x)?,
        y: parse(y)?,
        w: parse(w)?,
        h: parse(h)?,
    };
    if rect.w < 2
        || rect.h < 2
        || rect.w > MAX_SOURCE_DIM
        || rect.h > MAX_SOURCE_DIM
        || rect.x > MAX_SOURCE_DIM
        || rect.y > MAX_SOURCE_DIM
    {
        return None;
    }
    Some(rect)
}

/// Valeur à réécrire dans `video-crop` pour restaurer
/// exactement l'état capturé à l'ouverture de l'éditeur :
/// la chaîne d'origine telle quelle (ratio, rectangle ou
/// valeur inconnue), `no` si aucun rognage.
pub fn restore_value(previous_raw: &str) -> String {
    let raw = previous_raw.trim();
    if raw.is_empty() {
        "no".to_string()
    } else {
        raw.to_string()
    }
}

fn valid_source(source: (u32, u32)) -> bool {
    source.0 >= 2
        && source.1 >= 2
        && source.0 <= MAX_SOURCE_DIM
        && source.1 <= MAX_SOURCE_DIM
}

/// Marges initiales de l'éditeur, en %, déduites du rognage
/// courant pour que l'image ne saute pas à l'ouverture :
/// rectangle personnalisé relu tel quel, ratio converti en
/// marges centrées équivalentes, aucun/inconnu = zéro (et
/// l'aperçu n'est appliqué qu'à la première modification,
/// donc même le cas inconnu ne change rien à l'ouverture).
pub fn initial_insets(previous_raw: &str, source: (u32, u32)) -> CropInsets {
    if !valid_source(source) {
        return CropInsets::ZERO;
    }
    let (sw, sh) = (source.0 as f64, source.1 as f64);
    match classify_video_crop(Some(previous_raw)) {
        VideoCropClass::Custom(rect) => {
            let x = (rect.x as f64).min(sw);
            let y = (rect.y as f64).min(sh);
            let right_edge = ((rect.x + rect.w) as f64).min(sw).max(x);
            let bottom_edge = ((rect.y + rect.h) as f64).min(sh).max(y);
            CropInsets {
                left: x / sw * 100.0,
                right: (sw - right_edge) / sw * 100.0,
                top: y / sh * 100.0,
                bottom: (sh - bottom_edge) / sh * 100.0,
            }
        }
        VideoCropClass::Ratio(ratio) if ratio.is_finite() && ratio > 0.0 => {
            // Rectangle centré du ratio demandé dans la source.
            let (w, h) = if sw / sh > ratio {
                (sh * ratio, sh)
            } else {
                (sw, sw / ratio)
            };
            CropInsets {
                left: (sw - w) / 2.0 / sw * 100.0,
                right: (sw - w) / 2.0 / sw * 100.0,
                top: (sh - h) / 2.0 / sh * 100.0,
                bottom: (sh - h) / 2.0 / sh * 100.0,
            }
        }
        _ => CropInsets::ZERO,
    }
}

const FIELD_NAMES: [&str; 4] = ["Gauche", "Droite", "Haut", "Bas"];

/// Analyse les quatre champs texte. Virgule décimale et
/// suffixes `%`/`px` acceptés ; vide, NaN, infini, négatif
/// (même `-0`) et texte non numérique rejetés, avec le nom
/// du champ fautif dans le message.
pub fn parse_fields(fields: [&str; 4]) -> Result<CropInsets, String> {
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
    Ok(CropInsets::from_array(values))
}

pub(crate) fn parse_field(text: &str) -> Option<f64> {
    let mut text = text.trim();
    if let Some(stripped) = text.strip_suffix('%') {
        text = stripped.trim();
    } else if text.len() >= 2 && text[text.len() - 2..].eq_ignore_ascii_case("px") {
        text = text[..text.len() - 2].trim();
    }
    if text.is_empty() || text.starts_with('-') {
        return None;
    }
    let value: f64 = text.replace(',', ".").parse().ok()?;
    // Rust accepte « NaN » et « inf » : refusés explicitement,
    // comme toute valeur aberrante hors de portée des bornes.
    if !value.is_finite() || value < 0.0 || value > 100_000.0 {
        return None;
    }
    Some(value)
}

/// Valide des marges contre la taille source et produit le
/// rectangle libmpv, ou `None` si toutes les marges sont à
/// zéro (aucun rognage). Jamais d'image vide : le reste
/// visible garde au moins [`MIN_REMAINING_PX`] dans chaque
/// dimension. Coordonnées arrondies paires vers l'intérieur
/// du rognage demandé (on rogne moins, jamais plus).
pub fn validate(
    insets: CropInsets,
    unit: CropUnit,
    source: (u32, u32),
) -> Result<Option<CropRect>, String> {
    if !valid_source(source) {
        return Err("Dimensions de la vidéo inconnues pour le moment".to_string());
    }
    for (i, v) in insets.as_array().into_iter().enumerate() {
        if !v.is_finite() || v < 0.0 {
            return Err(format!(
                "{} : marge invalide (nombre ≥ 0 attendu, NaN refusé)",
                FIELD_NAMES[i]
            ));
        }
    }
    if insets.is_zero() {
        return Ok(None);
    }
    let (sw, sh) = (source.0 as f64, source.1 as f64);
    let px = match unit {
        CropUnit::Pixels => insets,
        CropUnit::Percent => CropInsets {
            left: insets.left / 100.0 * sw,
            right: insets.right / 100.0 * sw,
            top: insets.top / 100.0 * sh,
            bottom: insets.bottom / 100.0 * sh,
        },
    };
    let min_w = MIN_REMAINING_PX.min(source.0) as f64;
    let min_h = MIN_REMAINING_PX.min(source.1) as f64;
    if px.left + px.right > sw - min_w {
        return Err(format!(
            "Gauche + Droite laisse moins de {} px de large : image vide ou presque refusée",
            min_w as u32
        ));
    }
    if px.top + px.bottom > sh - min_h {
        return Err(format!(
            "Haut + Bas laisse moins de {} px de haut : image vide ou presque refusée",
            min_h as u32
        ));
    }
    // Bords pairs sans jamais rogner plus que demandé :
    // début arrondi vers le bas, taille paire arrondie vers
    // le haut quand la source le permet (le pixel gagné est
    // repris sur la marge opposée). Au bord d'une source
    // impaire, impossible d'avoir taille paire ET marges
    // exactes : on garde la taille impaire plutôt que de
    // rogner 1 px de plus que demandé.
    let x = (px.left.floor() as u32) & !1;
    let y = (px.top.floor() as u32) & !1;
    let right_edge = (sw - px.right).ceil() as u32;
    let bottom_edge = (sh - px.bottom).ceil() as u32;
    let even_up = |raw: u32, start: u32, dim: u32| -> u32 {
        if raw % 2 == 1 && start + raw + 1 <= dim {
            raw + 1
        } else {
            raw
        }
    };
    let w = even_up(right_edge.saturating_sub(x), x, source.0);
    let h = even_up(bottom_edge.saturating_sub(y), y, source.1);
    if w < 2 || h < 2 || x + w > source.0 || y + h > source.1 {
        return Err("Zone restante trop petite : rognage refusé".to_string());
    }
    Ok(Some(CropRect { x, y, w, h }))
}

/// Convertit les marges d'une unité à l'autre. Arrondis
/// toujours vers le bas (px entier, % au centième) : la
/// conversion ne rogne jamais plus que la valeur d'origine,
/// donc un état valide reste valide après bascule d'unité.
pub fn convert(
    insets: CropInsets,
    from: CropUnit,
    to: CropUnit,
    source: (u32, u32),
) -> CropInsets {
    if from == to || !valid_source(source) {
        return insets;
    }
    let (sw, sh) = (source.0 as f64, source.1 as f64);
    let dims = [sw, sw, sh, sh];
    let mut out = [0.0; 4];
    for (i, value) in insets.as_array().into_iter().enumerate() {
        out[i] = match (from, to) {
            (CropUnit::Percent, CropUnit::Pixels) => (value / 100.0 * dims[i]).floor(),
            (CropUnit::Pixels, CropUnit::Percent) => {
                (value / dims[i] * 100.0 * 100.0).floor() / 100.0
            }
            _ => value,
        };
    }
    CropInsets::from_array(out)
}

/// Formate une marge pour son champ texte (virgule décimale,
/// zéros inutiles retirés, jamais plus que la valeur réelle).
pub fn format_value(value: f64, unit: CropUnit) -> String {
    if !value.is_finite() || value <= 0.0 {
        return "0".to_string();
    }
    let truncated = match unit {
        CropUnit::Percent => (value * 100.0).floor() / 100.0,
        CropUnit::Pixels => value.floor(),
    };
    let mut text = format!("{truncated:.2}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text.replace('.', ",")
}

pub fn format_fields(insets: CropInsets, unit: CropUnit) -> [String; 4] {
    insets.as_array().map(|v| format_value(v, unit))
}

/// Champ suivant au clavier (Tab / Maj+Tab), cycle sur les
/// quatre champs. Entrée applique et Échap annule depuis
/// n'importe quel champ : pas besoin de focaliser les boutons.
pub fn next_focus(current: i32, shift: bool) -> i32 {
    let current = current.clamp(0, 3);
    if shift {
        (current + 3) % 4
    } else {
        (current + 1) % 4
    }
}

/// Résultat d'Appliquer : valeur `video-crop` à écrire,
/// coche Personnalisé ou non, et si rien n'a changé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplyOutcome {
    pub value: String,
    pub custom: bool,
    pub unchanged: bool,
}

/// Session d'édition ouverte depuis le menu. Capture l'état
/// `video-crop` exact à l'ouverture ; l'aperçu n'écrit dans
/// libmpv qu'après une première modification valide, Annuler
/// restaure la chaîne capturée telle quelle (ratio,
/// rectangle ou valeur inconnue), Appliquer sans modification
/// garde l'état d'origine au lieu de le réécrire en rectangle
/// approché.
#[derive(Clone, Debug, PartialEq)]
pub struct CropEditorSession {
    previous_raw: String,
    source: (u32, u32),
    unit: CropUnit,
    insets: CropInsets,
    /// Marges d'ouverture en % : revenir exactement à ces
    /// valeurs (retaper, basculer d'unité) n'est pas une
    /// modification, l'état d'origine exact est gardé.
    initial: CropInsets,
    /// Dimensions à l'ouverture : si le fichier change, les
    /// mêmes % ne sont plus « sans modification », ils se
    /// réinterprètent sur la nouvelle image.
    initial_source: (u32, u32),
    edited: bool,
    /// Réinitialiser explicite : même si les champs reviennent
    /// à zéro comme à l'ouverture, Appliquer retire vraiment
    /// le rognage au lieu de restaurer l'origine.
    explicit_reset: bool,
}

impl CropEditorSession {
    /// Ouvre l'éditeur ; `None` si les dimensions source sont
    /// inconnues ou aberrantes (pas d'éditeur à l'aveugle).
    pub fn open(previous_raw: &str, source: (u32, u32)) -> Option<Self> {
        if !valid_source(source) {
            return None;
        }
        let initial = initial_insets(previous_raw, source);
        Some(Self {
            previous_raw: previous_raw.trim().to_string(),
            source,
            unit: CropUnit::Percent,
            insets: initial,
            initial,
            initial_source: source,
            edited: false,
            explicit_reset: false,
        })
    }

    pub fn source(&self) -> (u32, u32) {
        self.source
    }

    pub fn unit(&self) -> CropUnit {
        self.unit
    }

    pub fn insets(&self) -> CropInsets {
        self.insets
    }

    pub fn edited(&self) -> bool {
        self.edited
    }

    /// Les marges sont-elles exactement celles d'ouverture,
    /// dans l'unité courante (troncatures d'affichage et de
    /// conversion comprises) ? Alors rien n'a changé : on
    /// garde/restaure la chaîne d'origine exacte au lieu
    /// d'écrire un rectangle approché.
    fn matches_initial(&self, insets: CropInsets, unit: CropUnit, source: (u32, u32)) -> bool {
        if self.explicit_reset || source != self.initial_source {
            return false;
        }
        let expected = match unit {
            CropUnit::Percent => CropInsets::from_array(
                self.initial.as_array().map(|v| (v * 100.0).floor() / 100.0),
            ),
            CropUnit::Pixels => convert(self.initial, CropUnit::Percent, CropUnit::Pixels, source),
        };
        insets
            .as_array()
            .into_iter()
            .zip(expected.as_array())
            .all(|(a, b)| (a - b).abs() < 1e-9)
    }

    /// Aperçu en direct : analyse + valide les champs contre
    /// les dimensions courantes (le fichier a pu changer
    /// pendant l'édition : les % se réinterprètent, les px
    /// sont revalidés) et rend la valeur `video-crop` à
    /// écrire. En cas d'erreur, rien n'est à écrire : le
    /// dernier aperçu valide reste à l'écran, mais la session
    /// est marquée modifiée pour qu'Appliquer refuse aussi
    /// au lieu de fermer en silence sur des champs invalides.
    pub fn preview(
        &mut self,
        fields: [&str; 4],
        current_source: Option<(u32, u32)>,
    ) -> Result<String, String> {
        let source = current_source.filter(|s| valid_source(*s)).unwrap_or(self.source);
        let insets = match parse_fields(fields) {
            Ok(insets) => insets,
            Err(e) => {
                self.edited = true;
                return Err(e);
            }
        };
        match validate(insets, self.unit, source) {
            Ok(rect) => {
                self.source = source;
                self.insets = insets;
                if !insets.is_zero() {
                    // L'utilisateur a repris la main après un
                    // reset : revenir ensuite aux valeurs
                    // d'ouverture redevient « sans modification ».
                    self.explicit_reset = false;
                }
                if self.matches_initial(insets, self.unit, source) {
                    // Revenu aux valeurs d'ouverture : aperçu
                    // = état d'origine exact, plus de modif.
                    self.edited = false;
                    return Ok(restore_value(&self.previous_raw));
                }
                self.edited = true;
                Ok(rect.map(|r| r.mpv_value()).unwrap_or_else(|| "no".to_string()))
            }
            Err(e) => {
                self.edited = true;
                Err(e)
            }
        }
    }

    /// Réinitialiser : marges à zéro, aperçu sans rognage.
    /// Annuler après un reset restaure toujours l'état
    /// d'ouverture ; Appliquer après un reset retire le
    /// rognage (coche Aucun).
    pub fn reset(&mut self) -> String {
        self.insets = CropInsets::ZERO;
        self.edited = true;
        self.explicit_reset = true;
        "no".to_string()
    }

    /// Bascule % ↔ px : convertit les champs courants et rend
    /// les nouveaux textes + la valeur d'aperçu (même image,
    /// aux arrondis vers le bas près). Champs invalides =
    /// erreur et unité inchangée. La bascule seule ne compte
    /// pas comme modification : Appliquer juste après garde
    /// l'état d'origine exact.
    pub fn switch_unit(
        &mut self,
        fields: [&str; 4],
        to: CropUnit,
        current_source: Option<(u32, u32)>,
    ) -> Result<([String; 4], String), String> {
        let source = current_source.filter(|s| valid_source(*s)).unwrap_or(self.source);
        let insets = parse_fields(fields)?;
        let converted = convert(insets, self.unit, to, source);
        let rect = validate(converted, to, source)?;
        if !converted.is_zero() {
            self.explicit_reset = false;
        }
        self.source = source;
        self.unit = to;
        self.insets = converted;
        // Bascule seule sur les valeurs d'ouverture : aucun
        // aperçu rectangle approché écrit, l'origine exacte
        // (ratio ou valeur inconnue) reste à l'écran.
        let value = if self.matches_initial(converted, to, source) {
            self.edited = false;
            restore_value(&self.previous_raw)
        } else {
            // Conversion qui s'écarte de l'origine (arrondis
            // d'aller-retour) : c'est une vraie modification,
            // Appliquer ne doit pas l'ignorer.
            self.edited = true;
            rect.map(|r| r.mpv_value()).unwrap_or_else(|| "no".to_string())
        };
        Ok((format_fields(converted, to), value))
    }

    /// Appliquer : sans modification, garde l'état d'origine
    /// exact ; sinon revalide les champs (invalides = erreur,
    /// l'éditeur reste ouvert) et rend la valeur à écrire.
    pub fn apply(
        &mut self,
        fields: [&str; 4],
        current_source: Option<(u32, u32)>,
    ) -> Result<ApplyOutcome, String> {
        // Les champs font foi, pas le seul drapeau edited :
        // une bascule d'unité ou un Appliquer direct sans
        // aperçu préalable ne doit jamais perdre une valeur
        // différente de l'ouverture.
        let source = current_source.filter(|s| valid_source(*s)).unwrap_or(self.source);
        let insets = parse_fields(fields)?;
        if !insets.is_zero() {
            self.explicit_reset = false;
        }
        if self.matches_initial(insets, self.unit, source) {
            // Modifié puis revenu aux valeurs d'ouverture :
            // comme sans modification, origine exacte gardée.
            self.edited = false;
            let custom = matches!(
                classify_video_crop(Some(&self.previous_raw)),
                VideoCropClass::Custom(_) | VideoCropClass::Other
            );
            return Ok(ApplyOutcome {
                value: restore_value(&self.previous_raw),
                custom,
                unchanged: true,
            });
        }
        let rect = validate(insets, self.unit, source)?;
        self.source = source;
        self.insets = insets;
        Ok(ApplyOutcome {
            custom: rect.is_some(),
            value: rect.map(|r| r.mpv_value()).unwrap_or_else(|| "no".to_string()),
            unchanged: false,
        })
    }

    /// Annuler (bouton ou Échap) : valeur exacte à réécrire
    /// pour retrouver l'état d'ouverture, quoi qu'ait montré
    /// l'aperçu entre-temps.
    pub fn cancel(&self) -> String {
        restore_value(&self.previous_raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HD: (u32, u32) = (1920, 1080);

    #[test]
    fn analyse_champs_virgule_suffixes_espaces() {
        let insets = parse_fields([" 10,5 ", "10%", "5 px", "0"]).unwrap();
        assert_eq!(insets, CropInsets { left: 10.5, right: 10.0, top: 5.0, bottom: 0.0 });
    }

    #[test]
    fn analyse_champs_rejette_nan_infini_negatif_texte() {
        for invalide in ["NaN", "nan", "inf", "-inf", "-1", "-0", "", "  ", "abc", "1.2.3", "1e999"] {
            let err = parse_fields([invalide, "0", "0", "0"]).unwrap_err();
            assert!(err.starts_with("Gauche"), "{invalide:?} : {err}");
        }
        // Le champ fautif est nommé.
        let err = parse_fields(["0", "0", "0", "x"]).unwrap_err();
        assert!(err.starts_with("Bas"), "{err}");
    }

    #[test]
    fn rectangle_depuis_pourcentages() {
        let rect = validate(
            CropInsets { left: 10.0, right: 10.0, top: 10.0, bottom: 10.0 },
            CropUnit::Percent,
            HD,
        )
        .unwrap()
        .unwrap();
        assert_eq!(rect, CropRect { x: 192, y: 108, w: 1536, h: 864 });
        assert_eq!(rect.mpv_value(), "1536x864+192+108");
    }

    #[test]
    fn rectangle_depuis_pixels_et_arrondi_pair() {
        let rect = validate(
            CropInsets { left: 100.0, right: 100.0, top: 50.0, bottom: 50.0 },
            CropUnit::Pixels,
            HD,
        )
        .unwrap()
        .unwrap();
        assert_eq!(rect, CropRect { x: 100, y: 50, w: 1720, h: 980 });
        // Marges impaires : coordonnées paires, jamais plus
        // rogné que demandé (101 -> 100 à gauche).
        let rect = validate(
            CropInsets { left: 101.0, right: 101.0, top: 51.0, bottom: 51.0 },
            CropUnit::Pixels,
            HD,
        )
        .unwrap()
        .unwrap();
        assert_eq!(rect.x % 2, 0);
        assert_eq!(rect.y % 2, 0);
        assert_eq!(rect.w % 2, 0);
        assert_eq!(rect.h % 2, 0);
        assert!(rect.x <= 101 && rect.x + rect.w >= 1920 - 101);
    }

    #[test]
    fn zero_vaut_aucun_rognage() {
        assert_eq!(validate(CropInsets::ZERO, CropUnit::Percent, HD).unwrap(), None);
        assert_eq!(validate(CropInsets::ZERO, CropUnit::Pixels, (64, 64)).unwrap(), None);
    }

    #[test]
    fn image_vide_ou_presque_refusee() {
        // 50 + 50 % : rien ne reste.
        assert!(validate(
            CropInsets { left: 50.0, right: 50.0, top: 0.0, bottom: 0.0 },
            CropUnit::Percent, HD).is_err());
        // Reste 0,2 % de 1920 = 3,84 px < 16 : refusé aussi.
        assert!(validate(
            CropInsets { left: 49.9, right: 49.9, top: 0.0, bottom: 0.0 },
            CropUnit::Percent, HD).is_err());
        // Exactement 16 px restants : accepté, jamais vide.
        let rect = validate(
            CropInsets { left: 952.0, right: 952.0, top: 532.0, bottom: 532.0 },
            CropUnit::Pixels, HD).unwrap().unwrap();
        assert_eq!((rect.w, rect.h), (16, 16));
        // Haut + Bas pareil, et une marge seule démesurée.
        assert!(validate(
            CropInsets { left: 0.0, right: 0.0, top: 60.0, bottom: 40.0 },
            CropUnit::Percent, HD).is_err());
        assert!(validate(
            CropInsets { left: 5000.0, right: 0.0, top: 0.0, bottom: 0.0 },
            CropUnit::Pixels, HD).is_err());
    }

    #[test]
    fn nan_direct_et_source_inconnue_refuses() {
        assert!(validate(
            CropInsets { left: f64::NAN, ..CropInsets::ZERO },
            CropUnit::Percent, HD).is_err());
        assert!(validate(
            CropInsets { left: f64::INFINITY, ..CropInsets::ZERO },
            CropUnit::Percent, HD).is_err());
        assert!(validate(CropInsets::ZERO, CropUnit::Percent, (0, 0)).is_err());
        assert!(CropEditorSession::open("no", (0, 1080)).is_none());
        assert!(CropEditorSession::open("no", (999_999, 1080)).is_none());
    }

    #[test]
    fn classement_et_restauration_exacte() {
        assert_eq!(classify_video_crop(None), VideoCropClass::None);
        assert_eq!(classify_video_crop(Some("")), VideoCropClass::None);
        assert_eq!(classify_video_crop(Some("no")), VideoCropClass::None);
        assert_eq!(classify_video_crop(Some("16:9")), VideoCropClass::Ratio(16.0 / 9.0));
        assert_eq!(
            classify_video_crop(Some("1536x864+192+108")),
            VideoCropClass::Custom(CropRect { x: 192, y: 108, w: 1536, h: 864 })
        );
        assert_eq!(classify_video_crop(Some("nimporte")), VideoCropClass::Other);
        assert_eq!(classify_video_crop(Some("0x0+0+0")), VideoCropClass::Other);
        // Restauration : chaîne d'origine telle quelle.
        assert_eq!(restore_value("16:9"), "16:9");
        assert_eq!(restore_value("1536x864+192+108"), "1536x864+192+108");
        assert_eq!(restore_value(""), "no");
        assert_eq!(restore_value("no"), "no");
    }

    #[test]
    fn marges_initiales_rectangle_ratio_aucun() {
        // Rectangle existant relu en %.
        let insets = initial_insets("1536x864+192+108", HD);
        assert_eq!(insets, CropInsets { left: 10.0, right: 10.0, top: 10.0, bottom: 10.0 });
        // Ratio 4:3 sur 16:9 : marges latérales centrées
        // (largeur visible 1440, 240 px de chaque côté = 12,5 %).
        let insets = initial_insets("4:3", HD);
        assert_eq!(insets.left, 12.5);
        assert_eq!(insets.right, 12.5);
        assert_eq!(insets.top, 0.0);
        assert_eq!(insets.bottom, 0.0);
        // Ratio 2.39:1 : marges haut/bas centrées.
        let insets = initial_insets("2.39:1", HD);
        assert_eq!(insets.left, 0.0);
        assert!(insets.top > 0.0 && (insets.top - insets.bottom).abs() < 1e-9);
        // Aucun / inconnu : zéro, sans toucher à l'image.
        assert_eq!(initial_insets("no", HD), CropInsets::ZERO);
        assert_eq!(initial_insets("inconnu", HD), CropInsets::ZERO);
    }

    #[test]
    fn session_annuler_restaure_exactement_le_ratio() {
        let mut session = CropEditorSession::open("16:9", HD).unwrap();
        // Aperçu personnalisé : remplace le ratio (même
        // propriété video-crop), les miroirs vf ne sont pas
        // concernés par cette valeur.
        let preview = session.preview(["10", "10", "10", "10"], None).unwrap();
        assert_eq!(preview, "1536x864+192+108");
        // Annuler : le ratio d'origine revient tel quel.
        assert_eq!(session.cancel(), "16:9");
    }

    #[test]
    fn session_appliquer_garde_et_coche_personnalise() {
        let mut session = CropEditorSession::open("no", HD).unwrap();
        session.preview(["10", "0", "0", "0"], None).unwrap();
        let outcome = session.apply(["10", "0", "0", "0"], None).unwrap();
        assert_eq!(outcome.value, "1728x1080+192+0");
        assert!(outcome.custom);
        assert!(!outcome.unchanged);
    }

    #[test]
    fn session_appliquer_sans_modification_garde_l_origine() {
        // Ratio : pas réécrit en rectangle approché.
        let mut session = CropEditorSession::open("4:3", HD).unwrap();
        let outcome = session.apply(["12,5", "12,5", "0", "0"], None).unwrap();
        assert_eq!(outcome.value, "4:3");
        assert!(!outcome.custom);
        assert!(outcome.unchanged);
        // Valeur inconnue : gardée telle quelle, coche
        // Personnalisé (un rognage existe).
        let mut session = CropEditorSession::open("valeur-inconnue", HD).unwrap();
        let outcome = session.apply(["0", "0", "0", "0"], None).unwrap();
        assert_eq!(outcome.value, "valeur-inconnue");
        assert!(outcome.custom);
        assert!(outcome.unchanged);
    }

    #[test]
    fn session_reinitialiser_puis_appliquer_ou_annuler() {
        let mut session = CropEditorSession::open("1536x864+192+108", HD).unwrap();
        assert_eq!(session.reset(), "no");
        let outcome = session.apply(["0", "0", "0", "0"], None).unwrap();
        assert_eq!(outcome.value, "no");
        assert!(!outcome.custom);
        // Reset puis Annuler : l'ancien rectangle revient.
        let mut session = CropEditorSession::open("1536x864+192+108", HD).unwrap();
        session.reset();
        assert_eq!(session.cancel(), "1536x864+192+108");
    }

    #[test]
    fn session_apercu_invalide_garde_le_dernier_valide() {
        let mut session = CropEditorSession::open("no", HD).unwrap();
        session.preview(["10", "10", "10", "10"], None).unwrap();
        let valid_insets = session.insets();
        // Champ vidé en cours de frappe : erreur, marges
        // valides précédentes conservées, rien à écrire.
        assert!(session.preview(["", "10", "10", "10"], None).is_err());
        assert_eq!(session.insets(), valid_insets);
        // Appliquer sur champs invalides refuse aussi.
        assert!(session.apply(["NaN", "10", "10", "10"], None).is_err());
        // Annuler reste toujours possible et exact.
        assert_eq!(session.cancel(), "no");
    }

    #[test]
    fn conversion_unites_sans_rogner_plus() {
        let percent = CropInsets { left: 10.0, right: 12.5, top: 10.0, bottom: 0.0 };
        let pixels = convert(percent, CropUnit::Percent, CropUnit::Pixels, HD);
        assert_eq!(pixels, CropInsets { left: 192.0, right: 240.0, top: 108.0, bottom: 0.0 });
        let back = convert(pixels, CropUnit::Pixels, CropUnit::Percent, HD);
        assert_eq!(back, percent);
        // Arrondi vers le bas : 10 % de 1366 = 136,6 -> 136 px.
        let pixels = convert(
            CropInsets { left: 10.0, ..CropInsets::ZERO },
            CropUnit::Percent, CropUnit::Pixels, (1366, 768));
        assert_eq!(pixels.left, 136.0);
        // Format français, zéros retirés.
        assert_eq!(format_value(12.5, CropUnit::Percent), "12,5");
        assert_eq!(format_value(10.0, CropUnit::Percent), "10");
        assert_eq!(format_value(0.0, CropUnit::Pixels), "0");
        assert_eq!(format_value(f64::NAN, CropUnit::Percent), "0");
    }

    #[test]
    fn session_bascule_unite_et_champs_invalides() {
        let mut session = CropEditorSession::open("no", HD).unwrap();
        let (fields, value) = session
            .switch_unit(["10", "10", "10", "10"], CropUnit::Pixels, None)
            .unwrap();
        assert_eq!(fields, ["192", "192", "108", "108"]);
        assert_eq!(value, "1536x864+192+108");
        assert_eq!(session.unit(), CropUnit::Pixels);
        // Champs différents de l'ouverture (10 %) : la
        // bascule ne les perd pas, Appliquer les applique.
        assert!(session.edited());
        let outcome = session.apply(["192", "192", "108", "108"], None).unwrap();
        assert!(!outcome.unchanged && outcome.custom);
        assert_eq!(outcome.value, "1536x864+192+108");
        // Champs invalides : pas de bascule.
        let mut session = CropEditorSession::open("no", HD).unwrap();
        assert!(session
            .switch_unit(["abc", "0", "0", "0"], CropUnit::Pixels, None)
            .is_err());
        assert_eq!(session.unit(), CropUnit::Percent);
    }

    #[test]
    fn session_fichier_change_pendant_edition() {
        // Les % se réinterprètent sur la nouvelle image.
        let mut session = CropEditorSession::open("no", HD).unwrap();
        let value = session
            .preview(["10", "10", "10", "10"], Some((1280, 720)))
            .unwrap();
        assert_eq!(value, "1024x576+128+72");
        assert_eq!(session.source(), (1280, 720));
        // Des px valides en HD peuvent devenir impossibles
        // sur une petite image : refusés, pas d'image vide.
        let mut session = CropEditorSession::open("no", HD).unwrap();
        session
            .switch_unit(["0", "0", "0", "0"], CropUnit::Pixels, None)
            .unwrap();
        assert!(session
            .preview(["900", "900", "0", "0"], Some((1280, 720)))
            .is_err());
    }

    #[test]
    fn source_impaire_ne_rogne_jamais_plus_que_demande() {
        // 1919 de large, gauche 1 px, droite 0 : taille
        // impaire gardée plutôt que 1 px rogné à droite.
        let rect = validate(
            CropInsets { left: 1.0, ..CropInsets::ZERO },
            CropUnit::Pixels, (1919, 1080)).unwrap().unwrap();
        assert_eq!(rect, CropRect { x: 0, y: 0, w: 1919, h: 1080 });
        // NaN direct : le champ fautif est nommé.
        let err = validate(
            CropInsets { top: f64::NAN, ..CropInsets::ZERO },
            CropUnit::Percent, HD).unwrap_err();
        assert!(err.starts_with("Haut"), "{err}");
    }

    #[test]
    fn session_retour_valeurs_initiales_garde_l_origine() {
        // Ratio : retaper les mêmes marges ne convertit pas
        // en rectangle, ni en aperçu ni à Appliquer.
        let mut session = CropEditorSession::open("4:3", HD).unwrap();
        session.preview(["20", "20", "0", "0"], None).unwrap();
        assert_eq!(session.preview(["12,5", "12,5", "0", "0"], None).unwrap(), "4:3");
        assert!(!session.edited());
        let outcome = session.apply(["12,5", "12,5", "0", "0"], None).unwrap();
        assert!(outcome.unchanged && outcome.value == "4:3");
        // Valeur inconnue : taper 0 ne l'efface pas.
        let mut session = CropEditorSession::open("valeur-inconnue", HD).unwrap();
        assert_eq!(session.preview(["0", "0", "0", "0"], None).unwrap(), "valeur-inconnue");
        // Bascule d'unité seule : aucun aperçu approché.
        let mut session = CropEditorSession::open("4:3", HD).unwrap();
        let (fields, value) = session
            .switch_unit(["12,5", "12,5", "0", "0"], CropUnit::Pixels, None).unwrap();
        assert_eq!(fields, ["240", "240", "0", "0"]);
        assert_eq!(value, "4:3");
        // Reset explicite puis Appliquer à zéro : retire
        // vraiment, même si l'ouverture était sans rognage
        // inconnu.
        let mut session = CropEditorSession::open("valeur-inconnue", HD).unwrap();
        session.reset();
        let outcome = session.apply(["0", "0", "0", "0"], None).unwrap();
        assert_eq!(outcome.value, "no");
        assert!(!outcome.unchanged);
        // Reset puis reprise en main puis retour aux valeurs
        // d'ouverture : sans modification à nouveau.
        let mut session = CropEditorSession::open("4:3", HD).unwrap();
        session.reset();
        session.preview(["20", "20", "0", "0"], None).unwrap();
        assert_eq!(session.preview(["12,5", "12,5", "0", "0"], None).unwrap(), "4:3");
        assert!(!session.edited());
        // Bascule dont la conversion s'écarte de l'origine
        // (troncatures) : modification réelle, Appliquer
        // l'applique au lieu de restaurer l'ancien rectangle.
        let mut session = CropEditorSession::open("1229x691+68+38", (1366, 768)).unwrap();
        let fields = format_fields(session.insets(), CropUnit::Percent);
        let (px_fields, _) = session.switch_unit(
            [&fields[0], &fields[1], &fields[2], &fields[3]],
            CropUnit::Pixels, None).unwrap();
        assert!(session.edited());
        let outcome = session.apply(
            [&px_fields[0], &px_fields[1], &px_fields[2], &px_fields[3]], None).unwrap();
        assert!(!outcome.unchanged && outcome.custom);
        // Appliquer direct sans aperçu préalable : les
        // champs différents de l'ouverture sont appliqués.
        let mut session = CropEditorSession::open("4:3", HD).unwrap();
        let outcome = session.apply(["20", "20", "0", "0"], None).unwrap();
        assert!(!outcome.unchanged && outcome.custom);
        // Fichier changé, mêmes % qu'à l'ouverture : ils se
        // réinterprètent sur la nouvelle image, l'ancien
        // rectangle en px n'est pas restauré tel quel.
        let mut session = CropEditorSession::open("1536x864+192+108", HD).unwrap();
        let value = session
            .preview(["10", "10", "10", "10"], Some((1280, 720))).unwrap();
        assert_eq!(value, "1024x576+128+72");
        assert!(session.edited());
        let outcome = session
            .apply(["10", "10", "10", "10"], Some((1280, 720))).unwrap();
        assert!(!outcome.unchanged && outcome.value == "1024x576+128+72");
    }

    #[test]
    fn focus_clavier_cycle_quatre_champs() {
        assert_eq!(next_focus(0, false), 1);
        assert_eq!(next_focus(3, false), 0);
        assert_eq!(next_focus(0, true), 3);
        assert_eq!(next_focus(2, true), 1);
        assert_eq!(next_focus(-5, false), 1);
        assert_eq!(next_focus(99, true), 2);
    }
}
