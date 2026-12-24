//! Version technique de Pandia, source unique lue dans
//! `Cargo.toml` à la compilation. Elle sert aux mises à
//! jour et au diagnostic ; aucune fenêtre À propos ne la
//! publie, cette surface absente de Nami ayant été purgée
//! par la règle n°1 stricte.

/// Version réelle du lecteur neuf. Toute mention technique
/// de version passe par ici, jamais par un numéro recopié.
pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_reelle_du_cargo_pas_une_copie() {
        let cargo = include_str!("../Cargo.toml");
        let declaree = cargo
            .lines()
            .find_map(|l| l.trim().strip_prefix("version = \""))
            .and_then(|r| r.strip_suffix('"'))
            .expect("version dans Cargo.toml");
        assert_eq!(current(), declaree);
        assert!(!current().is_empty());
        assert!(current()
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.'));
    }
}
