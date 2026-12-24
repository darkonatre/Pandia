//! Navigation des menus façon IINA : état pur et testable.
//!
//! Avant ce module, un sous-menu remplaçait la liste du menu
//! dans le même panneau : pas de cascade visible, pas de
//! retour, aucune navigation au clavier. Ici, une pile de
//! niveaux (menu, sous-menu, sous-sous-menu…) porte la
//! sélection de chaque niveau ; la souris (survol/clic) et le
//! clavier (flèches, Entrée, Échap, début/fin, tabulation,
//! première lettre) agissent sur le même état, donc restent
//! cohérents. L'interface ne fait qu'afficher les deux
//! derniers niveaux côte à côte et renvoyer les gestes.
//!
//! Règles, comme les menus natifs macOS/Windows :
//! - haut/bas sautent séparateurs et éléments grisés, et
//!   bouclent aux extrémités ;
//! - droite ouvre le sous-menu de l'élément sélectionné
//!   (premier élément actif sélectionné), gauche le referme
//!   en gardant la sélection du parent ; au premier niveau,
//!   gauche/droite sur une feuille ne font rien quand
//!   il n'y a qu'un menu (menu unique plat façon Nami) ;
//! - Entrée ouvre un parent ou valide une feuille ;
//! - Échap referme d'abord le sous-menu, puis le menu ;
//! - survoler un parent ouvre sa cascade sans y sélectionner
//!   d'élément, survoler une feuille ou un grisé referme la
//!   cascade ; cliquer un grisé le signale sans fermer.

use crate::menus::{Menu, MenuItem};

/// Touche de navigation, déjà normalisée par l'interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
    Home,
    End,
    /// Tabulation (Maj+Tab = sens inverse).
    Tab { shift: bool },
    /// Saut de page (10 éléments actifs, borné sans boucle).
    PageUp,
    PageDown,
    /// Première lettre tapée : saut à l'élément suivant qui
    /// commence par cette lettre, comme les menus natifs.
    Char(char),
}

/// Ce que l'appelant doit faire après un geste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuOutcome {
    /// État mis à jour, rien d'autre (réafficher).
    None,
    /// Fermer tout le menu.
    Close,
    /// Valider cette feuille (id du registre `actions.rs`),
    /// menu à fermer avant le dispatch.
    Activate(String),
    /// Élément grisé cliqué : afficher sa raison, menu ouvert.
    Disabled(String),
}

/// Un niveau ouvert : le menu de famille ou un sous-menu.
#[derive(Clone, Debug)]
pub struct MenuLevel {
    pub title: String,
    pub items: Vec<MenuItem>,
    /// Élément sélectionné, toujours actif et non séparateur,
    /// ou `None` (menu fraîchement ouvert à la souris).
    pub selected: Option<usize>,
    /// Id de l'élément parent qui a ouvert ce niveau
    /// (`None` pour le menu de famille) : permet de
    /// retrouver la cascade dans un instantané de menus
    /// rafraîchi, même si la sélection du parent a été
    /// effacée entre-temps (clic sur un grisé).
    pub parent_id: Option<String>,
}

/// État complet d'un menu ouvert : toutes les familles (pour
/// changer de famille au clavier sans reconstruire le
/// contexte, coches cohérentes) et la pile des niveaux.
///
/// Le menu contextuel du clic droit (context_menu.rs) vit
/// dans la même liste, en dernier, mais il est autonome :
/// gauche/droite sur une feuille ne changent pas de famille,
/// Échap referme d'abord la cascade puis le menu, et son
/// ancre (point du clic) suit l'état pour que le panneau
/// reste au curseur après un rafraîchissement. Survoler la
/// barre de menus bascule sur la famille visée et rend la
/// navigation normale.
#[derive(Clone, Debug)]
pub struct MenuNav {
    menus: Vec<Menu>,
    family: usize,
    levels: Vec<MenuLevel>,
    context: bool,
    /// Menu de ligne playlist/historique (sous-ensemble du
    /// contextuel) : l'interface distingue son clic droit
    /// extérieur (sidebar = fermer, vidéo = menu vidéo).
    row_context: bool,
    /// Menu chemin du titre (sous-ensemble du contextuel) :
    /// l'interface sait que le bouton titre est déplié.
    title_context: bool,
    anchor: Option<(f32, f32)>,
}

fn selectable(item: &MenuItem) -> bool {
    item.enabled && !item.separator
}

fn first_selectable(items: &[MenuItem]) -> Option<usize> {
    items.iter().position(selectable)
}

fn last_selectable(items: &[MenuItem]) -> Option<usize> {
    items.iter().rposition(selectable)
}

/// Sélection restaurée après rafraîchissement d'un niveau :
/// même clé stable, sinon même id actif, sinon actif le
/// plus proche
/// de l'ancien index (à partir de lui vers le bas, puis
/// vers le haut), `None` si rien n'était sélectionné ou
/// si plus rien n'est actif.
fn restore_selection(
    items: &[MenuItem],
    selected_key: Option<&str>,
    selected_id: Option<&str>,
    old_index: Option<usize>,
) -> Option<usize> {
    let old_index = old_index?;
    // Clé stable d'abord : les ids positionnels
    // (audio.peripherique.N) changent de cible quand la
    // liste bouge, la clé suit l'élément réel.
    if let Some(key) = selected_key {
        if let Some(pos) = items.iter().position(|item| {
            item.stable_key.as_deref() == Some(key) && selectable(item)
        }) {
            return Some(pos);
        }
    }
    if let Some(id) = selected_id {
        if let Some(pos) = items
            .iter()
            .position(|item| item.id == id && selectable(item))
        {
            return Some(pos);
        }
    }
    (old_index..items.len())
        .find(|&i| selectable(&items[i]))
        .or_else(|| {
            (0..old_index.min(items.len()))
                .rev()
                .find(|&i| selectable(&items[i]))
        })
}

impl MenuNav {
    /// Ouvre la famille `family` sans sélection (ouverture à
    /// la souris : la première flèche bas sélectionne le
    /// premier élément actif). `None` si la famille n'existe
    /// pas ou s'il n'y a aucun menu.
    pub fn open(menus: Vec<Menu>, family: usize) -> Option<Self> {
        let menu = menus.get(family)?;
        let level = MenuLevel {
            title: menu.label.clone(),
            items: menu.items.clone(),
            selected: None,
            parent_id: None,
        };
        Some(Self {
            menus,
            family,
            levels: vec![level],
            context: false,
            row_context: false,
            title_context: false,
            anchor: None,
        })
    }

    /// Ouvre le menu contextuel du clic droit : il est
    /// cherché par id dans la liste (familles + contextuel),
    /// sans sélection (ouverture à la souris), ancré au point
    /// du clic. `None` si le menu contextuel est absent de
    /// l'instantané.
    pub fn open_context(menus: Vec<Menu>, anchor: (f32, f32)) -> Option<Self> {
        Self::open_context_id(
            menus,
            anchor,
            crate::context_menu::CONTEXT_MENU_ID,
            false,
            false,
        )
    }

    /// Ouvre le menu contextuel d'une ligne playlist ou
    /// historique : même autonomie que le menu vidéo
    /// (gauche/droite ne changent pas de famille, Échap
    /// ferme, ancre au clic), cherché par son id propre.
    pub fn open_row_context(
        menus: Vec<Menu>,
        anchor: (f32, f32),
    ) -> Option<Self> {
        Self::open_context_id(
            menus,
            anchor,
            crate::context_menu::ROW_CONTEXT_MENU_ID,
            true,
            false,
        )
    }

    /// Ouvre le menu chemin du titre : même autonomie que
    /// les autres menus ancrés (gauche/droite ne changent
    /// pas de famille, Échap ferme, ancre sous le titre),
    /// cherché par son id propre.
    pub fn open_title_context(
        menus: Vec<Menu>,
        anchor: (f32, f32),
    ) -> Option<Self> {
        Self::open_context_id(
            menus,
            anchor,
            crate::context_menu::TITLE_PATH_MENU_ID,
            false,
            true,
        )
    }

    fn open_context_id(
        menus: Vec<Menu>,
        anchor: (f32, f32),
        id: &str,
        row_context: bool,
        title_context: bool,
    ) -> Option<Self> {
        let family = menus.iter().position(|menu| menu.id == id)?;
        let menu = &menus[family];
        let level = MenuLevel {
            title: menu.label.clone(),
            items: menu.items.clone(),
            selected: None,
            parent_id: None,
        };
        Some(Self {
            menus,
            family,
            levels: vec![level],
            context: true,
            row_context,
            title_context,
            anchor: Some(anchor),
        })
    }

    /// Menu contextuel du clic droit actuellement affiché ?
    pub fn is_context(&self) -> bool {
        self.context
    }

    /// Menu de ligne playlist/historique actuellement affiché ?
    pub fn is_row_context(&self) -> bool {
        self.row_context
    }

    /// Menu chemin du titre actuellement affiché ?
    pub fn is_title_context(&self) -> bool {
        self.title_context
    }

    /// Point du clic droit qui a ouvert le menu contextuel
    /// (coordonnées fenêtre), `None` pour un menu de famille.
    pub fn anchor(&self) -> Option<(f32, f32)> {
        self.anchor
    }

    /// Sélectionne le premier élément actif du niveau courant
    /// (ouverture au clavier, ex. F10).
    pub fn select_first(&mut self) {
        if let Some(level) = self.levels.last_mut() {
            level.selected = first_selectable(&level.items);
        }
    }

    pub fn family(&self) -> usize {
        self.family
    }

    pub fn family_label(&self) -> &str {
        &self.menus[self.family].label
    }

    pub fn depth(&self) -> usize {
        self.levels.len()
    }

    pub fn level(&self, index: usize) -> Option<&MenuLevel> {
        self.levels.get(index)
    }

    /// Premier niveau affiché : l'interface montre au plus
    /// deux panneaux côte à côte (parent + cascade), les
    /// niveaux plus profonds font glisser la fenêtre.
    pub fn visible_start(&self) -> usize {
        self.levels.len().saturating_sub(2)
    }

    fn current(&self) -> &MenuLevel {
        self.levels.last().expect("un menu ouvert a un niveau")
    }

    fn selected_item(&self) -> Option<&MenuItem> {
        let level = self.current();
        level.selected.and_then(|i| level.items.get(i))
    }

    /// Change de famille en gardant le même instantané de
    /// menus. `select_first` pour le clavier, sinon aucune
    /// sélection (survol de la barre de menus).
    pub fn switch_to_family(&mut self, family: usize, select_first: bool) -> bool {
        let Some(menu) = self.menus.get(family) else { return false };
        // Basculer sur une famille depuis le menu contextuel
        // (survol de la barre) rend la navigation normale et
        // oublie l'ancre du clic droit.
        if menu.id != crate::context_menu::CONTEXT_MENU_ID
            && menu.id != crate::context_menu::ROW_CONTEXT_MENU_ID
            && menu.id != crate::context_menu::TITLE_PATH_MENU_ID
        {
            self.context = false;
            self.row_context = false;
            self.title_context = false;
            self.anchor = None;
        }
        self.family = family;
        self.levels = vec![MenuLevel {
            title: menu.label.clone(),
            items: menu.items.clone(),
            selected: if select_first { first_selectable(&menu.items) } else { None },
            parent_id: None,
        }];
        true
    }

    pub fn switch_to_label(&mut self, label: &str, select_first: bool) -> bool {
        match self.menus.iter().position(|m| m.label == label) {
            Some(family) => self.switch_to_family(family, select_first),
            None => false,
        }
    }

    /// Remplace l'instantané de menus par un plus frais
    /// (ex. périphérique audio branché/débranché ou coche
    /// déplacée, menu ouvert) sans casser la navigation :
    /// même famille (par id), même pile de cascades (parents
    /// retrouvés par id), sélection de chaque niveau
    /// retrouvée par id si l'élément existe encore et reste
    /// actif ; sinon sélection portée sur l'actif le plus
    /// proche de l'ancien index (jamais un grisé ni un
    /// séparateur). Un parent disparu referme proprement
    /// les niveaux en dessous. `false` si la famille
    /// courante n'existe plus dans le nouvel instantané
    /// (état alors inchangé, à l'appelant de fermer).
    pub fn refresh_menus(&mut self, menus: Vec<Menu>) -> bool {
        let family_id = self.menus[self.family].id.clone();
        let Some(family) = menus.iter().position(|m| m.id == family_id) else {
            return false;
        };
        // Parents ouverts (par id, indépendamment de la
        // sélection qui a pu être effacée) et sélections
        // (clé stable, id, ancien index) : les index et les
        // ids positionnels audio.peripherique.N bougent
        // quand la liste change, la clé stable suit
        // l'élément réel, le repli par proximité couvre le
        // reste.
        let parent_ids: Vec<Option<String>> =
            self.levels.iter().map(|level| level.parent_id.clone()).collect();
        let selected_ids: Vec<Option<String>> = self
            .levels
            .iter()
            .map(|level| {
                level
                    .selected
                    .and_then(|i| level.items.get(i))
                    .map(|item| item.id.clone())
            })
            .collect();
        let selected_keys: Vec<Option<String>> = self
            .levels
            .iter()
            .map(|level| {
                level
                    .selected
                    .and_then(|i| level.items.get(i))
                    .and_then(|item| item.stable_key.clone())
            })
            .collect();
        let old_selections: Vec<Option<usize>> =
            self.levels.iter().map(|level| level.selected).collect();
        let depth = self.levels.len();

        let mut levels: Vec<MenuLevel> = Vec::with_capacity(depth);
        let root = &menus[family];
        levels.push(MenuLevel {
            title: root.label.clone(),
            items: root.items.clone(),
            selected: restore_selection(
                &root.items,
                selected_keys[0].as_deref(),
                selected_ids[0].as_deref(),
                old_selections[0],
            ),
            parent_id: None,
        });
        for level_index in 1..depth {
            let Some(parent_id) = parent_ids[level_index].as_deref() else {
                break;
            };
            let Some(parent) = levels[level_index - 1]
                .items
                .iter()
                .find(|item| item.id == parent_id && !item.submenu.is_empty())
                .cloned()
            else {
                break;
            };
            levels.push(MenuLevel {
                title: parent.label.clone(),
                selected: restore_selection(
                    &parent.submenu,
                    selected_keys[level_index].as_deref(),
                    selected_ids[level_index].as_deref(),
                    old_selections[level_index],
                ),
                parent_id: Some(parent_id.to_string()),
                items: parent.submenu,
            });
        }
        self.menus = menus;
        self.family = family;
        self.levels = levels;
        true
    }

    fn switch_family_by(&mut self, delta: isize) {
        // Le cycle clavier ne visite que les familles de la
        // barre : le menu contextuel, présent dans la liste
        // après un rafraîchissement, n'est jamais une famille
        // suivante/précédente.
        let families: Vec<usize> = self
            .menus
            .iter()
            .enumerate()
            .filter(|(_, menu)| {
                menu.id != crate::context_menu::CONTEXT_MENU_ID
                    && menu.id != crate::context_menu::ROW_CONTEXT_MENU_ID
                    && menu.id != crate::context_menu::TITLE_PATH_MENU_ID
            })
            .map(|(index, _)| index)
            .collect();
        if families.len() <= 1 {
            // Menu unique plat : gauche/droite sur une
            // feuille ne réinitialisent pas la sélection.
            return;
        }
        let Some(current) = families.iter().position(|&i| i == self.family) else {
            return;
        };
        let next = (current as isize + delta).rem_euclid(families.len() as isize) as usize;
        self.switch_to_family(families[next], true);
    }

    /// Ouvre le sous-menu de l'élément sélectionné du niveau
    /// courant. `select_first` au clavier, pas à la souris.
    fn open_selected_submenu(&mut self, select_first: bool) -> bool {
        let Some(item) = self.selected_item() else { return false };
        if !selectable(item) || item.submenu.is_empty() {
            return false;
        }
        let level = MenuLevel {
            title: item.label.clone(),
            selected: if select_first {
                first_selectable(&item.submenu)
            } else {
                None
            },
            parent_id: Some(item.id.clone()),
            items: item.submenu.clone(),
        };
        self.levels.push(level);
        true
    }

    fn move_selection(&mut self, delta: isize) {
        let level = self.levels.last_mut().expect("un menu ouvert a un niveau");
        let count = level.items.len();
        if count == 0 {
            level.selected = None;
            return;
        }
        let start = match level.selected {
            Some(i) => i as isize,
            // Aucune sélection : bas part du premier, haut du
            // dernier, comme les menus natifs.
            None if delta > 0 => -1,
            None => count as isize,
        };
        for step in 1..=count as isize {
            let index = (start + delta * step).rem_euclid(count as isize) as usize;
            if selectable(&level.items[index]) {
                level.selected = Some(index);
                return;
            }
        }
        level.selected = None;
    }

    fn move_page(&mut self, delta: isize) {
        let level = self.levels.last_mut().expect("un menu ouvert a un niveau");
        let actives: Vec<usize> = level
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| selectable(item))
            .map(|(i, _)| i)
            .collect();
        if actives.is_empty() {
            level.selected = None;
            return;
        }
        let current = level
            .selected
            .and_then(|sel| actives.iter().position(|&i| i == sel))
            .map(|pos| pos as isize)
            .unwrap_or(if delta > 0 { -1 } else { actives.len() as isize });
        let next = (current + delta).clamp(0, actives.len() as isize - 1) as usize;
        level.selected = Some(actives[next]);
    }

    fn type_ahead(&mut self, typed: char) {
        let wanted = fold_char(typed);
        let level = self.levels.last_mut().expect("un menu ouvert a un niveau");
        let count = level.items.len();
        if count == 0 {
            return;
        }
        let start = level.selected.map(|i| i as isize).unwrap_or(-1);
        for step in 1..=count as isize {
            let index = (start + step).rem_euclid(count as isize) as usize;
            let item = &level.items[index];
            if selectable(item)
                && item
                    .label
                    .chars()
                    .find(|c| c.is_alphanumeric())
                    .is_some_and(|c| fold_char(c) == wanted)
            {
                level.selected = Some(index);
                return;
            }
        }
    }

    /// Une touche de navigation. Le menu reste ouvert sauf
    /// `Close` (Échap au premier niveau) et `Activate`.
    pub fn handle_key(&mut self, key: MenuKey) -> MenuOutcome {
        match key {
            MenuKey::Down => self.move_selection(1),
            MenuKey::Up => self.move_selection(-1),
            MenuKey::Tab { shift } => self.move_selection(if shift { -1 } else { 1 }),
            MenuKey::Home => {
                let level = self.levels.last_mut().expect("niveau");
                level.selected = first_selectable(&level.items);
            }
            MenuKey::End => {
                let level = self.levels.last_mut().expect("niveau");
                level.selected = last_selectable(&level.items);
            }
            MenuKey::Char(c) => self.type_ahead(c),
            MenuKey::PageDown => self.move_page(10),
            MenuKey::PageUp => self.move_page(-10),
            MenuKey::Right => {
                if !self.open_selected_submenu(true)
                    && self.levels.len() == 1
                    && !self.context
                {
                    // Feuille (ou rien) au premier niveau :
                    // famille suivante, comme la barre macOS.
                    // Menu contextuel : autonome, rien ne se
                    // passe (pas de famille à changer).
                    self.switch_family_by(1);
                }
            }
            MenuKey::Left => {
                if self.levels.len() > 1 {
                    self.levels.pop();
                } else if !self.context {
                    self.switch_family_by(-1);
                }
            }
            MenuKey::Escape => {
                if self.levels.len() > 1 {
                    self.levels.pop();
                } else {
                    return MenuOutcome::Close;
                }
            }
            MenuKey::Enter => {
                if self.open_selected_submenu(true) {
                    // Parent validé : sa cascade s'ouvre.
                } else if let Some(item) = self.selected_item() {
                    if selectable(item) {
                        return MenuOutcome::Activate(item.id.clone());
                    }
                }
            }
        }
        MenuOutcome::None
    }

    /// Survol d'un élément d'un panneau visible (`panel` 0 =
    /// panneau de gauche, 1 = cascade). Le survol pilote la
    /// même sélection que le clavier : parent survolé =
    /// cascade ouverte, feuille ou grisé survolé = cascade
    /// refermée.
    pub fn hover_visible(&mut self, panel: usize, index: usize) {
        let level_index = self.visible_start() + panel;
        let Some(level) = self.levels.get(level_index) else { return };
        let Some(item) = level.items.get(index) else { return };
        let (enabled, separator, has_submenu) =
            (item.enabled, item.separator, !item.submenu.is_empty());
        if separator {
            // Séparateur survolé : inerte, sélection et
            // cascade inchangées (menus natifs).
            return;
        }
        if !enabled {
            self.levels.truncate(level_index + 1);
            self.levels[level_index].selected = None;
            return;
        }
        self.levels.truncate(level_index + 1);
        self.levels[level_index].selected = Some(index);
        if has_submenu {
            // Cascade (r)ouverte sans sélection dedans : le
            // pointeur est sur le parent, pas encore dedans.
            self.open_selected_submenu(false);
        }
    }

    /// Ce survol refermerait-il une cascade ouverte ? Sert au
    /// délai d'intention côté interface : viser la cascade en
    /// diagonale traverse les lignes voisines du parent, la
    /// fermeture attend 300 ms comme les menus natifs.
    pub fn hover_would_close(&self, panel: usize, index: usize) -> bool {
        let level_index = self.visible_start() + panel;
        if self.levels.len() <= level_index + 1 {
            return false;
        }
        match self.levels.get(level_index).and_then(|l| l.items.get(index)) {
            Some(item) => !(selectable(item) && !item.submenu.is_empty()),
            None => false,
        }
    }

    /// Clic sur un élément d'un panneau visible.
    pub fn click_visible(&mut self, panel: usize, index: usize) -> MenuOutcome {
        let level_index = self.visible_start() + panel;
        let Some(item) = self
            .levels
            .get(level_index)
            .and_then(|level| level.items.get(index))
        else {
            return MenuOutcome::None;
        };
        // Valeurs possédées extraites avant de muter la pile.
        let (id, enabled, separator, has_submenu) = (
            item.id.clone(),
            item.enabled,
            item.separator,
            !item.submenu.is_empty(),
        );
        if separator {
            return MenuOutcome::None;
        }
        if !enabled {
            // Grisé cliqué : signalé, menu et cascade
            // restent ouverts tels quels.
            self.levels[level_index].selected = None;
            return MenuOutcome::Disabled(id);
        }
        self.levels.truncate(level_index + 1);
        self.levels[level_index].selected = Some(index);
        if has_submenu {
            self.open_selected_submenu(false);
            MenuOutcome::None
        } else {
            MenuOutcome::Activate(id)
        }
    }
}

/// Minuscule sans accent, pour la recherche par première
/// lettre (« É » tapé trouve « Édition », « e » aussi).
fn fold_char(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'à' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' | 'œ' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ÿ' => 'y',
        'æ' => 'a',
        other => other,
    }
}

/// Position de la cascade : à droite du panneau parent si la
/// fenêtre le permet, sinon à sa gauche, sinon plaquée dans
/// la fenêtre (chevauchement assumé plutôt que hors écran).
/// `desired_y` aligne la cascade sur la ligne du parent ;
/// le résultat est borné dans la fenêtre. Toute valeur non
/// finie retombe sur la marge : jamais de panneau perdu.
pub fn cascade_position(
    window_w: f32,
    window_h: f32,
    parent_x: f32,
    parent_w: f32,
    desired_y: f32,
    panel_w: f32,
    panel_h: f32,
    margin: f32,
) -> (f32, f32) {
    let sane = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
    let margin = sane(margin, 8.0).max(0.0);
    let window_w = sane(window_w, panel_w + 2.0 * margin).max(0.0);
    let window_h = sane(window_h, panel_h + 2.0 * margin).max(0.0);
    let parent_x = sane(parent_x, margin);
    let parent_w = sane(parent_w, 0.0).max(0.0);
    let panel_w = sane(panel_w, 0.0).max(0.0);
    let panel_h = sane(panel_h, 0.0).max(0.0);
    let gap = 4.0;
    let right = parent_x + parent_w + gap;
    let left = parent_x - gap - panel_w;
    let x = if right + panel_w <= window_w - margin {
        right
    } else if left >= margin {
        left
    } else {
        (window_w - margin - panel_w).clamp(margin, (window_w - margin).max(margin))
    };
    let max_y = (window_h - margin - panel_h).max(margin);
    let y = sane(desired_y, margin).clamp(margin, max_y);
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menus::{build_menus, MenuContext};

    fn item(id: &str, label: &str) -> MenuItem {
        MenuItem {
            id: id.into(),
            stable_key: None,
            label: label.into(),
            shortcut: None,
            enabled: true,
            checked: None,
            submenu: Vec::new(),
            separator: false,
        }
    }
    fn disabled(id: &str, label: &str) -> MenuItem {
        MenuItem { enabled: false, ..item(id, label) }
    }
    fn separator(id: &str) -> MenuItem {
        MenuItem { enabled: false, separator: true, label: String::new(), ..item(id, "") }
    }
    fn parent(id: &str, label: &str, submenu: Vec<MenuItem>) -> MenuItem {
        MenuItem { submenu, ..item(id, label) }
    }
    fn menus() -> Vec<Menu> {
        vec![
            Menu {
                id: "lecture".into(),
                label: "Lecture".into(),
                items: vec![
                    item("lecture.pause", "Mettre en pause"),
                    separator("lecture.sep"),
                    disabled("lecture.grise", "Grisé"),
                    parent("lecture.playlist", "Liste de lecture", vec![
                        disabled("lecture.playlist.aucun", "Aucun élément"),
                        item("lecture.playlist.1", "Épisode 1"),
                        item("lecture.playlist.2", "Épisode 2"),
                    ]),
                    item("lecture.capture", "Capture"),
                ],
            },
            Menu {
                id: "video".into(),
                label: "Vidéo".into(),
                items: vec![item("video.plein_ecran", "Plein écran")],
            },
        ]
    }
    fn open() -> MenuNav {
        MenuNav::open(menus(), 0).expect("famille 0")
    }
    fn selected(nav: &MenuNav) -> Option<usize> {
        nav.level(nav.depth() - 1).and_then(|l| l.selected)
    }

    #[test]
    fn fleches_sautent_grises_et_separateurs() {
        let mut nav = open();
        assert_eq!(selected(&nav), None);
        nav.handle_key(MenuKey::Down);
        assert_eq!(selected(&nav), Some(0), "bas depuis rien = premier actif");
        nav.handle_key(MenuKey::Down);
        assert_eq!(selected(&nav), Some(3), "séparateur et grisé sautés");
        nav.handle_key(MenuKey::Down);
        assert_eq!(selected(&nav), Some(4));
        nav.handle_key(MenuKey::Down);
        assert_eq!(selected(&nav), Some(0), "boucle en bas");
        nav.handle_key(MenuKey::Up);
        assert_eq!(selected(&nav), Some(4), "boucle en haut");
        // Haut depuis aucune sélection = dernier actif.
        let mut nav = open();
        nav.handle_key(MenuKey::Up);
        assert_eq!(selected(&nav), Some(4));
        nav.handle_key(MenuKey::Home);
        assert_eq!(selected(&nav), Some(0));
        nav.handle_key(MenuKey::End);
        assert_eq!(selected(&nav), Some(4));
        nav.handle_key(MenuKey::Tab { shift: true });
        assert_eq!(selected(&nav), Some(3));
    }

    #[test]
    fn droite_ouvre_gauche_referme_echap_par_niveau() {
        let mut nav = open();
        nav.handle_key(MenuKey::Down);
        nav.handle_key(MenuKey::Down); // parent playlist
        nav.handle_key(MenuKey::Right);
        assert_eq!(nav.depth(), 2);
        assert_eq!(selected(&nav), Some(1), "premier actif du sous-menu, grisé sauté");
        nav.handle_key(MenuKey::Down);
        assert_eq!(selected(&nav), Some(2));
        // Échap referme d'abord le sous-menu, sélection parent gardée.
        assert_eq!(nav.handle_key(MenuKey::Escape), MenuOutcome::None);
        assert_eq!(nav.depth(), 1);
        assert_eq!(selected(&nav), Some(3));
        // Rouvrir puis gauche : même retour.
        nav.handle_key(MenuKey::Right);
        assert_eq!(nav.depth(), 2);
        nav.handle_key(MenuKey::Left);
        assert_eq!(nav.depth(), 1);
        assert_eq!(selected(&nav), Some(3));
        // Échap au premier niveau ferme tout.
        assert_eq!(nav.handle_key(MenuKey::Escape), MenuOutcome::Close);
    }

    #[test]
    fn entree_parent_ouvre_feuille_valide() {
        let mut nav = open();
        assert_eq!(nav.handle_key(MenuKey::Enter), MenuOutcome::None, "rien de sélectionné");
        nav.handle_key(MenuKey::Down);
        assert_eq!(
            nav.handle_key(MenuKey::Enter),
            MenuOutcome::Activate("lecture.pause".into())
        );
        let mut nav = open();
        nav.handle_key(MenuKey::End);
        nav.handle_key(MenuKey::Up); // parent
        assert_eq!(nav.handle_key(MenuKey::Enter), MenuOutcome::None);
        assert_eq!(nav.depth(), 2, "Entrée sur un parent ouvre sa cascade");
        nav.handle_key(MenuKey::Down);
        assert_eq!(
            nav.handle_key(MenuKey::Enter),
            MenuOutcome::Activate("lecture.playlist.2".into())
        );
    }

    #[test]
    fn gauche_droite_feuille_change_de_famille() {
        let mut nav = open();
        nav.handle_key(MenuKey::Down); // feuille pause
        nav.handle_key(MenuKey::Right);
        assert_eq!(nav.family_label(), "Vidéo");
        assert_eq!(selected(&nav), Some(0), "premier actif sélectionné au clavier");
        nav.handle_key(MenuKey::Right);
        assert_eq!(nav.family_label(), "Lecture", "boucle des familles");
        nav.handle_key(MenuKey::Left);
        assert_eq!(nav.family_label(), "Vidéo");
        // Dans un sous-menu, droite sur une feuille ne change rien.
        let mut nav = open();
        nav.handle_key(MenuKey::Down);
        nav.handle_key(MenuKey::Down);
        nav.handle_key(MenuKey::Right);
        nav.handle_key(MenuKey::Right);
        assert_eq!(nav.depth(), 2);
        assert_eq!(nav.family_label(), "Lecture");
    }

    #[test]
    fn survol_coherent_avec_clavier() {
        let mut nav = open();
        // Survol du parent : cascade ouverte, rien sélectionné dedans.
        nav.hover_visible(0, 3);
        assert_eq!(nav.depth(), 2);
        assert_eq!(selected(&nav), None);
        // Le clavier prend le relais dans la cascade.
        nav.handle_key(MenuKey::Down);
        assert_eq!(selected(&nav), Some(1));
        // Survol d'une feuille du panneau parent : cascade fermée.
        nav.hover_visible(0, 4);
        assert_eq!(nav.depth(), 1);
        assert_eq!(selected(&nav), Some(4));
        // Survol d'un grisé : cascade fermée, sélection effacée.
        nav.hover_visible(0, 3);
        assert_eq!(nav.depth(), 2);
        nav.hover_visible(0, 2);
        assert_eq!(nav.depth(), 1);
        assert_eq!(selected(&nav), None);
        // Survol dans la cascade puis Entrée : même id qu'au clic.
        nav.hover_visible(0, 3);
        nav.hover_visible(1, 2);
        assert_eq!(selected(&nav), Some(2));
        assert_eq!(
            nav.handle_key(MenuKey::Enter),
            MenuOutcome::Activate("lecture.playlist.2".into())
        );
        // Index hors bornes : ignoré, aucun panic.
        nav.hover_visible(9, 9);
        nav.hover_visible(0, 99);
    }

    #[test]
    fn clic_parent_feuille_grise_separateur() {
        let mut nav = open();
        assert_eq!(nav.click_visible(0, 3), MenuOutcome::None);
        assert_eq!(nav.depth(), 2, "clic parent = cascade ouverte, menu ouvert");
        assert_eq!(
            nav.click_visible(1, 1),
            MenuOutcome::Activate("lecture.playlist.1".into())
        );
        let mut nav = open();
        assert_eq!(
            nav.click_visible(0, 2),
            MenuOutcome::Disabled("lecture.grise".into()),
            "grisé cliqué signalé, pas validé"
        );
        assert_eq!(nav.click_visible(0, 1), MenuOutcome::None, "séparateur inerte");
        assert_eq!(nav.click_visible(0, 99), MenuOutcome::None);
        // Cascade ouverte : clic grisé du parent et survol
        // séparateur la laissent ouverte.
        let mut nav = open();
        nav.hover_visible(0, 3);
        assert_eq!(nav.depth(), 2);
        assert_eq!(
            nav.click_visible(0, 2),
            MenuOutcome::Disabled("lecture.grise".into())
        );
        assert_eq!(nav.depth(), 2, "grisé cliqué : cascade gardée");
        nav.hover_visible(0, 1);
        assert_eq!(nav.depth(), 2, "séparateur survolé : cascade gardée");
    }

    #[test]
    fn premiere_lettre_cycle_et_accents() {
        let mut nav = open();
        nav.handle_key(MenuKey::Char('l'));
        assert_eq!(selected(&nav), Some(3), "Liste de lecture");
        nav.handle_key(MenuKey::Char('c'));
        assert_eq!(selected(&nav), Some(4), "Capture");
        nav.handle_key(MenuKey::Char('m'));
        assert_eq!(selected(&nav), Some(0), "boucle jusqu'à Mettre en pause");
        // Lettre sans correspondance : sélection inchangée.
        nav.handle_key(MenuKey::Char('z'));
        assert_eq!(selected(&nav), Some(0));
        // Dans le sous-menu, « e » trouve « Épisode » et cycle.
        nav.hover_visible(0, 3);
        nav.handle_key(MenuKey::Char('e'));
        assert_eq!(selected(&nav), Some(1));
        nav.handle_key(MenuKey::Char('é'));
        assert_eq!(selected(&nav), Some(2));
    }

    #[test]
    fn pages_bornees_sans_boucle() {
        let mut nav = open();
        nav.handle_key(MenuKey::PageDown);
        assert_eq!(selected(&nav), Some(4), "page depuis rien = dernier actif (menu court)");
        nav.handle_key(MenuKey::PageDown);
        assert_eq!(selected(&nav), Some(4), "borné en bas, pas de boucle");
        nav.handle_key(MenuKey::PageUp);
        assert_eq!(selected(&nav), Some(0));
        nav.handle_key(MenuKey::PageUp);
        assert_eq!(selected(&nav), Some(0), "borné en haut");
    }

    #[test]
    fn survol_qui_refermerait_la_cascade() {
        let mut nav = open();
        assert!(!nav.hover_would_close(0, 4), "pas de cascade ouverte");
        nav.hover_visible(0, 3);
        assert!(nav.hover_would_close(0, 4), "feuille voisine : fermeture à différer");
        assert!(nav.hover_would_close(0, 2), "grisé voisin : idem");
        assert!(!nav.hover_would_close(0, 3), "le parent lui-même ne ferme pas");
        assert!(!nav.hover_would_close(1, 1), "dans la cascade : ne ferme pas");
        assert!(!nav.hover_would_close(0, 99), "hors bornes : inerte");
    }

    #[test]
    fn menu_sans_element_actif() {
        let edition = vec![Menu {
            id: "edition".into(),
            label: "Édition".into(),
            items: vec![disabled("edition.annuler", "Annuler"), separator("edition.sep")],
        }];
        let mut nav = MenuNav::open(edition, 0).expect("famille");
        nav.handle_key(MenuKey::Down);
        assert_eq!(selected(&nav), None);
        assert_eq!(nav.handle_key(MenuKey::Enter), MenuOutcome::None);
        assert_eq!(nav.handle_key(MenuKey::Escape), MenuOutcome::Close);
        assert!(MenuNav::open(Vec::new(), 0).is_none());
        assert!(MenuNav::open(menus(), 99).is_none());
    }

    #[test]
    fn trois_niveaux_fenetre_visible_glisse() {
        let trois = vec![Menu {
            id: "a".into(),
            label: "A".into(),
            items: vec![parent("a.b", "B", vec![
                parent("a.b.c", "C", vec![item("a.b.c.d", "D")]),
            ])],
        }];
        let mut nav = MenuNav::open(trois, 0).expect("famille");
        nav.select_first();
        nav.handle_key(MenuKey::Right);
        nav.handle_key(MenuKey::Right);
        assert_eq!(nav.depth(), 3);
        assert_eq!(nav.visible_start(), 1, "panneaux B + C affichés");
        assert_eq!(nav.handle_key(MenuKey::Escape), MenuOutcome::None);
        assert_eq!(nav.depth(), 2);
        assert_eq!(nav.visible_start(), 0);
    }

    #[test]
    fn geometrie_cascade() {
        // Fenêtre large : à droite du parent, alignée sur sa ligne.
        let (x, y) = cascade_position(1920.0, 1080.0, 12.0, 340.0, 200.0, 340.0, 300.0, 8.0);
        assert_eq!((x, y), (356.0, 200.0));
        // Parent à droite : cascade retournée à gauche.
        let (x, _) = cascade_position(1000.0, 800.0, 640.0, 340.0, 100.0, 340.0, 300.0, 8.0);
        assert_eq!(x, 296.0);
        // Fenêtre étroite (état vide 560) : plaquée dans la fenêtre.
        let (x, y) = cascade_position(560.0, 440.0, 12.0, 340.0, 400.0, 340.0, 300.0, 8.0);
        assert_eq!(x, 212.0);
        assert_eq!(y, 132.0, "bornée en bas");
        // Valeurs aberrantes : jamais hors écran ni NaN.
        let (x, y) = cascade_position(f32::NAN, f32::INFINITY, f32::NAN, -5.0, f32::NAN, 340.0, 300.0, 8.0);
        assert!(x.is_finite() && y.is_finite());
        let (x, y) = cascade_position(0.0, 0.0, 12.0, 340.0, 50.0, 340.0, 300.0, 8.0);
        assert!(x.is_finite() && y.is_finite());
    }

    #[test]
    fn menu_reel_unique_navigable() {
        // Contexte média complet : le menu unique s'ouvre, la
        // flèche bas ne tombe jamais sur un grisé/séparateur,
        // chaque parent actif ouvre une cascade non vide et
        // Échap revient au niveau parent.
        let ctx = MenuContext {
            has_media: true,
            playlist_count: 3,
            chapter_count: 2,
            recent_count: 2,
            video_track_count: 1,
            audio_track_count: 2,
            subtitle_track_count: 2,
            ..Default::default()
        };
        let all = build_menus(&ctx);
        for family in 0..all.len() {
            let mut nav = MenuNav::open(all.clone(), family).expect("famille réelle");
            for _ in 0..60 {
                nav.handle_key(MenuKey::Down);
                if let Some(i) = selected(&nav) {
                    let level = nav.level(0).expect("niveau");
                    assert!(selectable(&level.items[i]), "{} : sélection inactive", nav.family_label());
                }
            }
            // Ouvrir chaque parent actif de la famille.
            let parents: Vec<usize> = nav
                .level(0)
                .expect("niveau")
                .items
                .iter()
                .enumerate()
                .filter(|(_, it)| selectable(it) && !it.submenu.is_empty())
                .map(|(i, _)| i)
                .collect();
            for parent_index in parents {
                nav.hover_visible(0, parent_index);
                assert_eq!(nav.depth(), 2, "{} parent {parent_index}", nav.family_label());
                assert!(!nav.level(1).expect("cascade").items.is_empty());
                assert_eq!(nav.handle_key(MenuKey::Escape), MenuOutcome::None);
                assert_eq!(nav.depth(), 1);
            }
            assert_eq!(nav.handle_key(MenuKey::Escape), MenuOutcome::Close);
        }
    }

    fn audio_menus(devices: &[(&str, &str, bool)]) -> Vec<Menu> {
        let mut submenu = vec![
            MenuItem { checked: Some(false), ..item("audio.peripherique.defaut", "Par défaut") },
            separator("audio.peripherique.sep"),
        ];
        for (index, (stable, label, checked)) in devices.iter().enumerate() {
            // Id positionnel comme le vrai menu, clé stable =
            // nom du périphérique.
            submenu.push(MenuItem {
                checked: Some(*checked),
                stable_key: Some(stable.to_string()),
                ..item(&format!("audio.peripherique.{}", index + 1), label)
            });
        }
        vec![
            Menu {
                id: "audio".into(),
                label: "Audio".into(),
                items: vec![
                    disabled("audio.grise", "Grisé"),
                    parent("audio.peripherique", "Périphérique de sortie", submenu),
                    item("audio.muet", "Muet"),
                ],
            },
            Menu {
                id: "video".into(),
                label: "Vidéo".into(),
                items: vec![item("video.plein_ecran", "Plein écran")],
            },
        ]
    }

    #[test]
    fn refresh_menu_ouvert_cascade_coche_et_selection() {
        // Cascade périphériques ouverte, Casque sélectionné
        // et coché ; un périphérique se branche (ajouté en
        // tête, index décalés) et la coche passe dessus.
        let mut nav = MenuNav::open(
            audio_menus(&[
                ("dev.haut_parleurs", "Haut-parleurs", false),
                ("dev.casque", "Casque", true),
            ]),
            0,
        )
        .expect("famille audio");
        nav.hover_visible(0, 1);
        nav.hover_visible(1, 3);
        assert_eq!(nav.depth(), 2);
        assert_eq!(selected(&nav), Some(3));

        assert!(nav.refresh_menus(audio_menus(&[
            ("dev.nouveau", "Nouveau casque", true),
            ("dev.haut_parleurs", "Haut-parleurs", false),
            ("dev.casque", "Casque", false),
        ])));
        assert_eq!(nav.family_label(), "Audio");
        assert_eq!(nav.depth(), 2, "cascade toujours ouverte");
        assert_eq!(nav.level(0).expect("racine").selected, Some(1), "parent gardé");
        let cascade = nav.level(1).expect("cascade");
        assert_eq!(cascade.title, "Périphérique de sortie");
        assert_eq!(cascade.items.len(), 5);
        assert_eq!(cascade.items[2].checked, Some(true), "coche déplacée");
        assert_eq!(cascade.items[4].checked, Some(false));
        assert_eq!(
            cascade.selected,
            Some(4),
            "sélection suit le périphérique Casque (clé stable) malgré ids positionnels décalés"
        );
        // Navigation toujours fonctionnelle après refresh.
        nav.handle_key(MenuKey::Up);
        assert_eq!(selected(&nav), Some(3));
        assert_eq!(nav.handle_key(MenuKey::Escape), MenuOutcome::None);
        assert_eq!(nav.depth(), 1);
    }

    #[test]
    fn refresh_selection_retiree_ou_grisee_plus_proche_actif() {
        let mut nav = MenuNav::open(
            audio_menus(&[
                ("dev.a", "A", false),
                ("dev.b", "B", true),
                ("dev.c", "C", false),
            ]),
            0,
        )
        .expect("famille audio");
        nav.hover_visible(0, 1);
        nav.hover_visible(1, 3); // B
        // B débranché : sélection sur l'actif le plus proche
        // de l'ancien index, jamais séparateur/grisé.
        assert!(nav.refresh_menus(audio_menus(&[
            ("dev.a", "A", false),
            ("dev.c", "C", true),
        ])));
        let cascade = nav.level(1).expect("cascade");
        assert_eq!(cascade.selected, Some(3), "C prend la place");
        assert_eq!(cascade.items[3].stable_key.as_deref(), Some("dev.c"));
        // Tous les périphériques disparaissent : il reste
        // « Par défaut », sélection retombe dessus.
        assert!(nav.refresh_menus(audio_menus(&[])));
        let cascade = nav.level(1).expect("cascade");
        assert_eq!(cascade.selected, Some(0));
        assert!(selectable(&cascade.items[0]));
    }

    #[test]
    fn refresh_sans_selection_parent_disparu_famille_disparue() {
        // Ouverture souris sans sélection dans la cascade,
        // puis clic grisé racine (sélection effacée, cascade
        // gardée) : le refresh ne sélectionne rien de force
        // et garde la cascade.
        let mut nav = MenuNav::open(
            audio_menus(&[("dev.a", "A", true)]),
            0,
        )
        .expect("famille audio");
        nav.hover_visible(0, 1);
        assert_eq!(
            nav.click_visible(0, 0),
            MenuOutcome::Disabled("audio.grise".into())
        );
        assert_eq!(nav.depth(), 2);
        assert!(nav.refresh_menus(audio_menus(&[
            ("dev.a", "A", false),
            ("dev.b", "B", true),
        ])));
        assert_eq!(nav.depth(), 2, "cascade gardée malgré sélection effacée");
        assert_eq!(nav.level(0).expect("racine").selected, None);
        assert_eq!(nav.level(1).expect("cascade").selected, None);

        // Parent disparu du nouvel instantané : cascade
        // refermée proprement, famille gardée.
        let sans_parent = vec![Menu {
            id: "audio".into(),
            label: "Audio".into(),
            items: vec![item("audio.muet", "Muet")],
        }];
        assert!(nav.refresh_menus(sans_parent));
        assert_eq!(nav.depth(), 1);
        assert_eq!(nav.family_label(), "Audio");

        // Famille disparue : refus, état inchangé.
        let autre = vec![Menu {
            id: "video".into(),
            label: "Vidéo".into(),
            items: vec![item("video.plein_ecran", "Plein écran")],
        }];
        assert!(!nav.refresh_menus(autre));
        assert_eq!(nav.family_label(), "Audio");
        assert_eq!(nav.depth(), 1);
    }

    fn context_menus() -> Vec<Menu> {
        let ctx = MenuContext {
            has_media: true,
            playlist_count: 2,
            audio_track_count: 1,
            subtitle_track_count: 1,
            ..MenuContext::default()
        };
        let mut menus = build_menus(&ctx);
        menus.push(crate::context_menu::context_menu_from_menus(&menus));
        menus
    }

    #[test]
    fn contextuel_autonome_echap_et_cascade() {
        let mut nav =
            MenuNav::open_context(context_menus(), (640.0, 360.0)).expect("contextuel");
        assert!(nav.is_context());
        assert_eq!(nav.anchor(), Some((640.0, 360.0)));
        assert_eq!(nav.family_label(), "Menu");
        assert_eq!(selected(&nav), None, "ouverture souris sans sélection");
        // Bas sélectionne la première action (pause), droite
        // et gauche sur une feuille ne changent pas de
        // famille et ne réinitialisent rien.
        nav.handle_key(MenuKey::Down);
        assert_eq!(selected(&nav), Some(0));
        assert_eq!(nav.handle_key(MenuKey::Right), MenuOutcome::None);
        assert!(nav.is_context());
        assert_eq!(selected(&nav), Some(0));
        assert_eq!(nav.handle_key(MenuKey::Left), MenuOutcome::None);
        assert!(nav.is_context());
        assert_eq!(selected(&nav), Some(0));
        // Cascade sous-titre : droite l'ouvre, Échap la
        // referme d'abord, Échap ensuite ferme le menu.
        let piste = nav
            .level(0)
            .unwrap()
            .items
            .iter()
            .position(|item| item.id == "sous_titres.piste")
            .expect("piste sous-titres");
        nav.hover_visible(0, piste);
        assert_eq!(nav.depth(), 2);
        assert_eq!(nav.handle_key(MenuKey::Escape), MenuOutcome::None);
        assert_eq!(nav.depth(), 1);
        assert_eq!(nav.handle_key(MenuKey::Escape), MenuOutcome::Close);
        // Sans menu contextuel dans l'instantané : refus.
        assert!(MenuNav::open_context(menus(), (0.0, 0.0)).is_none());
    }

    #[test]
    fn contextuel_refresh_ancre_et_bascule_famille() {
        let mut nav =
            MenuNav::open_context(context_menus(), (100.0, 200.0)).expect("contextuel");
        nav.handle_key(MenuKey::Down);
        // Rafraîchissement (périphérique audio) : même menu,
        // même ancre, sélection gardée.
        assert!(nav.refresh_menus(context_menus()));
        assert!(nav.is_context());
        assert_eq!(nav.anchor(), Some((100.0, 200.0)));
        assert_eq!(selected(&nav), Some(0));
        // Survol du bouton « Menu » : bascule sur la même
        // liste ancrée en haut, ancre du clic oubliée ;
        // gauche/droite sur une feuille ne réinitialisent
        // pas la sélection (un seul menu, pas de famille).
        assert!(nav.switch_to_label("Menu", true));
        assert!(!nav.is_context());
        assert_eq!(nav.anchor(), None);
        assert_eq!(selected(&nav), Some(0));
        nav.handle_key(MenuKey::Right);
        assert_eq!(nav.family_label(), "Menu");
        assert_eq!(selected(&nav), Some(0));
        nav.handle_key(MenuKey::Left);
        assert_eq!(nav.family_label(), "Menu");
        assert_eq!(selected(&nav), Some(0));
    }

    #[test]
    fn contextuel_ligne_autonome_clavier() {
        let mut liste = menus();
        liste.push(
            crate::context_menu::playlist_row_menu(0, 3, Some(0), false, 1, true, true, true, false, None, false, &crate::context_menu::RowSubtitles::default())
                .unwrap(),
        );
        let mut nav = MenuNav::open_row_context(liste, (900.0, 200.0))
            .expect("menu de ligne");
        assert!(nav.is_context() && nav.is_row_context());
        assert_eq!(nav.anchor(), Some((900.0, 200.0)));
        // Bas saute séparateurs et grisés (Jouer ensuite en
        // cours, Monter en tête) : Lire -> Nouvelle fenêtre
        // -> Favori -> Descendre -> Retirer.
        nav.handle_key(MenuKey::Down);
        assert_eq!(nav.level(0).unwrap().selected, Some(0));
        nav.handle_key(MenuKey::Down);
        assert_eq!(nav.level(0).unwrap().selected, Some(2));
        nav.handle_key(MenuKey::Down);
        assert_eq!(nav.level(0).unwrap().selected, Some(3));
        nav.handle_key(MenuKey::Down);
        assert_eq!(nav.level(0).unwrap().selected, Some(6));
        nav.handle_key(MenuKey::Down);
        assert_eq!(nav.level(0).unwrap().selected, Some(8));
        // Gauche/droite autonomes : pas de famille, sélection
        // gardée ; Entrée valide l'action de ligne.
        assert_eq!(nav.handle_key(MenuKey::Right), MenuOutcome::None);
        assert_eq!(nav.handle_key(MenuKey::Left), MenuOutcome::None);
        assert!(nav.is_row_context());
        assert_eq!(nav.level(0).unwrap().selected, Some(8));
        assert_eq!(
            nav.handle_key(MenuKey::Enter),
            MenuOutcome::Activate("contexte.ligne.retirer".into())
        );
        // Échap ferme ; sans menu de ligne dans l'instantané,
        // refus net plutôt qu'un menu vidéo à la place.
        let mut nav2 = MenuNav::open_row_context(
            {
                let mut m = menus();
                m.push(
                    crate::context_menu::history_row_menu(0, 1, true, false, false, "Historique").unwrap(),
                );
                m
            },
            (0.0, 0.0),
        )
        .expect("menu historique");
        assert_eq!(nav2.handle_key(MenuKey::Escape), MenuOutcome::Close);
        assert!(MenuNav::open_row_context(menus(), (0.0, 0.0)).is_none());
        // Survoler une famille bascule et rend la navigation
        // normale (plus contextuel, plus ancre).
        let mut nav3 = MenuNav::open_row_context(
            {
                let mut m = menus();
                m.push(
                    crate::context_menu::playlist_row_menu(1, 2, None, false, 1, true, true, true, false, None, false, &crate::context_menu::RowSubtitles::default())
                        .unwrap(),
                );
                m
            },
            (10.0, 10.0),
        )
        .expect("menu de ligne");
        assert!(nav3.switch_to_label("Lecture", false));
        assert!(!nav3.is_context() && !nav3.is_row_context());
        assert_eq!(nav3.anchor(), None);
    }

    #[test]
    fn menu_chemin_titre_autonome_clavier() {
        let mut liste = menus();
        let cible = crate::context_menu::title_path_target(
            r"D:\films\film.mkv").unwrap();
        liste.push(crate::context_menu::title_path_menu(&cible));
        let mut nav = MenuNav::open_title_context(
            liste, (12.0, 44.0)).expect("menu chemin");
        assert!(nav.is_context() && nav.is_title_context());
        assert!(!nav.is_row_context());
        assert_eq!(nav.anchor(), Some((12.0, 44.0)));
        // Bas : fichier, dossier, racine, copie (séparateur
        // sauté) ; gauche/droite autonomes, Entrée valide.
        for attendu in [0, 1, 2, 4] {
            nav.handle_key(MenuKey::Down);
            assert_eq!(nav.level(0).unwrap().selected,
                Some(attendu));
        }
        assert_eq!(nav.handle_key(MenuKey::Right),
            MenuOutcome::None);
        assert_eq!(nav.handle_key(MenuKey::Left),
            MenuOutcome::None);
        assert!(nav.is_title_context());
        assert_eq!(nav.handle_key(MenuKey::Enter),
            MenuOutcome::Activate("contexte.titre.copier".into()));
        // Absent de l'instantané : refus, jamais un autre
        // menu ancré à la place. Bascule famille normale.
        assert!(MenuNav::open_title_context(
            menus(), (0.0, 0.0)).is_none());
        let mut liste = menus();
        liste.push(crate::context_menu::title_path_menu(&cible));
        let mut nav = MenuNav::open_title_context(
            liste, (12.0, 44.0)).unwrap();
        assert!(nav.switch_to_label("Lecture", false));
        assert!(!nav.is_context() && !nav.is_title_context());
        assert_eq!(nav.anchor(), None);
    }
}
