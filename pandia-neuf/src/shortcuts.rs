//! Raccourcis clavier : résolution pure, testable sans fenêtre.
//!
//! Avant ce module, la logique vivait dans `ui/app.slint` et
//! les champs Réglages « Élément suivant/précédent »
//! (`shortcuts.next` / `shortcuts.previous`) n'étaient jamais
//! appliqués : Maj+Droite cherchait dans la vidéo au lieu de
//! passer à l'épisode suivant. Ici, une seule source de
//! vérité : l'interface envoie la touche et les modificateurs,
//! ce module rend le nom d'action (mêmes noms que le dispatch
//! de `main.rs`), ou `None` si la touche ne doit rien faire.
//!
//! Priorité, de la plus forte à la plus faible :
//! 1. touches système (Meta/Windows) : jamais interceptées ;
//! 2. F1 (aide) et combinaisons Ctrl des menus : réservées,
//!    un raccourci personnalisé ne peut pas les voler ;
//! 3. raccourcis personnalisables des Réglages (8 actions) ;
//! 4. touches simples intégrées (flèches, lettres…).
//! Alt seul ne déclenche que les raccourcis personnalisés
//! explicites ; AltGr (Ctrl+Alt) ne déclenche rien, sauf
//! [ et ] vitesse (exigés sur AZERTY) et les bouclages
//! de pistes façon Nami Ctrl+Alt+V/S/A.

/// Touche nommée ou caractère unique, normalisée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Caractère, minuscule si c'est une lettre.
    Char(char),
    Space,
    Left,
    Right,
    Up,
    Down,
    Escape,
    PageUp,
    PageDown,
    Home,
    End,
    /// F1..=F12.
    F(u8),
}

/// Une combinaison écrite dans les Réglages, ex. `Maj+Droite`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub key: Key,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Événement clavier normalisé par l'interface : `key` est le
/// nom anglais Slint pour les touches spéciales (`Left`,
/// `Escape`, `F1`…) ou le caractère tapé sinon.
#[derive(Clone, Copy, Debug)]
pub struct KeyEvent<'a> {
    pub key: &'a str,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
    /// Répétition automatique (touche maintenue).
    pub repeat: bool,
}

/// Les 8 raccourcis réglables, déjà analysés. Un champ
/// invalide ou vide retombe sur son défaut (jamais de touche
/// morte en silence : l'édition dans les Réglages refuse les
/// valeurs invalides, ce repli ne sert qu'aux anciens
/// fichiers de réglages).
#[derive(Clone, Copy, Debug)]
pub struct CustomShortcuts {
    pub play_pause: Binding,
    pub fullscreen: Binding,
    pub next: Binding,
    pub previous: Binding,
    pub chapter_next: Binding,
    pub chapter_previous: Binding,
    pub mute: Binding,
    pub screenshot: Binding,
}

/// Défauts façon IINA, dans l'ordre des champs Réglages.
pub const DEFAULTS: [(&str, &str); 8] = [
    ("shortcuts.play_pause", "Espace"),
    ("shortcuts.fullscreen", "F"),
    ("shortcuts.next", "Maj+Droite"),
    ("shortcuts.previous", "Maj+Gauche"),
    ("shortcuts.chapter_next", "PageDown"),
    ("shortcuts.chapter_previous", "PageUp"),
    ("shortcuts.mute", "M"),
    ("shortcuts.screenshot", "S"),
];

impl CustomShortcuts {
    /// Construit depuis les textes des Réglages, dans
    /// l'ordre de [`DEFAULTS`].
    pub fn from_specs(specs: [&str; 8]) -> Self {
        // Invalide, réservé, Ctrl+Alt ou doublon d'un champ
        // déjà accepté (ancien fichier édité à la main) :
        // défaut, jamais de touche morte en silence.
        let mut accepted: Vec<Binding> = Vec::new();
        let mut b = |i: usize| {
            let candidate = parse_binding(specs[i])
                .filter(|binding| !is_reserved(binding) && !(binding.ctrl && binding.alt))
                .filter(|binding| !accepted.iter().any(|a| conflicts(a, binding)))
                .unwrap_or_else(|| {
                    let default = parse_binding(DEFAULTS[i].1).expect("défaut valide");
                    if accepted.iter().any(|a| conflicts(a, &default)) {
                        // Collision secondaire : première touche F libre.
                        (2..=12).filter(|n| *n != 10)
                            .map(|n| Binding { key: Key::F(n), ctrl: false, shift: false, alt: false })
                            .find(|b| !accepted.iter().any(|a| conflicts(a, b)))
                            .unwrap_or(default)
                    } else {
                        default
                    }
                });
            accepted.push(candidate);
            candidate
        };
        Self {
            play_pause: b(0),
            fullscreen: b(1),
            next: b(2),
            previous: b(3),
            chapter_next: b(4),
            chapter_previous: b(5),
            mute: b(6),
            screenshot: b(7),
        }
    }

    fn actions(&self) -> [(Binding, &'static str); 8] {
        [
            (self.play_pause, "pause"),
            (self.fullscreen, "fullscreen"),
            (self.next, "next"),
            (self.previous, "prev"),
            (self.chapter_next, "chapter-next"),
            (self.chapter_previous, "chapter-prev"),
            (self.mute, "mute"),
            (self.screenshot, "screenshot"),
        ]
    }
}

/// Analyse une combinaison écrite à la main : modificateurs
/// `Maj`/`Shift`, `Ctrl`, `Alt` séparés par `+`, puis la
/// touche (nom français ou anglais, ou un caractère).
/// `None` si la forme n'est pas reconnue.
pub fn parse_binding(spec: &str) -> Option<Binding> {
    let spec = spec.trim();
    if spec.is_empty() || spec.chars().count() > 32 {
        return None;
    }
    // Le caractère « + » lui-même : « + » seul ou « Ctrl++ ».
    let (mods_part, key_part) = if spec == "+" {
        ("", "+")
    } else if let Some(prefix) = spec.strip_suffix("++") {
        (prefix, "+")
    } else {
        match spec.rsplit_once('+') {
            Some((mods, key)) => (mods, key),
            None => ("", spec),
        }
    };
    let (mut ctrl, mut shift, mut alt) = (false, false, false);
    if !mods_part.is_empty() {
        for part in mods_part.split('+') {
            match part.trim().to_lowercase().as_str() {
                "maj" | "shift" if !shift => shift = true,
                "ctrl" | "control" | "contrôle" if !ctrl => ctrl = true,
                "alt" if !alt => alt = true,
                _ => return None,
            }
        }
    }
    let key = parse_key(key_part.trim())?;
    Some(Binding { key, ctrl, shift, alt })
}

fn parse_key(token: &str) -> Option<Key> {
    let lower = token.to_lowercase();
    let named = match lower.as_str() {
        "espace" | "space" => Some(Key::Space),
        "droite" | "right" => Some(Key::Right),
        "gauche" | "left" => Some(Key::Left),
        "haut" | "up" => Some(Key::Up),
        "bas" | "down" => Some(Key::Down),
        "échap" | "echap" | "escape" | "esc" => Some(Key::Escape),
        "pageup" | "pgup" | "pageprécédente" | "pageprecedente" => Some(Key::PageUp),
        "pagedown" | "pgdn" | "pagesuivante" => Some(Key::PageDown),
        "début" | "debut" | "home" => Some(Key::Home),
        "fin" | "end" => Some(Key::End),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    if let Some(num) = lower.strip_prefix('f') {
        if let Ok(n) = num.parse::<u8>() {
            if (1..=12).contains(&n) && num.len() == n.to_string().len() {
                return Some(Key::F(n));
            }
            return None;
        }
    }
    let mut chars = token.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_control() && c != ' ' => {
            Some(Key::Char(c.to_lowercase().next().unwrap_or(c)))
        }
        _ => None,
    }
}

/// Touche d'un événement, normalisée comme [`parse_key`].
fn event_key(name: &str) -> Option<Key> {
    match name {
        " " => Some(Key::Space),
        _ => parse_key(name),
    }
}

impl Binding {
    fn matches(&self, event: &KeyEvent, key: Key) -> bool {
        if self.key != key || self.ctrl != event.ctrl || self.alt != event.alt {
            return false;
        }
        // Caractère sans Maj explicite : Maj est ignorée, car
        // « > » se tape avec Maj sur AZERTY et « F » doit
        // marcher en minuscule comme en majuscule (comportement
        // historique). Touche nommée : Maj doit correspondre
        // exactement, sinon « Droite » volerait Maj+Droite.
        match self.key {
            Key::Char(_) | Key::Space if !self.shift => true,
            _ => self.shift == event.shift,
        }
    }
}

/// Deux raccourcis personnalisés se marchent-ils dessus ?
/// Sert à refuser un doublon à l'édition dans les Réglages.
pub fn conflicts(a: &Binding, b: &Binding) -> bool {
    if a.key != b.key || a.ctrl != b.ctrl || a.alt != b.alt {
        return false;
    }
    match a.key {
        // « N » capte aussi Maj+N : conflit avec « Maj+N ».
        Key::Char(_) | Key::Space => true,
        _ => a.shift == b.shift,
    }
}

/// Combinaisons réservées aux menus/système : un raccourci
/// personnalisé ne peut pas les prendre.
fn is_reserved(binding: &Binding) -> bool {
    if binding.key == Key::Escape || binding.key == Key::F(1) {
        return true;
    }
    // F11 plein écran façon Nami, sans modificateur.
    if binding.key == Key::F(11) && !binding.ctrl && !binding.alt {
        return true;
    }
    // F10 ouvre le menu unique, Maj+F10 le menu
    // contextuel, au clavier
    // dans main.rs, avant la résolution des raccourcis :
    // un raccourci personnalisé F10 serait accepté dans les
    // Réglages puis mort en silence. Réservé, refus clair.
    // Ctrl+F10 / Alt+F10 restent libres (menu fermé ;
    // menu ouvert, ils le ferment d'abord, comme toute touche).
    if binding.key == Key::F(10) && !binding.ctrl && !binding.alt {
        return true;
    }
    if !binding.ctrl || binding.alt {
        return false;
    }
    // Mêmes combinaisons que la branche Ctrl de `resolve`
    // (Ctrl+G seul est libre : seul Maj+Ctrl+G est pris).
    match binding.key {
        Key::Char('g') => binding.shift,
        // Alignés Nami : Maj+Ctrl+K/S/P/M réservés, les
        // formes sans Maj restent libres (Ctrl+P, Ctrl+K)
        // ou gardent leur sens (Ctrl+S capture, Ctrl+M
        // réduire, déjà dans la liste ci-dessous).
        Key::Char('k') | Key::Char('p') => binding.shift,
        // Ctrl+U ouvrir une URL ; Maj+Ctrl+U reste libre.
        Key::Char('u') => !binding.shift,
        // Ctrl+D favori du média en cours ; Ctrl+Maj+D
        // reste libre pour un raccourci personnalisé.
        Key::Char('d') => !binding.shift,
        // Tailles de fenêtre façon Nami : Ctrl+0/1/2/3
        // sans Maj (formes AZERTY de la rangée chiffres
        // comprises : à & é "), Ctrl+-/Ctrl+= plus
        // petit/plus grand, Maj admise pour +.
        Key::Char('0' | '1' | '2' | '3' | 'à' | '&' | 'é' | '"') =>
            !binding.shift,
        Key::Char('-' | '=' | '+') => true,
        Key::Char(c) => "oqwmilhjsf,v".contains(c),
        _ => false,
    }
}

/// Valide un raccourci tapé dans les Réglages. Message
/// d'erreur en français simple, prêt à afficher.
pub fn validate_spec(spec: &str) -> Result<Binding, &'static str> {
    let binding = parse_binding(spec).ok_or(
        "Raccourci non reconnu : une touche, ou Maj+/Ctrl+/Alt+ suivi d'une touche (ex. Maj+Droite)",
    )?;
    if binding.ctrl && binding.alt {
        return Err("Ctrl+Alt sert à taper des caractères (AltGr) : choisis une autre combinaison");
    }
    if is_reserved(&binding) {
        return Err("Raccourci réservé aux menus (Ctrl+O, Ctrl+Q, Échap, F1, F10…) : choisis-en un autre");
    }
    Ok(binding)
}

/// Forme canonique stockée (française, historique) d'un
/// raccourci analysé : « Maj+Droite », « Espace », « F ».
/// Sauvegarder cette forme, quelle que soit la langue de
/// saisie, garde un seul format dans le fichier de réglages.
pub fn canonical_spec(binding: &Binding) -> String {
    format_spec(binding, false)
}

/// Affichage d'un raccourci stocké dans la langue de
/// l'interface. Français : texte stocké strictement
/// inchangé. Anglais : « Space », « Shift+Right »,
/// « Shift+Ctrl+S » façon IINA/macOS, analysé puis
/// reformé — jamais un remplacement de sous-chaînes qui
/// toucherait un nom utilisateur. Valeur illisible
/// (ancien fichier) : affichée telle quelle, jamais
/// inventée.
pub fn display_spec(spec: &str, en: bool) -> String {
    if !en {
        return spec.to_string();
    }
    match parse_binding(spec) {
        Some(binding) => format_spec(&binding, true),
        None => spec.to_string(),
    }
}

fn format_spec(binding: &Binding, en: bool) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if binding.shift {
        parts.push(if en { "Shift" } else { "Maj" });
    }
    if binding.ctrl {
        parts.push("Ctrl");
    }
    if binding.alt {
        parts.push("Alt");
    }
    let key = match binding.key {
        Key::Char(c) => c.to_uppercase().collect::<String>(),
        Key::Space => if en { "Space" } else { "Espace" }.into(),
        Key::Left => if en { "Left" } else { "Gauche" }.into(),
        Key::Right => if en { "Right" } else { "Droite" }.into(),
        Key::Up => if en { "Up" } else { "Haut" }.into(),
        Key::Down => if en { "Down" } else { "Bas" }.into(),
        Key::Escape => if en { "Escape" } else { "Échap" }.into(),
        Key::PageUp => "PageUp".into(),
        Key::PageDown => "PageDown".into(),
        Key::Home => if en { "Home" } else { "Début" }.into(),
        Key::End => if en { "End" } else { "Fin" }.into(),
        Key::F(n) => format!("F{n}"),
    };
    if parts.is_empty() {
        key
    } else {
        format!("{}+{key}", parts.join("+"))
    }
}

/// [`validate_spec`] avec message dans la langue de
/// l'interface ; français strictement inchangé.
pub fn validate_spec_lang(spec: &str, en: bool) -> Result<Binding, &'static str> {
    if !en {
        return validate_spec(spec);
    }
    let binding = parse_binding(spec).ok_or(
        "Shortcut not recognized: one key, or Shift+/Ctrl+/Alt+ followed by a key (e.g. Shift+Right)",
    )?;
    if binding.ctrl && binding.alt {
        return Err("Ctrl+Alt types characters (AltGr): choose another combination");
    }
    if is_reserved(&binding) {
        return Err("Shortcut reserved for menus (Ctrl+O, Ctrl+Q, Escape, F1, F10…): choose another one");
    }
    Ok(binding)
}

/// Résout un événement clavier en nom d'action du dispatch
/// principal, ou `None` (touche laissée tranquille).
pub fn resolve(event: &KeyEvent, custom: &CustomShortcuts) -> Option<&'static str> {
    if event.meta {
        return None;
    }
    let key = event_key(event.key)?;
    if key == Key::F(1) {
        return Some("help");
    }
    // F11 plein écran façon Nami (F reste aussi valable).
    if key == Key::F(11) && !event.ctrl && !event.alt && !event.shift {
        return Some("fullscreen");
    }
    if event.ctrl {
        if event.alt {
            // AltGr tape des caractères : rien, sauf [ et ]
            // vitesse (exigés sur AZERTY) et les bouclages
            // de pistes façon Nami Ctrl+Alt+V/S/A, sans Maj.
            // Sur AZERTY, AltGr+A tape « æ » : les deux
            // formes valent bouclage audio, comme les formes
            // de la rangée chiffres pour les tailles.
            return match key {
                Key::Char('[') => Some("speed-down"),
                Key::Char(']') => Some("speed-up"),
                Key::Char('v') if !event.shift => Some("cycle-video"),
                Key::Char('s') if !event.shift => Some("cycle-sub"),
                Key::Char('a' | 'æ') if !event.shift => {
                    Some("cycle-audio")
                }
                // Mode musique manuel façon Nami
                // Ctrl+Alt+M ; sur AZERTY AltGr+M tape
                // « µ », les deux formes valent bascule.
                Key::Char('m' | 'µ') if !event.shift => {
                    Some("music-mode")
                }
                _ => None,
            };
        }
        let reserved = match key {
            Key::Char('o') => Some(if event.shift { "open-new-window" } else { "open" }),
            // Ctrl+U ouvrir une URL, façon Nami.
            Key::Char('u') if !event.shift => Some("open-url"),
            Key::Char('q') => Some("quit"),
            Key::Char('w') => Some("close"),
            // Maj+Ctrl+M mini-lecteur façon Nami ;
            // Ctrl+M garde « réduire la fenêtre ».
            Key::Char('m') => Some(if event.shift { "mini" } else { "minimize" }),
            Key::Char('i') => Some("inspector"),
            Key::Char('l') => Some("logs"),
            Key::Char('j') => Some("goto"),
            Key::Char('h') => Some("history"),
            // Maj+Ctrl+S réglages rapides façon Nami ;
            // Ctrl+S garde la capture d'écran.
            Key::Char('s') => Some(if event.shift {
                "quick-settings"
            } else {
                "screenshot"
            }),
            // Maj+Ctrl+P playlist, Maj+Ctrl+K raccourcis,
            // façon Nami.
            Key::Char('p') if event.shift => Some("playlist-toggle"),
            Key::Char('k') if event.shift => Some("shortcuts"),
            Key::Char('f') => Some(if event.shift { "video-filters" } else { "fullscreen" }),
            Key::Char('g') if event.shift => Some("audio-filters"),
            Key::Char(',') => Some("settings"),
            // Coller façon IINA : ouvre le contenu du
            // presse-papiers. Dans un champ texte, la
            // touche est consommée par le champ avant
            // d'arriver ici (collage texte natif gardé).
            Key::Char('v') if !event.shift => Some("paste"),
            // Tailles de fenêtre façon Nami : Ctrl+0/1/2
            // moitié/taille réelle/double, Ctrl+3
            // ajustement à l'écran, Ctrl+-/Ctrl+= plus
            // petit/plus grand (×1/1,1 et ×1,1). Formes
            // AZERTY de la rangée chiffres acceptées
            // (à & é "), aucun menu ajouté.
            Key::Char('0' | 'à') if !event.shift => {
                Some("window-half")
            }
            Key::Char('1' | '&') if !event.shift => {
                Some("window-actual")
            }
            Key::Char('2' | 'é') if !event.shift => {
                Some("window-double")
            }
            Key::Char('3' | '"') if !event.shift => {
                Some("window-fit-screen")
            }
            Key::Char('-') => Some("window-smaller"),
            Key::Char('=' | '+') => Some("window-bigger"),
            // Ctrl+D façon navigateur : favori du média
            // en cours, même dispatch que le menu Lecture.
            // Répétition ignorée : maintenir Ctrl+D ne
            // bascule qu'une fois, jamais en rafale.
            Key::Char('d') if !event.shift && !event.repeat => {
                Some("favorite-current")
            }
            _ => None,
        };
        if reserved.is_some() {
            return reserved;
        }
        // Ctrl+autre touche : un raccourci personnalisé peut
        // l'utiliser (ex. Ctrl+N), sinon rien.
        for (binding, action) in custom.actions() {
            if binding.matches(event, key) {
                return Some(action);
            }
        }
        return None;
    }
    for (binding, action) in custom.actions() {
        if binding.matches(event, key) {
            return Some(action);
        }
    }
    if event.alt {
        return None;
    }
    // Touches simples intégrées (comportement historique,
    // Maj ignorée sauf flèches déjà captées ci-dessus par
    // les raccourcis personnalisés).
    Some(match key {
        Key::Space => "pause",
        // O façon IINA : heure actuelle en OSD
        // (Ctrl+O reste « ouvrir », comme Cmd+O).
        Key::Char('o') => "show-time",
        Key::Char('f') => "fullscreen",
        Key::Left => "back",
        Key::Right => "forward",
        Key::Up => "vol-up",
        Key::Down => "vol-down",
        Key::Escape => "escape",
        Key::Char('m') => "mute",
        Key::Char('[') => "speed-down",
        Key::Char(']') => "speed-up",
        Key::Char('=') => "speed-reset",
        Key::Char('p') => "mini",
        Key::Char('h') => "history",
        Key::Char(',') => "settings",
        Key::Char('l') => "playlist",
        Key::Char('s') => "screenshot",
        // r/R façon mpv/IINA : monter/descendre les
        // sous-titres (Maj distingue, comme mpv).
        Key::Char('r') => if event.shift { "sub-pos-down" } else { "sub-pos-up" },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(key: &str) -> KeyEvent<'_> {
        KeyEvent { key, ctrl: false, shift: false, alt: false, meta: false, repeat: false }
    }
    fn defaults() -> CustomShortcuts {
        CustomShortcuts::from_specs(DEFAULTS.map(|(_, v)| v))
    }

    #[test]
    fn defauts_iina() {
        let c = defaults();
        assert_eq!(resolve(&ev(" "), &c), Some("pause"));
        assert_eq!(resolve(&ev("f"), &c), Some("fullscreen"));
        assert_eq!(resolve(&ev("F"), &c), Some("fullscreen"));
        // Le trou corrigé : Maj+Droite/Gauche = épisode
        // suivant/précédent, plus un seek.
        let mut e = ev("Right");
        e.shift = true;
        assert_eq!(resolve(&e, &c), Some("next"));
        let mut e = ev("Left");
        e.shift = true;
        assert_eq!(resolve(&e, &c), Some("prev"));
        // Flèches simples : seek inchangé.
        assert_eq!(resolve(&ev("Right"), &c), Some("forward"));
        assert_eq!(resolve(&ev("Left"), &c), Some("back"));
        assert_eq!(resolve(&ev("PageDown"), &c), Some("chapter-next"));
        assert_eq!(resolve(&ev("PageUp"), &c), Some("chapter-prev"));
        assert_eq!(resolve(&ev("m"), &c), Some("mute"));
        assert_eq!(resolve(&ev("s"), &c), Some("screenshot"));
        assert_eq!(resolve(&ev("r"), &c), Some("sub-pos-up"));
        let mut e = ev("R");
        e.shift = true;
        assert_eq!(resolve(&e, &c), Some("sub-pos-down"));
    }

    #[test]
    fn profil_mpv() {
        // Profil « Façon mpv » des Réglages : > et <, tapés
        // avec Maj sur AZERTY.
        let c = CustomShortcuts::from_specs(
            ["Espace", "F", ">", "<", "PageDown", "PageUp", "M", "S"]);
        let mut e = ev(">");
        e.shift = true;
        assert_eq!(resolve(&e, &c), Some("next"));
        assert_eq!(resolve(&ev("<"), &c), Some("prev"));
        // Maj+Droite redevient un seek dans ce profil.
        let mut e = ev("Right");
        e.shift = true;
        assert_eq!(resolve(&e, &c), Some("forward"));
    }

    #[test]
    fn personnalise_remplace_integre() {
        let c = CustomShortcuts::from_specs(
            ["K", "F", "N", "B", "PageDown", "PageUp", "M", "S"]);
        assert_eq!(resolve(&ev("k"), &c), Some("pause"));
        // Espace reste pause (touche intégrée), N/B naviguent.
        assert_eq!(resolve(&ev(" "), &c), Some("pause"));
        assert_eq!(resolve(&ev("n"), &c), Some("next"));
        assert_eq!(resolve(&ev("b"), &c), Some("prev"));
        // Ctrl+lettre libre : utilisable en personnalisé.
        let c = CustomShortcuts::from_specs(
            ["Espace", "F", "Ctrl+N", "Ctrl+B", "PageDown", "PageUp", "M", "S"]);
        let mut e = ev("n");
        e.ctrl = true;
        assert_eq!(resolve(&e, &c), Some("next"));
        assert_eq!(resolve(&ev("n"), &c), None);
    }

    #[test]
    fn reserves_et_systeme() {
        let c = defaults();
        let mut e = ev("o");
        e.ctrl = true;
        assert_eq!(resolve(&e, &c), Some("open"));
        e.shift = true;
        assert_eq!(resolve(&e, &c), Some("open-new-window"));
        // AltGr / Alt / Meta : rien ne se déclenche.
        let mut e = ev("o");
        e.ctrl = true;
        e.alt = true;
        assert_eq!(resolve(&e, &c), None);
        let mut e = ev("o");
        e.alt = true;
        assert_eq!(resolve(&e, &c), None);
        let mut e = ev("o");
        e.meta = true;
        assert_eq!(resolve(&e, &c), None);
        // [ et ] via AltGr AZERTY : vitesse, seule exception.
        let mut e = ev("[");
        e.ctrl = true;
        e.alt = true;
        assert_eq!(resolve(&e, &c), Some("speed-down"));
        assert_eq!(resolve(&ev("F1"), &c), Some("help"));
        assert_eq!(resolve(&ev("Escape"), &c), Some("escape"));
        // Ctrl+D favori ; Ctrl+Maj+D reste libre.
        let mut e = ev("d");
        e.ctrl = true;
        assert_eq!(resolve(&e, &c), Some("favorite-current"));
        e.shift = true;
        assert_eq!(resolve(&e, &c), None);
        // CapsLock : « D » sans Maj reste Ctrl+D, et la
        // répétition maintenue ne rebascule pas.
        let mut e = ev("D");
        e.ctrl = true;
        assert_eq!(resolve(&e, &c), Some("favorite-current"));
        e.repeat = true;
        assert_eq!(resolve(&e, &c), None);
        // AltGr+D : rien, comme tout Ctrl+Alt hors [ ] et
        // bouclages de pistes façon Nami.
        let mut e = ev("d");
        e.ctrl = true;
        e.alt = true;
        assert_eq!(resolve(&e, &c), None);
        // Bouclages de pistes Ctrl+Alt+V/S/A façon Nami,
        // forme AZERTY « æ » pour l'audio, Maj refusée,
        // Ctrl+V coller et Ctrl+S capture intacts.
        for (key, action) in [
            ("v", "cycle-video"), ("s", "cycle-sub"),
            ("a", "cycle-audio"), ("æ", "cycle-audio"),
            ("m", "music-mode"), ("µ", "music-mode"),
        ] {
            let mut e = ev(key);
            e.ctrl = true;
            e.alt = true;
            assert_eq!(resolve(&e, &c), Some(action), "{key}");
            e.shift = true;
            assert_eq!(resolve(&e, &c), None, "Maj+{key}");
        }
        let mut e = ev("v");
        e.ctrl = true;
        assert_eq!(resolve(&e, &c), Some("paste"));
        // Ctrl inconnu : rien (pas de repli sur la lettre).
        let mut e = ev("x");
        e.ctrl = true;
        assert_eq!(resolve(&e, &c), None);
    }

    #[test]
    fn raccourcis_nami_alignes_sans_regression() {
        let c = defaults();
        let ctrl = |key: &'static str, shift: bool| {
            let mut e = ev(key);
            e.ctrl = true;
            e.shift = shift;
            resolve(&e, &c)
        };
        // Alignés Nami.
        assert_eq!(ctrl("u", false), Some("open-url"));
        assert_eq!(ctrl("s", true), Some("quick-settings"));
        assert_eq!(ctrl("p", true), Some("playlist-toggle"));
        assert_eq!(ctrl("m", true), Some("mini"));
        assert_eq!(ctrl("k", true), Some("shortcuts"));
        assert_eq!(ctrl(",", false), Some("settings"));
        // Tailles de fenêtre façon Nami, formes AZERTY
        // de la rangée chiffres comprises, Maj+chiffre
        // libre, personnalisé réservé refusé.
        assert_eq!(ctrl("0", false), Some("window-half"));
        assert_eq!(ctrl("1", false), Some("window-actual"));
        assert_eq!(ctrl("2", false), Some("window-double"));
        assert_eq!(ctrl("3", false), Some("window-fit-screen"));
        assert_eq!(ctrl("à", false), Some("window-half"));
        assert_eq!(ctrl("&", false), Some("window-actual"));
        assert_eq!(ctrl("é", false), Some("window-double"));
        assert_eq!(ctrl("\"", false), Some("window-fit-screen"));
        assert_eq!(ctrl("-", false), Some("window-smaller"));
        assert_eq!(ctrl("=", false), Some("window-bigger"));
        assert_eq!(ctrl("+", true), Some("window-bigger"));
        assert_eq!(ctrl("1", true), None);
        for spec in ["Ctrl+0", "Ctrl+1", "Ctrl+2", "Ctrl+3",
                     "Ctrl+-", "Ctrl+=", "Ctrl++"] {
            assert!(validate_spec(spec).is_err(), "{spec}");
        }
        // Un ancien personnalisé sur Ctrl+1 retombe sur
        // son défaut, jamais volé en silence ni mort.
        let c2 = CustomShortcuts::from_specs(
            ["Ctrl+1", "F", "Maj+Droite", "Maj+Gauche",
             "PageDown", "PageUp", "M", "S"]);
        let mut e = ev("1");
        e.ctrl = true;
        assert_eq!(resolve(&e, &c2), Some("window-actual"));
        assert_eq!(resolve(&ev(" "), &c2), Some("pause"));
        assert_eq!(ctrl("i", false), Some("inspector"));
        assert_eq!(resolve(&ev("F11"), &c), Some("fullscreen"));
        // Sans régression : formes sans Maj inchangées,
        // espace et flèches de base intactes.
        assert_eq!(ctrl("s", false), Some("screenshot"));
        assert_eq!(ctrl("m", false), Some("minimize"));
        assert_eq!(ctrl("o", false), Some("open"));
        assert_eq!(resolve(&ev(" "), &c), Some("pause"));
        assert_eq!(resolve(&ev("Right"), &c), Some("forward"));
        assert_eq!(resolve(&ev("Left"), &c), Some("back"));
        assert_eq!(resolve(&ev("Up"), &c), Some("vol-up"));
        assert_eq!(resolve(&ev("Down"), &c), Some("vol-down"));
        // Formes libres pour un raccourci personnalisé.
        assert!(validate_spec("Ctrl+P").is_ok());
        assert!(validate_spec("Ctrl+K").is_ok());
        assert!(validate_spec("Maj+Ctrl+U").is_ok());
    }

    #[test]
    fn integres_historiques() {
        let c = defaults();
        for (key, action) in [
            ("o", "show-time"), ("O", "show-time"),
            ("Up", "vol-up"), ("Down", "vol-down"),
            ("[", "speed-down"), ("]", "speed-up"), ("=", "speed-reset"),
            ("p", "mini"), ("h", "history"), (",", "settings"),
            ("l", "playlist"),
        ] {
            assert_eq!(resolve(&ev(key), &c), Some(action), "{key}");
        }
        assert_eq!(resolve(&ev("x"), &c), None);
        assert_eq!(resolve(&ev(""), &c), None);
    }

    #[test]
    fn analyse_formes() {
        assert_eq!(parse_binding("Maj+Droite"),
            Some(Binding { key: Key::Right, ctrl: false, shift: true, alt: false }));
        assert_eq!(parse_binding(" shift + right "),
            Some(Binding { key: Key::Right, ctrl: false, shift: true, alt: false }));
        assert_eq!(parse_binding("Échap").unwrap().key, Key::Escape);
        assert_eq!(parse_binding("PageSuivante").unwrap().key, Key::PageDown);
        assert_eq!(parse_binding("F5").unwrap().key, Key::F(5));
        assert_eq!(parse_binding("+").unwrap().key, Key::Char('+'));
        assert_eq!(parse_binding("Ctrl++"),
            Some(Binding { key: Key::Char('+'), ctrl: true, shift: false, alt: false }));
        for bad in ["", "  ", "Maj+", "Maj+Maj+N", "Ctrl+Ctrl+O", "Super+N",
                    "F13", "F0", "Bonjour", "Maj", "Ctrl", "a b"] {
            assert_eq!(parse_binding(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn validation_et_conflits() {
        assert!(validate_spec("N").is_ok());
        assert!(validate_spec("Maj+Droite").is_ok());
        assert!(validate_spec("Ctrl+N").is_ok());
        assert!(validate_spec("Ctrl+Alt+P").is_err());
        assert!(validate_spec("Ctrl+G").is_ok());
        assert!(validate_spec("Maj+Ctrl+D").is_ok());
        assert!(validate_spec("Maj+Ctrl+G").is_err());
        for reserved in ["Ctrl+O", "Ctrl+Q", "Ctrl+D", "Ctrl+U", "Échap", "F1", "F10", "Maj+F10", "F11", "Maj+Ctrl+S", "Maj+Ctrl+P", "Maj+Ctrl+M", "Maj+Ctrl+K", "Ctrl+,", "Ctrl+I", "Ctrl+0", "Ctrl+1", "Ctrl+2", "Ctrl+3", "Ctrl+-", "Ctrl+=", "Ctrl++"] {
            assert!(validate_spec(reserved).is_err(), "{reserved}");
        }
        assert!(validate_spec("n'importe quoi").is_err());
        // Ctrl+F10 n'est pas intercepté par les menus : libre.
        assert!(validate_spec("Ctrl+F10").is_ok());
        // Ancien fichier de réglages avec F10 : repli sur le
        // défaut, jamais une touche morte en silence.
        let custom = CustomShortcuts::from_specs(
            ["F10", "F", "Maj+Droite", "Maj+Gauche",
             "PageDown", "PageUp", "M", "S"]);
        assert_eq!(custom.play_pause.key, Key::Space);
        let n = parse_binding("N").unwrap();
        assert!(conflicts(&n, &parse_binding("Maj+N").unwrap()));
        assert!(conflicts(&n, &parse_binding("n").unwrap()));
        assert!(!conflicts(&n, &parse_binding("Ctrl+N").unwrap()));
        assert!(!conflicts(&parse_binding("Droite").unwrap(),
                            &parse_binding("Maj+Droite").unwrap()));
    }

    #[test]
    fn defauts_alignes_sur_les_champs_reglages() {
        // Les 8 ids/défauts doivent exister tels quels dans
        // la catégorie Configuration mpv des Réglages, sinon
        // affiché resterait sans effet (le trou d'origine).
        let prefs = crate::panels::Preferences::default();
        for (id, defaut) in DEFAULTS {
            assert_eq!(prefs.field(id).and_then(|f| f.as_text()), Some(defaut), "{id}");
        }
    }

    #[test]
    fn champ_invalide_retombe_sur_defaut() {
        let c = CustomShortcuts::from_specs(
            ["", "??", "Maj+Droite", "Maj+Gauche", "PageDown", "PageUp", "M", "S"]);
        assert_eq!(resolve(&ev(" "), &c), Some("pause"));
        assert_eq!(resolve(&ev("f"), &c), Some("fullscreen"));
    }

    #[test]
    fn affichage_anglais_sans_toucher_au_stocke() {
        // Défauts : anglais façon IINA, français inchangé.
        for (fr, en) in [("Espace", "Space"), ("Maj+Droite", "Shift+Right"),
                         ("Maj+Gauche", "Shift+Left"), ("F", "F"),
                         ("PageDown", "PageDown"), ("Maj+Ctrl+S", "Shift+Ctrl+S"),
                         ("Alt+Haut", "Alt+Up"), ("Échap", "Escape"),
                         ("Début", "Home"), ("Fin", "End"), (">", ">"),
                         ("ctrl++", "Ctrl++"), ("k", "K")] {
            assert_eq!(display_spec(fr, true), en, "{fr}");
            assert_eq!(display_spec(fr, false), fr, "{fr}");
        }
        // Illisible : tel quel, jamais inventé.
        assert_eq!(display_spec("Bonjour", true), "Bonjour");
        // Saisie anglaise ou libre : forme stockée canonique
        // unique, relue à l'identique dans les deux langues.
        for saisie in ["shift + right", "Shift+Right", "Maj+Droite"] {
            let b = validate_spec_lang(saisie, true).unwrap();
            assert_eq!(canonical_spec(&b), "Maj+Droite");
            assert_eq!(display_spec(&canonical_spec(&b), true), "Shift+Right");
        }
        assert_eq!(canonical_spec(&validate_spec_lang("space", true).unwrap()), "Espace");
        // Erreurs anglaises, français inchangé.
        assert!(validate_spec_lang("n'importe quoi", true).unwrap_err().starts_with("Shortcut not recognized"));
        assert!(validate_spec_lang("Ctrl+O", true).unwrap_err().contains("reserved for menus"));
        assert!(validate_spec_lang("Ctrl+Alt+P", true).unwrap_err().contains("AltGr"));
        // Aller-retour complet des 8 défauts et ordre des
        // modificateurs indifférent à la saisie.
        for (_, defaut) in DEFAULTS {
            let en = display_spec(defaut, true);
            let relu = validate_spec_lang(&en, true).unwrap();
            assert_eq!(canonical_spec(&relu), defaut, "{defaut} via {en}");
        }
        // Maj+Ctrl+K est réservé (raccourcis façon Nami) :
        // l'aller-retour d'ordre des modificateurs se
        // prouve sur une combinaison libre.
        for saisie in ["Ctrl+Shift+N", "Shift+Ctrl+N", "ctrl + shift + n"] {
            assert_eq!(canonical_spec(&validate_spec_lang(saisie, true).unwrap()), "Maj+Ctrl+N");
        }
        assert_eq!(display_spec("", true), "");
        assert!(validate_spec_lang("  ", true).is_err());
        assert!(validate_spec_lang("n'importe quoi", false).unwrap_err().starts_with("Raccourci non reconnu"));
    }
}
