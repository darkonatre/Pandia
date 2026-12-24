//! Configuration mpv façon Nami : fichiers `mpv.conf` et
//! `input.conf` dans le dossier de données Pandia, sous
//! `mpv/`. Valeurs et comportement seuls repris de la
//! référence, code refait en Rust. Aucun fichier
//! utilisateur n'est effacé : absent = vide, écriture
//! atomique, dossier créé seulement à l'enregistrement
//! ou à l'ouverture du dossier.

use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    crate::settings::Settings::data_dir().join("mpv")
}
pub fn mpv_conf_path() -> PathBuf {
    config_dir().join("mpv.conf")
}
pub fn input_conf_path() -> PathBuf {
    config_dir().join("input.conf")
}

/// Lit un fichier de configuration : absent = vide,
/// autre erreur propagée et dite à l'écran.
pub fn read_or_empty(path: &std::path::Path) -> std::io::Result<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

/// Enregistre les deux fichiers atomiquement. Si le
/// second échoue, le premier déjà écrit reste entier :
/// jamais de fichier tronqué, erreur dite.
pub fn save_both(mpv_conf: &str, input_conf: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(config_dir())?;
    crate::atomic_write::write_atomic(&mpv_conf_path(), mpv_conf.as_bytes())?;
    crate::atomic_write::write_atomic(&input_conf_path(), input_conf.as_bytes())
}

pub fn save_input(input_conf: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(config_dir())?;
    crate::atomic_write::write_atomic(&input_conf_path(), input_conf.as_bytes())
}

/// Une entrée utilisateur de `input.conf`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyBinding {
    pub key: String,
    pub command: String,
}

/// Modèle éditable de `input.conf` : entrées utilisateur
/// et autres lignes (commentaires, vides, non reconnues)
/// conservées telles quelles à la réécriture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputConf {
    pub entries: Vec<KeyBinding>,
    pub other_lines: Vec<String>,
}

pub fn parse_input_conf(text: &str) -> InputConf {
    let mut out = InputConf::default();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            out.other_lines.push(line.to_string());
            continue;
        }
        match trimmed.split_once(char::is_whitespace) {
            Some((key, command)) if valid_key(key) && !command.trim().is_empty() => {
                let command = command.trim().to_string();
                // Même touche répétée : la dernière gagne,
                // comme mpv, sans doublon affiché.
                if let Some(existing) =
                    out.entries.iter_mut().find(|e| e.key.eq_ignore_ascii_case(key))
                {
                    existing.command = command;
                } else {
                    out.entries.push(KeyBinding {
                        key: key.to_string(),
                        command,
                    });
                }
            }
            _ => out.other_lines.push(line.to_string()),
        }
    }
    out
}

impl InputConf {
    pub fn serialize(&self) -> String {
        let mut out = String::new();
        if self.other_lines.is_empty() {
            out.push_str("# Raccourcis Pandia (input.conf)\n");
        } else {
            for line in &self.other_lines {
                out.push_str(line);
                out.push('\n');
            }
        }
        for entry in &self.entries {
            out.push_str(&entry.key);
            out.push(' ');
            out.push_str(&entry.command);
            out.push('\n');
        }
        out
    }

    /// Ajoute ou remplace la touche, retourne vrai si
    /// l'entrée est nouvelle.
    pub fn upsert(&mut self, key: &str, command: &str) -> bool {
        if let Some(existing) =
            self.entries.iter_mut().find(|e| e.key.eq_ignore_ascii_case(key))
        {
            existing.key = key.to_string();
            existing.command = command.to_string();
            false
        } else {
            self.entries.push(KeyBinding {
                key: key.to_string(),
                command: command.to_string(),
            });
            true
        }
    }

    pub fn remove(&mut self, key: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| !e.key.eq_ignore_ascii_case(key));
        self.entries.len() != before
    }
}

/// Forme de touche acceptée : modificateurs mpv
/// (Ctrl/Alt/Shift/Meta) séparés par `+`, puis un nom
/// ou un caractère, sans espace ni contrôle.
pub fn valid_key(key: &str) -> bool {
    let key = key.trim();
    if key.is_empty() || key.chars().count() > 32 {
        return false;
    }
    if key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let parts: Vec<&str> = key.split('+').collect();
    let (mods, last) = parts.split_at(parts.len() - 1);
    if last[0].is_empty()
        || !last[0].chars().all(|c| c.is_alphanumeric() || "-_[]<>.,;'/=\u{2b}".contains(c))
    {
        return false;
    }
    mods.iter().all(|m| {
        matches!(
            m.to_ascii_lowercase().as_str(),
            "ctrl" | "control" | "alt" | "shift" | "maj" | "meta" | "super"
        )
    })
}

/// Commandes mpv sûres pour le dispatch Pandia : liste
/// blanche bornée, jamais d'exécution arbitraire
/// (run, loadfile, script, chemins et réseau refusés).
/// Plusieurs commandes séparées par `;` acceptées si
/// chacune est sûre.
pub fn command_is_safe(command: &str) -> bool {
    let command = command.trim();
    if command.is_empty() || command.chars().count() > 512 {
        return false;
    }
    command.split(';').all(|part| {
        let part = part.trim();
        let mut words = part.split_whitespace();
        let Some(head) = words.next() else { return false };
        let head = head.to_ascii_lowercase();
        const SAFE: &[&str] = &[
            "seek", "cycle", "set", "add", "multiply", "show-text", "show-progress",
            "frame-step", "frame-back-step", "ab-loop", "playlist-next",
            "playlist-prev", "chapter-next", "chapter-prev", "screenshot",
            "toggle", "vf", "af", "no-osd", "osd-msg", "print-text",
        ];
        if !SAFE.contains(&head.as_str()) {
            return false;
        }
        // set/cycle/add/multiply/toggle : la propriété
        // visée passe le même filtre sûr que mpv.conf
        // (vo, osc, scripts, chemins refusés).
        if matches!(head.as_str(), "set" | "cycle" | "add" | "multiply" | "toggle") {
            let Some(property) = part.split_whitespace().nth(1) else {
                return false;
            };
            if crate::panels::parse_mpv_options(
                &format!("{property}=yes")).is_empty()
            {
                return false;
            }
        }
        // vf/af : bascule de filtres connus seulement,
        // jamais de graphe lavfi libre.
        if matches!(head.as_str(), "vf" | "af") {
            let words: Vec<&str> = part.split_whitespace().collect();
            if words.len() != 3 || words[1] != "toggle"
                || !matches!(words[2],
                    "hflip" | "vflip" | "rotate" | "crop" | "dynaudnorm")
            {
                return false;
            }
        }
        // Aucun chemin, aucune URL, aucun guillemet
        // d'échappement dans les arguments.
        !part.contains("://")
            && !part.contains('\\')
            && !part.contains('/')
            && !part.contains('"')
            && !part.contains('\'')
            && !part.chars().any(|c| c.is_control())
    })
}

/// Raccourcis mpv par défaut affichés en référence dans
/// l'éditeur (source « mpv default »), liste courte des
/// gestes usuels, jamais éditables directement.
pub const MPV_DEFAULTS: &[(&str, &str)] = &[
    ("SPACE", "cycle pause"),
    ("RIGHT", "seek 5"),
    ("LEFT", "seek -5"),
    ("UP", "add volume 5"),
    ("DOWN", "add volume -5"),
    ("PGUP", "chapter-prev"),
    ("PGDWN", "chapter-next"),
    ("f", "cycle fullscreen"),
    ("m", "cycle mute"),
    ("s", "screenshot"),
    ("q", "quit"),
    ("Ctrl+r", "seek 10; show-text Forward"),
];

/// Filtre de l'éditeur : touche ou commande contient le
/// texte, casse et accents ignorés simplement.
pub fn binding_matches(key: &str, command: &str, filter: &str) -> bool {
    let filter = filter.trim().to_lowercase();
    filter.is_empty()
        || key.to_lowercase().contains(&filter)
        || command.to_lowercase().contains(&filter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_input_conf_conserve_commentaires_et_dedup() {
        let model = parse_input_conf(
            "# mon commentaire\n\nCtrl+r seek 10\n!!! bizarre\nctrl+R seek 20 ; show-text Avance\nx cycle pause\n");
        assert_eq!(model.entries.len(), 2);
        assert_eq!(model.entries[0].command, "seek 20 ; show-text Avance");
        assert!(model.other_lines.iter().any(|l| l.contains("commentaire")));
        assert!(model.other_lines.iter().any(|l| l.contains("bizarre")));
        let text = model.serialize();
        assert!(text.contains("# mon commentaire"));
        assert!(text.contains("Ctrl+r seek 20"));
        assert_eq!(parse_input_conf(&text), model);
    }

    #[test]
    fn serialize_sans_autres_lignes_ajoute_entete() {
        let mut model = InputConf::default();
        assert!(model.upsert("Ctrl+r", "seek 10"));
        assert!(!model.upsert("ctrl+r", "seek 20"));
        assert!(model.serialize().starts_with("# Raccourcis Pandia"));
        assert!(model.remove("CTRL+R"));
        assert!(!model.remove("Ctrl+r"));
    }

    #[test]
    fn touches_et_commandes_bornees() {
        assert!(valid_key("Ctrl+Shift+r"));
        assert!(valid_key("SPACE"));
        assert!(valid_key("f"));
        assert!(!valid_key("Ctrl + r"));
        assert!(!valid_key("Foo+r"));
        assert!(!valid_key(""));
        assert!(command_is_safe("seek 10; show-text Forward"));
        assert!(command_is_safe("cycle pause"));
        assert!(!command_is_safe("run powershell"));
        assert!(!command_is_safe("loadfile http://x"));
        assert!(!command_is_safe("seek 10; quit"));
        assert!(!command_is_safe(""));
        assert!(!command_is_safe("set vo gpu"));
        assert!(!command_is_safe("set osc yes"));
        assert!(command_is_safe("set volume 80"));
        assert!(command_is_safe("vf toggle hflip"));
        assert!(!command_is_safe("vf set lavfi-complex=x"));
    }

    #[test]
    fn filtre_editeur() {
        assert!(binding_matches("Ctrl+r", "seek 10", "ctrl"));
        assert!(binding_matches("Ctrl+r", "seek 10", "SEEK"));
        assert!(!binding_matches("Ctrl+r", "seek 10", "volume"));
        assert!(binding_matches("Ctrl+r", "seek 10", "  "));
    }

    #[test]
    fn dispatch_input_conf_sur_et_converti() {
        let model = parse_input_conf(
            "Ctrl+r seek 10\nSPACE cycle pause\nx run evil\n");
        assert_eq!(command_for_event(&model, "r", true, false, false),
                   Some("seek 10".to_string()));
        assert_eq!(command_for_event(&model, " ", false, false, false),
                   Some("cycle pause".to_string()));
        assert_eq!(command_for_event(&model, "x", false, false, false), None);
        assert_eq!(mpv_key_to_spec("Shift+PGDWN"), "Maj+PageDown");
    }

    #[test]
    fn chemins_sous_dossier_mpv() {
        assert!(config_dir().ends_with("mpv"));
        assert!(mpv_conf_path().ends_with("mpv.conf"));
        assert!(input_conf_path().ends_with("input.conf"));
    }
}

/// Convertit une touche mpv (`Ctrl+r`, `SPACE`, `PGDWN`)
/// en forme Pandia analysable par le résolveur clavier.
pub fn mpv_key_to_spec(key: &str) -> String {
    key.split('+')
        .map(|part| match part.trim().to_ascii_uppercase().as_str() {
            "SHIFT" => "Maj".to_string(),
            "SPACE" => "Espace".to_string(),
            "RIGHT" => "Droite".to_string(),
            "LEFT" => "Gauche".to_string(),
            "UP" => "Haut".to_string(),
            "DOWN" => "Bas".to_string(),
            "PGUP" => "PageUp".to_string(),
            "PGDWN" | "PGDN" => "PageDown".to_string(),
            "ESC" => "Echap".to_string(),
            _ => part.trim().to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Commande input.conf sûre pour un événement clavier,
/// ou None. Les raccourcis réservés et personnalisés
/// Pandia sont résolus avant cet appel dans main.rs.
pub fn command_for_event(
    model: &InputConf,
    key: &str,
    ctrl: bool,
    shift: bool,
    alt: bool,
) -> Option<String> {
    for entry in &model.entries {
        if !command_is_safe(&entry.command) {
            continue;
        }
        let Some(binding) =
            crate::shortcuts::parse_binding(&mpv_key_to_spec(&entry.key))
        else {
            continue;
        };
        if binding.ctrl != ctrl || binding.alt != alt {
            continue;
        }
        let event_spec = {
            let mut parts: Vec<&str> = Vec::new();
            if shift { parts.push("Maj"); }
            if ctrl { parts.push("Ctrl"); }
            if alt { parts.push("Alt"); }
            let key_name = if key == " " { "Espace" } else { key };
            parts.push(key_name);
            parts.join("+")
        };
        let Some(event_binding) = crate::shortcuts::parse_binding(&event_spec)
        else {
            continue;
        };
        if binding.key != event_binding.key {
            continue;
        }
        // Caractère sans Maj explicite : Maj ignorée,
        // comme les raccourcis personnalisés Pandia.
        let shift_ok = match binding.key {
            crate::shortcuts::Key::Char(_) | crate::shortcuts::Key::Space
                if !binding.shift =>
            {
                true
            }
            _ => binding.shift == shift,
        };
        if shift_ok {
            return Some(entry.command.clone());
        }
    }
    None
}
