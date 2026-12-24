//! Verrouillage de l'aspect de la fenêtre (Vidéo >
//! Verrouiller l'aspect de la fenêtre, façon IINA) :
//! modèle pur, sans Slint ni libmpv, testé unitairement.
//!
//! Choix documentés :
//! - Ratio cible : taille d'affichage réelle du film
//!   (`dwidth`/`dheight` libmpv, qui incluent le ratio des
//!   pixels) capturée à l'activation, rafraîchie à chaque
//!   nouveau fichier vidéo chargé. Repli seulement si
//!   libmpv ne la donne pas encore : ratio courant de la
//!   fenêtre au moment de l'activation. Changer format
//!   d'image, rognage ou rotation pendant le verrou ne
//!   recapture pas le ratio : décocher/recocher pour le
//!   reprendre (limite honnête, pas de polling libmpv).
//! - À l'activation (hors suspension), la fenêtre prend
//!   tout de suite la forme du film, largeur gardée,
//!   hauteur corrigée, bornée à l'écran : sans cela un
//!   film 2,39:1 dans la fenêtre 16:9 d'ouverture garderait
//!   ses bandes verrouillées telles quelles.
//! - Correction pendant un redimensionnement : on suit la
//!   dimension que l'utilisateur a le plus bougée, en
//!   relatif (un coin tiré surtout en largeur corrige la
//!   hauteur, et inversement ; un bord tiré seul fait
//!   suivre l'autre dimension).
//! - Aucune boucle de rétroaction : la taille que nous
//!   demandons nous-mêmes est mémorisée (`expected`) et
//!   son observation ne redéclenche rien ; si le système
//!   la borne autrement (écran, DPI), la taille observée
//!   devient la nouvelle référence et une fenêtre immobile
//!   ne reçoit jamais de correction répétée.
//! - Suspension propre, sans se battre : plein écran,
//!   maximisé, mini/PiP, fenêtre réduite, état vide ou audio
//!   seul. Pendant la suspension on suit la taille sans
//!   corriger ; à la sortie, le premier cycle ne fait que
//!   reprendre la référence (le retour du plein écran ou
//!   du mini n'est pas un tirage de l'utilisateur), puis
//!   le prochain redimensionnement corrige. Le panneau
//!   latéral est un recouvrement (overlay) qui ne change
//!   pas la géométrie de la vidéo : il ne suspend pas.
//! - État de session seule, comme « Flotter au-dessus » :
//!   rien n'est persisté, le verrou repart coupé au
//!   lancement suivant.

/// Taille de fenêtre en pixels logiques Slint (le DPI
/// Windows est déjà appliqué par Slint, jamais remultiplié
/// ici, comme dans `layout.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowSize {
    pub w: f32,
    pub h: f32,
}

impl WindowSize {
    pub fn new(w: f32, h: f32) -> Self {
        Self { w, h }
    }

    pub fn is_valid(self) -> bool {
        // Plafond plausible d'une fenêtre logique : au-delà,
        // valeur aberrante rejetée avant tout calcul (les
        // produits/divisions en f32 ne débordent jamais).
        const MAX_PLAUSIBLE: f32 = 32_768.0;
        self.w.is_finite()
            && self.h.is_finite()
            && self.w > 0.0
            && self.h > 0.0
            && self.w <= MAX_PLAUSIBLE
            && self.h <= MAX_PLAUSIBLE
    }

    /// Ratio largeur/hauteur, `None` si taille invalide.
    pub fn ratio(self) -> Option<f32> {
        if self.is_valid() {
            let ratio = self.w / self.h;
            valid_ratio(ratio).then_some(ratio)
        } else {
            None
        }
    }

    fn close_to(self, other: WindowSize, tolerance: f32) -> bool {
        (self.w - other.w).abs() <= tolerance
            && (self.h - other.h).abs() <= tolerance
    }
}

/// Bornes de taille admises pour une correction (pixels
/// logiques) : minimum d'usage du lecteur, maximum écran
/// fourni par l'appelant. Des bornes incohérentes sont
/// assainies plutôt que de produire une taille absurde.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizeBounds {
    pub min_w: f32,
    pub min_h: f32,
    pub max_w: f32,
    pub max_h: f32,
}

impl Default for SizeBounds {
    fn default() -> Self {
        // Mêmes planchers que les actions de taille du menu
        // Vidéo ; plafond large, l'appelant resserre à
        // l'écran réel quand il le connaît.
        Self { min_w: 320.0, min_h: 200.0, max_w: 7680.0, max_h: 4320.0 }
    }
}

impl SizeBounds {
    fn sanitized(self) -> Self {
        let d = SizeBounds::default();
        let pick = |value: f32, fallback: f32| {
            if value.is_finite() && value > 0.0 {
                value.min(32_768.0)
            } else {
                fallback
            }
        };
        let min_w = pick(self.min_w, d.min_w);
        let min_h = pick(self.min_h, d.min_h);
        Self {
            min_w,
            min_h,
            max_w: pick(self.max_w, d.max_w).max(min_w),
            max_h: pick(self.max_h, d.max_h).max(min_h),
        }
    }
}

/// Un ratio de film plausible : du vertical très étroit au
/// très large, en rejetant les valeurs aberrantes de
/// libmpv (0, NaN, infini, ratio d'une piste non décodée).
pub fn valid_ratio(ratio: f32) -> bool {
    ratio.is_finite() && (0.2..=5.0).contains(&ratio)
}

/// Ratio cible à l'activation : affichage réel libmpv
/// (`dwidth`/`dheight`) d'abord, ratio courant de la
/// fenêtre seulement en repli. `None` si rien de fiable :
/// l'appelant refuse alors d'activer plutôt que de
/// verrouiller sur un ratio inventé.
pub fn ratio_from_display(
    display_w: Option<i64>,
    display_h: Option<i64>,
    window: WindowSize,
) -> Option<f32> {
    if let (Some(w), Some(h)) = (display_w, display_h) {
        if w > 0 && h > 0 {
            let ratio = w as f32 / h as f32;
            if valid_ratio(ratio) {
                return Some(ratio);
            }
        }
    }
    window.ratio()
}

/// Taille au ratio cible pour une largeur demandée,
/// ramenée dans les bornes en gardant le ratio (réduction
/// proportionnelle si l'écran l'exige, agrandissement
/// proportionnel sous le minimum). Si les bornes sont
/// incompatibles avec le ratio, le résultat reste dans
/// les bornes et le ratio cède : jamais de lutte contre
/// le système.
pub fn fit_to_ratio(width: f32, ratio: f32, bounds: SizeBounds) -> Option<WindowSize> {
    if !WindowSize::new(width, 1.0).is_valid() || !valid_ratio(ratio) {
        return None;
    }
    let b = bounds.sanitized();
    let mut size = WindowSize::new(width, width / ratio);
    // Plafond d'abord, proportionnellement.
    let down = (b.max_w / size.w).min(b.max_h / size.h).min(1.0);
    size = WindowSize::new(size.w * down, size.h * down);
    // Plancher ensuite, sans repasser le plafond si les
    // bornes le permettent.
    let up = (b.min_w / size.w).max(b.min_h / size.h).max(1.0);
    let up = up.min((b.max_w / size.w).min(b.max_h / size.h).max(1.0));
    size = WindowSize::new(size.w * up, size.h * up);
    // Dernier filet : rester dans les bornes, quitte à
    // casser le ratio si elles lui sont incompatibles.
    Some(WindowSize::new(
        size.w.clamp(b.min_w, b.max_w),
        size.h.clamp(b.min_h, b.max_h),
    ))
}

/// Correction d'un redimensionnement : `old` taille avant,
/// `new` taille demandée par l'utilisateur, `ratio` cible.
/// Suit la dimension la plus bougée en relatif. `None` si
/// rien à corriger (déjà au ratio à 1 px près, tailles ou
/// ratio invalides) : l'appelant ne touche pas la fenêtre.
pub fn corrected_size(
    old: WindowSize,
    new: WindowSize,
    ratio: f32,
    bounds: SizeBounds,
) -> Option<WindowSize> {
    if !old.is_valid() || !new.is_valid() || !valid_ratio(ratio) {
        return None;
    }
    // Déjà à la forme du film : hauteur attendue à 1 px
    // logique près (arrondis DPI compris), rien à faire.
    if (new.h - new.w / ratio).abs() <= 1.0 {
        return None;
    }
    let moved_w = ((new.w - old.w) / old.w).abs();
    let moved_h = ((new.h - old.h) / old.h).abs();
    let target = if moved_w >= moved_h {
        fit_to_ratio(new.w, ratio, bounds)?
    } else {
        // Hauteur suivie : largeur déduite, puis même
        // bornage proportionnel.
        fit_to_ratio(new.h * ratio, ratio, bounds)?
    };
    // Correction invisible (<= 1 px) : ne pas demander au
    // système un redimensionnement pour rien, c'est aussi
    // ce qui éteint toute oscillation d'arrondi.
    if target.close_to(new, 1.0) {
        None
    } else {
        Some(target)
    }
}

/// Contextes où le verrou se suspend sans se battre avec
/// le système ou un autre mode de fenêtre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Suspension {
    pub fullscreen: bool,
    pub maximized: bool,
    pub mini_or_pip: bool,
    pub minimized: bool,
    /// État vide, aucun média, ou audio seul / mode musique :
    /// pas de forme de film à garder.
    pub no_video: bool,
}

impl Suspension {
    pub fn is_suspended(self) -> bool {
        self.fullscreen
            || self.maximized
            || self.mini_or_pip
            || self.minimized
            || self.no_video
    }
}

/// État du verrou pendant la session (voir en-tête).
/// `Copy` pour vivre dans une `Cell` côté interface, comme
/// l'état « flotter au-dessus », sans emprunt traversant
/// un appel Slint.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AspectLock {
    enabled: bool,
    ratio: Option<f32>,
    /// Dernière taille observée : référence du prochain
    /// tirage de l'utilisateur.
    baseline: Option<WindowSize>,
    /// Taille que nous avons demandée nous-mêmes : son
    /// observation ne doit rien redéclencher.
    expected: Option<WindowSize>,
    was_suspended: bool,
}

impl AspectLock {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_enabled(self) -> bool {
        self.enabled
    }

    pub fn ratio(self) -> Option<f32> {
        self.ratio
    }

    /// Active sur `ratio` (refusé si invalide : l'état ne
    /// change pas). Hors suspension, rend la taille à
    /// appliquer tout de suite pour prendre la forme du
    /// film, ou `None` si la fenêtre l'a déjà. En
    /// suspension, active sans toucher la fenêtre.
    pub fn activate(
        &mut self,
        ratio: f32,
        current: WindowSize,
        bounds: SizeBounds,
        suspended: bool,
    ) -> Option<WindowSize> {
        if !valid_ratio(ratio) || !current.is_valid() {
            return None;
        }
        self.enabled = true;
        self.ratio = Some(ratio);
        self.baseline = Some(current);
        self.expected = None;
        self.was_suspended = suspended;
        if suspended {
            return None;
        }
        let target = fit_to_ratio(current.w, ratio, bounds)?;
        if target.close_to(current, 1.0) {
            None
        } else {
            self.expected = Some(target);
            Some(target)
        }
    }

    /// Désactivation : retour libre immédiat, aucune taille
    /// imposée, référence oubliée.
    pub fn deactivate(&mut self) {
        *self = Self::default();
    }

    /// Nouveau fichier vidéo chargé pendant le verrou :
    /// ratio recapturé s'il est fiable (sinon l'ancien est
    /// gardé, jamais remplacé par un ratio de fenêtre qui
    /// serait celui du film précédent). Rend la taille à
    /// appliquer si la forme change vraiment, hors
    /// suspension. Verrou coupé : aucun effet.
    pub fn refresh_ratio(
        &mut self,
        ratio: Option<f32>,
        current: WindowSize,
        bounds: SizeBounds,
        suspended: bool,
    ) -> Option<WindowSize> {
        if !self.enabled || !current.is_valid() {
            return None;
        }
        let ratio = ratio.filter(|r| valid_ratio(*r))?;
        let changed = self
            .ratio
            .is_none_or(|old| ((ratio - old) / old).abs() > 0.005);
        self.ratio = Some(ratio);
        self.baseline = Some(current);
        self.was_suspended = suspended;
        if suspended || !changed {
            self.expected = None;
            return None;
        }
        let target = fit_to_ratio(current.w, ratio, bounds)?;
        if target.close_to(current, 1.0) {
            self.expected = None;
            None
        } else {
            self.expected = Some(target);
            Some(target)
        }
    }

    /// L'application demande elle-même une taille (menu
    /// Taille, ouverture d'un film) : son observation ne
    /// sera pas prise pour un tirage de l'utilisateur.
    pub fn note_programmatic(&mut self, size: WindowSize) {
        if size.is_valid() {
            self.expected = Some(size);
        }
    }

    /// Observation de la taille courante, appelée par la
    /// minuterie d'interface existante (aucun polling
    /// nouveau). Rend la correction à appliquer, ou `None`
    /// dans tous les cas où il ne faut pas toucher la
    /// fenêtre : verrou coupé, suspension, sortie de
    /// suspension, notre propre taille, fenêtre immobile,
    /// déjà au ratio.
    pub fn on_observed(
        &mut self,
        current: WindowSize,
        suspension: Suspension,
        bounds: SizeBounds,
    ) -> Option<WindowSize> {
        if !current.is_valid() {
            return None;
        }
        if !self.enabled {
            self.baseline = Some(current);
            self.expected = None;
            self.was_suspended = suspension.is_suspended();
            return None;
        }
        if suspension.is_suspended() {
            // Suivre sans corriger : ni plein écran, ni
            // maximisé, ni mini/PiP, ni état vide/audio.
            self.baseline = Some(current);
            self.expected = None;
            self.was_suspended = true;
            return None;
        }
        if self.was_suspended {
            // Sortie de suspension : la taille restaurée par
            // le système devient la référence, sans
            // correction rétroactive.
            self.was_suspended = false;
            self.baseline = Some(current);
            self.expected = None;
            return None;
        }
        if let Some(expected) = self.expected {
            if current.close_to(expected, 1.5) {
                // Notre propre demande, appliquée (arrondis
                // DPI compris) : rien à redéclencher.
                self.expected = None;
                self.baseline = Some(current);
                return None;
            }
            // Le système a borné autrement, ou
            // l'utilisateur a continué de tirer : on juge
            // sur le mouvement réel depuis la référence,
            // et la taille observée devient la référence
            // quoi qu'il arrive (fenêtre ensuite immobile =
            // plus aucune correction, pas de boucle).
            self.expected = None;
        }
        let old = self.baseline?;
        if current.close_to(old, 0.5) {
            self.baseline = Some(current);
            return None;
        }
        self.baseline = Some(current);
        let ratio = self.ratio?;
        let target = corrected_size(old, current, ratio, bounds)?;
        self.expected = Some(target);
        Some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R16_9: f32 = 16.0 / 9.0;
    fn bounds() -> SizeBounds {
        SizeBounds { min_w: 320.0, min_h: 200.0, max_w: 1920.0, max_h: 1080.0 }
    }
    fn assert_ratio(size: WindowSize, ratio: f32) {
        assert!(
            (size.w / size.h - ratio).abs() < 0.01,
            "ratio {} attendu {ratio} pour {size:?}",
            size.w / size.h
        );
    }

    #[test]
    fn coin_tire_en_largeur_corrige_la_hauteur() {
        // Coin tiré surtout en largeur : la hauteur suit.
        let target = corrected_size(
            WindowSize::new(1280.0, 720.0),
            WindowSize::new(1600.0, 760.0),
            R16_9,
            bounds(),
        )
        .unwrap();
        assert_eq!(target.w, 1600.0);
        assert!((target.h - 900.0).abs() < 0.1);
        assert_ratio(target, R16_9);
        // Bord droit seul : même suivi.
        let target = corrected_size(
            WindowSize::new(1280.0, 720.0),
            WindowSize::new(1000.0, 720.0),
            R16_9,
            bounds(),
        )
        .unwrap();
        assert!((target.h - 562.5).abs() < 0.1);
    }

    #[test]
    fn coin_tire_en_hauteur_corrige_la_largeur() {
        // Coin tiré surtout en hauteur : la largeur suit.
        let target = corrected_size(
            WindowSize::new(1280.0, 720.0),
            WindowSize::new(1320.0, 900.0),
            R16_9,
            bounds(),
        )
        .unwrap();
        assert_eq!(target.h, 900.0);
        assert!((target.w - 1600.0).abs() < 0.1);
        assert_ratio(target, R16_9);
        // Bord bas seul : même suivi.
        let target = corrected_size(
            WindowSize::new(1280.0, 720.0),
            WindowSize::new(1280.0, 540.0),
            R16_9,
            bounds(),
        )
        .unwrap();
        assert!((target.w - 960.0).abs() < 0.1);
    }

    #[test]
    fn pas_de_correction_si_deja_au_ratio() {
        // Diagonale propre, arrondi DPI d'1 px, immobile.
        for new in [
            WindowSize::new(1600.0, 900.0),
            WindowSize::new(1281.0, 720.0),
            WindowSize::new(1280.0, 720.0),
        ] {
            assert_eq!(
                corrected_size(WindowSize::new(1280.0, 720.0), new, R16_9, bounds()),
                None,
                "{new:?}"
            );
        }
    }

    #[test]
    fn bornes_min_max_sans_casser_le_ratio() {
        // Au-delà de l'écran : réduction proportionnelle.
        let target = corrected_size(
            WindowSize::new(1280.0, 720.0),
            WindowSize::new(3000.0, 800.0),
            R16_9,
            bounds(),
        )
        .unwrap();
        assert!(target.w <= 1920.0 && target.h <= 1080.0);
        assert_ratio(target, R16_9);
        // Sous le minimum : agrandissement proportionnel.
        let target = corrected_size(
            WindowSize::new(1280.0, 720.0),
            WindowSize::new(200.0, 700.0),
            R16_9,
            bounds(),
        )
        .unwrap();
        assert!(target.w >= 320.0 && target.h >= 200.0);
        assert_ratio(target, R16_9);
        // Bornes incompatibles avec le ratio : rester dans
        // les bornes, ratio cédé, jamais de taille absurde.
        let tight = SizeBounds { min_w: 1000.0, min_h: 200.0, max_w: 1100.0, max_h: 300.0 };
        let target = fit_to_ratio(1280.0, 9.0 / 16.0, tight).unwrap();
        assert!(target.w <= 1100.0 && target.h <= 300.0);
        assert!(target.w >= 1000.0 && target.h >= 200.0);
    }

    #[test]
    fn ratios_extremes_vertical_et_tres_large() {
        // Vertical 9:16 : activation bornée à l'écran.
        let mut lock = AspectLock::new();
        let target = lock
            .activate(9.0 / 16.0, WindowSize::new(1280.0, 720.0), bounds(), false)
            .unwrap();
        assert!(target.h <= 1080.0 && target.w <= 1920.0);
        assert_ratio(target, 9.0 / 16.0);
        // Tirage en hauteur sur du vertical.
        let target = corrected_size(
            WindowSize::new(607.5, 1080.0),
            WindowSize::new(620.0, 800.0),
            9.0 / 16.0,
            bounds(),
        )
        .unwrap();
        assert_eq!(target.h, 800.0);
        assert_ratio(target, 9.0 / 16.0);
        // Très large 2,39:1 : la fenêtre prend la forme du
        // film, bandes comprises dans le ratio, pas en plus.
        let target = fit_to_ratio(1280.0, 2.39, bounds()).unwrap();
        assert!((target.h - 1280.0 / 2.39).abs() < 0.1);
        assert_ratio(target, 2.39);
    }

    #[test]
    fn tailles_et_ratios_invalides_rejetes() {
        let ok = WindowSize::new(1280.0, 720.0);
        for bad in [
            WindowSize::new(f32::NAN, 720.0),
            WindowSize::new(1280.0, f32::INFINITY),
            WindowSize::new(0.0, 720.0),
            WindowSize::new(-100.0, 720.0),
        ] {
            assert_eq!(corrected_size(ok, bad, R16_9, bounds()), None);
            assert_eq!(corrected_size(bad, ok, R16_9, bounds()), None);
        }
        for ratio in [f32::NAN, f32::INFINITY, 0.0, -1.0, 0.01, 100.0] {
            assert_eq!(corrected_size(ok, WindowSize::new(1600.0, 760.0), ratio, bounds()), None);
            let mut lock = AspectLock::new();
            assert_eq!(lock.activate(ratio, ok, bounds(), false), None);
            assert!(!lock.is_enabled(), "ratio {ratio} ne doit pas activer");
        }
        assert_eq!(fit_to_ratio(f32::NAN, R16_9, bounds()), None);
        // Tailles finies mais aberrantes : rejetées avant
        // calcul, bornes extrêmes assainies sans débordement.
        assert_eq!(fit_to_ratio(f32::MAX, R16_9, bounds()), None);
        assert_eq!(
            corrected_size(ok, WindowSize::new(f32::MAX, 720.0), R16_9, bounds()),
            None
        );
        let huge = SizeBounds { min_w: f32::MAX, min_h: 200.0, max_w: f32::MAX, max_h: f32::MAX };
        let target = fit_to_ratio(1280.0, R16_9, huge).unwrap();
        assert!(target.is_valid() && target.w <= 32_768.0 && target.h <= 32_768.0);
        // Ratio libmpv d'abord, fenêtre en repli, rien sinon.
        assert_eq!(ratio_from_display(Some(1920), Some(804), ok), Some(1920.0 / 804.0));
        assert_eq!(ratio_from_display(Some(0), Some(0), ok), ok.ratio());
        assert_eq!(ratio_from_display(None, None, ok), ok.ratio());
        assert_eq!(
            ratio_from_display(Some(-1), Some(720), WindowSize::new(f32::NAN, 1.0)),
            None
        );
    }

    #[test]
    fn activation_prend_la_forme_du_film_puis_suit() {
        let mut lock = AspectLock::new();
        // Film 2,39:1 dans la fenêtre 16:9 d'ouverture :
        // hauteur corrigée tout de suite, largeur gardée.
        let snap = lock
            .activate(2.39, WindowSize::new(1280.0, 720.0), bounds(), false)
            .unwrap();
        assert_eq!(snap.w, 1280.0);
        assert_ratio(snap, 2.39);
        // Notre propre taille observée : aucune réaction.
        assert_eq!(lock.on_observed(snap, Suspension::default(), bounds()), None);
        // Tirage de l'utilisateur : correction, puis notre
        // correction observée ne reboucle pas.
        let target = lock
            .on_observed(WindowSize::new(1600.0, 720.0), Suspension::default(), bounds())
            .unwrap();
        assert_ratio(target, 2.39);
        assert_eq!(lock.on_observed(target, Suspension::default(), bounds()), None);
        // Fenêtre immobile ensuite : silence durable.
        assert_eq!(lock.on_observed(target, Suspension::default(), bounds()), None);
        // Désactivation : retour libre immédiat.
        lock.deactivate();
        assert!(!lock.is_enabled());
        assert_eq!(
            lock.on_observed(WindowSize::new(900.0, 900.0), Suspension::default(), bounds()),
            None
        );
    }

    #[test]
    fn systeme_qui_borne_autrement_sans_boucle() {
        let mut lock = AspectLock::new();
        lock.activate(R16_9, WindowSize::new(1280.0, 720.0), bounds(), false);
        let target = lock
            .on_observed(WindowSize::new(1600.0, 760.0), Suspension::default(), bounds())
            .unwrap();
        assert_eq!(target, WindowSize::new(1600.0, 900.0));
        // Le système applique 1600x850 (écran, barre des
        // tâches) : une dernière correction peut partir,
        // mais la même taille observée immobile ensuite ne
        // redemande jamais rien.
        let _ = lock.on_observed(WindowSize::new(1600.0, 850.0), Suspension::default(), bounds());
        assert_eq!(
            lock.on_observed(WindowSize::new(1600.0, 850.0), Suspension::default(), bounds()),
            None
        );
        assert_eq!(
            lock.on_observed(WindowSize::new(1600.0, 850.0), Suspension::default(), bounds()),
            None
        );
    }

    #[test]
    fn suspension_plein_ecran_mini_et_reprise() {
        for suspension in [
            Suspension { fullscreen: true, ..Default::default() },
            Suspension { maximized: true, ..Default::default() },
            Suspension { mini_or_pip: true, ..Default::default() },
            Suspension { minimized: true, ..Default::default() },
            Suspension { no_video: true, ..Default::default() },
        ] {
            let mut lock = AspectLock::new();
            lock.activate(R16_9, WindowSize::new(1280.0, 720.0), bounds(), false);
            // Pendant la suspension : aucune correction,
            // quelle que soit la taille imposée.
            assert_eq!(
                lock.on_observed(WindowSize::new(1920.0, 1080.0), suspension, bounds()),
                None
            );
            assert_eq!(
                lock.on_observed(WindowSize::new(300.0, 200.0), suspension, bounds()),
                None
            );
            // Sortie : taille restaurée = référence, pas de
            // correction rétroactive.
            assert_eq!(
                lock.on_observed(WindowSize::new(1280.0, 720.0), Suspension::default(), bounds()),
                None
            );
            // Reprise : le prochain tirage corrige de nouveau.
            let target = lock
                .on_observed(WindowSize::new(1600.0, 760.0), Suspension::default(), bounds())
                .unwrap();
            assert_ratio(target, R16_9);
            assert!(lock.is_enabled(), "la suspension ne désactive pas");
        }
        // Activation pendant une suspension : active, mais
        // fenêtre intouchée jusqu'à la reprise.
        let mut lock = AspectLock::new();
        assert_eq!(
            lock.activate(2.39, WindowSize::new(1920.0, 1080.0), bounds(), true),
            None
        );
        assert!(lock.is_enabled());
    }

    #[test]
    fn taille_programmatique_et_nouveau_film() {
        let mut lock = AspectLock::new();
        lock.activate(R16_9, WindowSize::new(1280.0, 720.0), bounds(), false);
        // Menu Taille : notre demande n'est pas un tirage.
        lock.note_programmatic(WindowSize::new(640.0, 360.0));
        assert_eq!(
            lock.on_observed(WindowSize::new(640.0, 360.0), Suspension::default(), bounds()),
            None
        );
        // Nouvel épisode même ratio : rien ne bouge.
        assert_eq!(
            lock.refresh_ratio(Some(R16_9), WindowSize::new(640.0, 360.0), bounds(), false),
            None
        );
        // Nouveau film 2,39:1 : forme reprise, largeur gardée.
        let snap = lock
            .refresh_ratio(Some(2.39), WindowSize::new(640.0, 360.0), bounds(), false)
            .unwrap();
        assert_eq!(snap.w, 640.0);
        assert_ratio(snap, 2.39);
        // Ratio illisible au chargement : ancien ratio gardé.
        assert_eq!(
            lock.refresh_ratio(None, snap, bounds(), false),
            None
        );
        assert_eq!(lock.ratio(), Some(2.39));
        // Verrou coupé : le rafraîchissement ne fait rien.
        lock.deactivate();
        assert_eq!(
            lock.refresh_ratio(Some(R16_9), snap, bounds(), false),
            None
        );
        assert!(!lock.is_enabled());
    }
}
