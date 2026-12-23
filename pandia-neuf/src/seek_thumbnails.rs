//! Miniatures de seek au survol de la timeline, façon
//! IINA (cahier fenetres-ecrans.md §2, menus.md Réglages
//! Interface > Miniatures : activer, cache, distants,
//! largeur).
//!
//! Principe prouvé sur le PC de Redouane le 21 déc. 2026
//! (sonde ctypes sur la libmpv embarquée, vidéo fabriquée
//! rouge/vert/bleu) : un second libmpv muet (`ao=null`,
//! aucun son, aucune fenêtre) en pause, seek exact, puis
//! rendu logiciel (`MPV_RENDER_API_TYPE_SW`, format
//! `rgb0`) dans un tampon mémoire borné — couleurs exactes
//! aux instants visés, quelques millisecondes par image.
//! Le moteur principal n'est jamais touché : ni seek, ni
//! pause, ni relance. Aucune image ne quitte la machine :
//! pas de disque, pas de réseau (sauf source distante
//! explicitement autorisée par le réglage, ouverte par ce
//! second moteur comme la lecture principale).
//!
//! Bornes anti-gel partout : un seul thread de travail,
//! dernière demande gagnante (survol rapide = annulation
//! par génération), délais d'attente bornés, cache mémoire
//! LRU borné en nombre et en octets, échecs bornés par
//! source. Tout échec retombe sur la bulle heure +
//! chapitre seule, jamais d'erreur affichée pour une
//! miniature.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Réglages Miniatures (Réglages > Interface), valeurs
/// déjà assainies : largeur en points logiques (avant
/// facteur k), bornée comme le champ de réglage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThumbnailSettings {
    pub enabled: bool,
    /// Autoriser les sources distantes (URL, UNC, lecteur
    /// réseau) : coupé par défaut comme IINA, un second
    /// moteur rouvrirait la source sur le réseau.
    pub remote: bool,
    /// Cache mémoire des miniatures déjà générées.
    pub cache: bool,
    pub width_pt: f32,
}

pub const WIDTH_MIN_PT: f32 = 100.0;
pub const WIDTH_MAX_PT: f32 = 320.0;
pub const WIDTH_DEFAULT_PT: f32 = 200.0;
/// Hauteur d'affichage maximale de la miniature dans la
/// bulle (vidéo portrait : la largeur se réduit).
pub const HEIGHT_MAX_PT: f32 = 240.0;
/// Largeur de rendu maximale en pixels physiques.
pub const RENDER_WIDTH_MAX_PX: u32 = 480;
/// Cache : nombre d'images et octets totaux maximaux.
pub const CACHE_MAX_ENTRIES: usize = 64;
pub const CACHE_MAX_BYTES: usize = 32 * 1024 * 1024;
/// Échecs consécutifs par source avant abandon pour
/// cette source (réarmé au changement de média).
pub const MAX_CONSECUTIVE_FAILURES: u32 = 3;
/// Après abandon d'une source, nouvel essai autorisé
/// passé ce délai : un échec transitoire (seek lent,
/// NAS qui tousse) ne coupe pas les miniatures jusqu'au
/// média suivant.
pub const FAILURE_COOLDOWN: Duration = Duration::from_secs(60);

impl Default for ThumbnailSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            remote: false,
            cache: true,
            width_pt: WIDTH_DEFAULT_PT,
        }
    }
}

impl ThumbnailSettings {
    pub fn sanitized(enabled: bool, remote: bool, cache: bool, width_pt: f64) -> Self {
        let width_pt = if width_pt.is_finite() {
            (width_pt as f32).clamp(WIDTH_MIN_PT, WIDTH_MAX_PT)
        } else {
            WIDTH_DEFAULT_PT
        };
        Self { enabled, remote, cache, width_pt }
    }

    /// Largeur de rendu en pixels physiques pour le
    /// facteur de proportions k courant, bornée.
    pub fn render_width_px(&self, k: f32) -> u32 {
        let k = if k.is_finite() && k > 0.0 { k } else { 1.0 };
        ((self.width_pt * k).round() as i64)
            .clamp(WIDTH_MIN_PT as i64, RENDER_WIDTH_MAX_PX as i64) as u32
    }
}

/// Source distante au sens miniature : schéma d'URL
/// (http, https, ftp, rtmp, smb…) ou chemin UNC. Les
/// lecteurs réseau mappés sont classés par l'appelant
/// (`launch::is_network_path`), qui connaît Windows.
pub fn is_remote_source(source: &str) -> bool {
    let s = source.trim();
    if s.starts_with("\\\\") || s.starts_with("//") {
        return true;
    }
    // Schéma : lettres/chiffres/+/-/. puis "://", jamais
    // une lettre de lecteur Windows ("D:\…" contient ":\"
    // sans "//", et un schéma d'une lettre est refusé).
    if let Some(pos) = s.find("://") {
        let scheme = &s[..pos];
        return scheme.len() >= 2
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    }
    false
}

/// Pas de quantification du survol, en secondes : la
/// miniature vise le centre du pas, le cache réutilise
/// la même image pendant tout le pas. Suivi en direct
/// demandé par Redouane le 22 déc. 2026 : pas resserré
/// (1 s jusqu'à 1 h, 2 s au-delà, jamais 5 s) pour que
/// l'image change au fil du déplacement de la souris,
/// le cache LRU borné et la dernière demande gagnante
/// gardant le coût maîtrisé.
pub fn bucket_step_s(duration_s: f64) -> f64 {
    if !duration_s.is_finite() || duration_s <= 3600.0 {
        1.0
    } else {
        2.0
    }
}

/// Numéro de pas pour un instant visé, borné à la durée.
pub fn bucket_of(seconds: f64, duration_s: f64) -> i64 {
    if !seconds.is_finite() || !duration_s.is_finite() || duration_s <= 0.0 {
        return 0;
    }
    let step = bucket_step_s(duration_s);
    let clamped = seconds.clamp(0.0, duration_s);
    ((clamped / step).floor() as i64).max(0)
}

/// Instant réellement demandé au second moteur : centre
/// du pas, jamais la toute fin (seek à durée exacte =
/// fin de fichier, image absente chez IINA aussi,
/// corrigé en 1.5.1).
pub fn bucket_seconds(bucket: i64, duration_s: f64) -> f64 {
    if !duration_s.is_finite() || duration_s <= 0.0 {
        return 0.0;
    }
    let step = bucket_step_s(duration_s);
    let center = (bucket.max(0) as f64 + 0.5) * step;
    center.clamp(0.0, (duration_s - 0.25).max(0.0))
}

/// Taille d'affichage dans la bulle, en points : largeur
/// réglée, hauteur selon le rapport d'image (h/l),
/// plafonnée pour les vidéos portrait (la largeur se
/// réduit alors, jamais de bulle géante).
pub fn display_size_pt(width_pt: f32, aspect_h_over_w: f32) -> (f32, f32) {
    let width_pt = if width_pt.is_finite() {
        width_pt.clamp(WIDTH_MIN_PT, WIDTH_MAX_PT)
    } else {
        WIDTH_DEFAULT_PT
    };
    let aspect = if aspect_h_over_w.is_finite() && aspect_h_over_w > 0.0 {
        aspect_h_over_w.clamp(0.2, 3.0)
    } else {
        9.0 / 16.0
    };
    let height = width_pt * aspect;
    if height <= HEIGHT_MAX_PT {
        (width_pt, height)
    } else {
        (HEIGHT_MAX_PT / aspect, HEIGHT_MAX_PT)
    }
}

/// Hauteur de rendu en pixels pour une largeur et un
/// rapport d'image source, bornée (le rendu logiciel
/// ajoute des barres noires si le rapport diffère).
pub fn render_height_px(width_px: u32, aspect_h_over_w: f32) -> u32 {
    let aspect = if aspect_h_over_w.is_finite() && aspect_h_over_w > 0.0 {
        aspect_h_over_w.clamp(0.2, 3.0)
    } else {
        9.0 / 16.0
    };
    ((width_px as f32 * aspect).round() as i64).clamp(24, RENDER_WIDTH_MAX_PX as i64) as u32
}

/// Identité d'une miniature : source, pas, largeur de
/// rendu. Même clé = même image, réutilisable.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ThumbKey {
    pub source: String,
    pub bucket: i64,
    pub width_px: u32,
    /// Transformation du moteur principal à refléter
    /// (`aspect|crop|rotation`, vide = aucune) : crop ou
    /// rotation manuels changent l'image, donc la clé.
    pub transform: String,
}

/// Normalise la transformation lue sur le moteur
/// principal : valeurs par défaut libmpv = chaîne vide,
/// clé stable tant que rien ne change.
pub fn normalize_transform(aspect: &str, crop: &str, rotate: i64) -> String {
    let aspect = aspect.trim();
    let crop = crop.trim();
    let rotate = rotate.rem_euclid(360);
    if (aspect.is_empty() || aspect == "-1") && crop.is_empty() && rotate == 0 {
        String::new()
    } else {
        format!("{aspect}|{crop}|{rotate}")
    }
}

fn parse_ratio(text: &str) -> Option<f32> {
    let (w, h) = text.split_once(':')?;
    let w: f32 = w.trim().parse().ok()?;
    let h: f32 = h.trim().parse().ok()?;
    if w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite() {
        Some(h / w)
    } else {
        None
    }
}

/// Rapport h/l à afficher pour une transformation :
/// crop ratio ou rectangle d'abord (`dwidth` libmpv ne
/// le reflète pas, prouvé sur la DLL), sinon aspect
/// forcé, sinon dimensions source avec rotation
/// fichier/manuelle (90/270 échangent).
pub fn transform_aspect(transform: &str, dw: i64, dh: i64, rotate: i64) -> f32 {
    let mut parts = transform.split('|');
    let aspect = parts.next().unwrap_or("");
    let crop = parts.next().unwrap_or("");
    if let Some(ratio) = parse_ratio(crop) {
        return ratio;
    }
    // Rectangle "WxH+X+Y" (crop personnalisé).
    if let Some((size, _)) = crop.split_once('+') {
        if let Some((w, h)) = size.split_once('x') {
            if let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>()) {
                if w > 0.0 && h > 0.0 {
                    return h / w;
                }
            }
        }
    }
    if let Some(ratio) = parse_ratio(aspect) {
        return ratio;
    }
    if dw <= 0 || dh <= 0 {
        return 9.0 / 16.0;
    }
    if matches!(rotate.rem_euclid(360), 90 | 270) {
        dw as f32 / dh as f32
    } else {
        dh as f32 / dw as f32
    }
}

/// Image miniature RGBA prête pour l'interface (alpha
/// forcé opaque : le format `rgb0` de libmpv laisse le
/// 4e octet à 0, prouvé par la sonde).
#[derive(Clone, Debug)]
pub struct ThumbImage {
    pub key: ThumbKey,
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}

impl ThumbImage {
    /// Valide et enveloppe un tampon rendu : dimensions
    /// bornées, taille exacte, alpha forcé à 255.
    pub fn from_render(key: ThumbKey, width: u32, height: u32, mut rgba: Vec<u8>) -> Option<Self> {
        if width == 0 || height == 0 || width > RENDER_WIDTH_MAX_PX || height > RENDER_WIDTH_MAX_PX {
            return None;
        }
        if rgba.len() != width as usize * height as usize * 4 {
            return None;
        }
        for px in rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
        Some(Self { key, width, height, rgba: Arc::from(rgba) })
    }

    pub fn aspect_h_over_w(&self) -> f32 {
        if self.width == 0 {
            9.0 / 16.0
        } else {
            self.height as f32 / self.width as f32
        }
    }
}

/// Cache mémoire LRU borné (nombre + octets). Aucun
/// disque : fermer Pandia efface les miniatures.
#[derive(Default)]
pub struct ThumbCache {
    entries: VecDeque<ThumbImage>,
    bytes: usize,
}

impl ThumbCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&mut self, key: &ThumbKey) -> Option<ThumbImage> {
        let pos = self.entries.iter().position(|e| &e.key == key)?;
        let image = self.entries.remove(pos)?;
        let cloned = image.clone();
        self.entries.push_back(image);
        Some(cloned)
    }

    pub fn insert(&mut self, image: ThumbImage) {
        if image.rgba.len() > CACHE_MAX_BYTES {
            return;
        }
        if let Some(pos) = self.entries.iter().position(|e| e.key == image.key) {
            if let Some(old) = self.entries.remove(pos) {
                self.bytes = self.bytes.saturating_sub(old.rgba.len());
            }
        }
        self.bytes += image.rgba.len();
        self.entries.push_back(image);
        while self.entries.len() > CACHE_MAX_ENTRIES || self.bytes > CACHE_MAX_BYTES {
            match self.entries.pop_front() {
                Some(old) => self.bytes = self.bytes.saturating_sub(old.rgba.len()),
                None => break,
            }
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Échecs de génération bornés : un pas qui échoue n'est
/// pas redemandé en boucle au survol, et après
/// `MAX_CONSECUTIVE_FAILURES` échecs d'affilée la source
/// est abandonnée (bulle seule) jusqu'au média suivant.
/// Un succès réarme le compteur.
#[derive(Default)]
pub struct FailureTracker {
    source: String,
    consecutive: u32,
    failed_buckets: Vec<(i64, u32, String)>,
    abandoned_until: Option<Instant>,
}

impl FailureTracker {
    pub fn new() -> Self {
        Self::default()
    }

    fn ensure_source(&mut self, source: &str) {
        if self.source != source {
            self.source = source.to_string();
            self.consecutive = 0;
            self.failed_buckets.clear();
            self.abandoned_until = None;
        }
    }

    pub fn may_request(&mut self, key: &ThumbKey) -> bool {
        self.may_request_at(key, Instant::now())
    }

    pub fn may_request_at(&mut self, key: &ThumbKey, now: Instant) -> bool {
        self.ensure_source(&key.source);
        if let Some(until) = self.abandoned_until {
            if now < until {
                return false;
            }
            // Délai écoulé : nouvel essai, compteur et pas
            // fautifs réarmés pour cette source.
            self.abandoned_until = None;
            self.consecutive = 0;
            self.failed_buckets.clear();
        }
        !self
            .failed_buckets
            .contains(&(key.bucket, key.width_px, key.transform.clone()))
    }

    pub fn record_failure(&mut self, key: &ThumbKey) {
        self.record_failure_at(key, Instant::now());
    }

    pub fn record_failure_at(&mut self, key: &ThumbKey, now: Instant) {
        self.ensure_source(&key.source);
        self.consecutive = self.consecutive.saturating_add(1);
        if self.consecutive >= MAX_CONSECUTIVE_FAILURES {
            self.abandoned_until = Some(now + FAILURE_COOLDOWN);
        }
        let entry = (key.bucket, key.width_px, key.transform.clone());
        if !self.failed_buckets.contains(&entry) {
            self.failed_buckets.push(entry);
            if self.failed_buckets.len() > 128 {
                self.failed_buckets.remove(0);
            }
        }
    }

    pub fn record_success(&mut self, source: &str) {
        self.ensure_source(source);
        self.consecutive = 0;
        self.abandoned_until = None;
    }
}

/// Demande au thread de travail. `generation` croît à
/// chaque demande : seule la dernière compte, les
/// demandes dépassées pendant un survol rapide sont
/// abandonnées sans rendu.
#[derive(Clone, Debug)]
pub struct ThumbRequest {
    pub key: ThumbKey,
    pub seconds: f64,
    pub duration_s: f64,
    pub generation: u64,
    /// Précharger les voisins seulement si l'interface
    /// les mettra en cache : cache coupé = aucun travail
    /// invisible qui retarderait le scrub suivant.
    pub prefetch: bool,
    /// Image d'accueil : seek keyframe rapide, l'instant
    /// exact ne compte pas pour une carte. Seek exact
    /// seulement pour la miniature de timeline.
    pub keyframe_only: bool,
}

/// Ordre des voisins selon le sens du scrub : le pas
/// vers lequel la souris avance d'abord. Sens inconnu
/// (premier survol, saut) : avant puis arrière.
pub fn prefetch_order(direction: i64) -> [i64; 4] {
    if direction < 0 { [-1, -2, 1, 2] } else { [1, 2, -1, -2] }
}

/// Sens du scrub déduit de deux demandes successives :
/// seulement même source, largeur et transformation,
/// sinon 0 (inconnu) plutôt qu'un sens inventé.
pub fn scrub_direction(previous: Option<&ThumbKey>, current: &ThumbKey) -> i64 {
    match previous {
        Some(prev)
            if prev.source == current.source
                && prev.width_px == current.width_px
                && prev.transform == current.transform =>
        {
            (current.bucket - prev.bucket).signum()
        }
        _ => 0,
    }
}

/// Mémoire bornée des clés déjà générées par le worker :
/// un voisin déjà produit (donc déjà en cache côté
/// interface) n'est jamais regénéré par un seek exact
/// qui bloquerait le scrub suivant.
#[derive(Default)]
pub struct GeneratedKeys {
    keys: VecDeque<ThumbKey>,
}

pub const GENERATED_MAX: usize = CACHE_MAX_ENTRIES;

impl GeneratedKeys {
    pub fn contains(&self, key: &ThumbKey) -> bool {
        self.keys.iter().any(|k| k == key)
    }

    pub fn clear(&mut self) {
        self.keys.clear();
    }

    pub fn record(&mut self, key: ThumbKey) {
        if self.contains(&key) {
            return;
        }
        self.keys.push_back(key);
        while self.keys.len() > GENERATED_MAX {
            self.keys.pop_front();
        }
    }
}

#[derive(Debug)]
pub enum ThumbResponse {
    Ready(ThumbImage),
    Failed(ThumbKey),
}

/// Poignée du thread de travail, créée paresseusement au
/// premier survol qui a droit à une miniature : aucun
/// second moteur tant que personne ne survole.
pub struct ThumbWorker {
    tx: Sender<ThumbRequest>,
    latest: Arc<AtomicU64>,
    generation: u64,
}

impl ThumbWorker {
    pub fn spawn() -> Option<(Self, Receiver<ThumbResponse>)> {
        let (tx, rx) = std::sync::mpsc::channel::<ThumbRequest>();
        let (resp_tx, resp_rx) = std::sync::mpsc::channel::<ThumbResponse>();
        let latest = Arc::new(AtomicU64::new(0));
        let latest_worker = latest.clone();
        std::thread::Builder::new()
            .name("pandia-miniatures".into())
            .spawn(move || worker_loop(rx, resp_tx, latest_worker))
            .ok()?;
        Some((Self { tx, latest, generation: 0 }, resp_rx))
    }

    /// Envoie une demande, dernière gagnante. `false` si
    /// le thread est mort (l'appelant retombe sur la
    /// bulle seule et n'insiste pas).
    pub fn request(
        &mut self,
        key: ThumbKey,
        seconds: f64,
        duration_s: f64,
        prefetch: bool,
    ) -> bool {
        self.generation = self.generation.wrapping_add(1);
        self.latest.store(self.generation, Ordering::Release);
        self.tx
            .send(ThumbRequest {
                key,
                seconds,
                duration_s,
                generation: self.generation,
                prefetch,
                keyframe_only: false,
            })
            .is_ok()
    }

    /// Annule la demande en cours (fin de survol, média
    /// fermé) sans tuer le thread : le rendu dépassé ne
    /// sera ni terminé ni publié.
    pub fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.latest.store(self.generation, Ordering::Release);
    }
}

/// Travail d'image d'accueil (`home_thumbnails.rs`) :
/// identité du fichier (chemin+taille+date) portée
/// jusqu'à la réponse, pour ne jamais poser l'image
/// d'un film remplacé sur le nouveau titre.
#[derive(Clone, Debug)]
pub struct HomeThumbJob {
    pub identity: String,
    pub key: ThumbKey,
    pub seconds: f64,
    pub duration_s: f64,
}

#[derive(Debug)]
pub enum HomeThumbResponse {
    Ready { identity: String, image: ThumbImage },
    Failed { identity: String },
}

/// Thread batch des images d'accueil : séquentiel,
/// basse priorité (pause entre deux films), annulable
/// en bloc quand un média démarre ou que l'accueil se
/// ferme. Son propre second moteur muet, jamais celui
/// du survol de timeline : un batch d'accueil ne doit
/// pas retarder une miniature de seek, ni l'inverse.
pub struct HomeThumbWorker {
    tx: Sender<(HomeThumbJob, u64)>,
    latest: Arc<AtomicU64>,
}

impl HomeThumbWorker {
    pub fn spawn() -> Option<(Self, Receiver<HomeThumbResponse>)> {
        let (tx, rx) = std::sync::mpsc::channel::<(HomeThumbJob, u64)>();
        let (resp_tx, resp_rx) =
            std::sync::mpsc::channel::<HomeThumbResponse>();
        let latest = Arc::new(AtomicU64::new(1));
        let latest_worker = latest.clone();
        std::thread::Builder::new()
            .name("pandia-accueil-images".into())
            .spawn(move || home_worker_loop(rx, resp_tx, latest_worker))
            .ok()?;
        Some((Self { tx, latest }, resp_rx))
    }

    /// Enfile un travail dans le batch courant.
    /// `false` si le thread est mort (l'interface garde
    /// les monogrammes et n'insiste pas).
    pub fn request(&mut self, job: HomeThumbJob) -> bool {
        let generation = self.latest.load(Ordering::Acquire);
        self.tx.send((job, generation)).is_ok()
    }

    /// Annule tout le batch en file et le travail en
    /// cours (média démarré, accueil fermé, réglage
    /// coupé) sans tuer le thread : les travaux
    /// suivants partent sur une nouvelle génération.
    pub fn cancel(&mut self) {
        self.latest.fetch_add(1, Ordering::AcqRel);
    }
}

fn home_worker_loop(
    rx: Receiver<(HomeThumbJob, u64)>,
    resp_tx: Sender<HomeThumbResponse>,
    latest: Arc<AtomicU64>,
) {
    let mut engine: Option<crate::mpv::Mpv> = None;
    let mut loaded_source = String::new();
    let mut last_rendered: Option<(String, f64)> = None;
    let mut applied_transform = String::new();
    while let Ok((job, generation)) = rx.recv() {
        if generation != latest.load(Ordering::Acquire) {
            continue;
        }
        let request = ThumbRequest {
            key: job.key,
            seconds: job.seconds,
            duration_s: job.duration_s,
            generation,
            prefetch: false,
            keyframe_only: true,
        };
        let outcome = generate(
            &mut engine,
            &mut loaded_source,
            &mut last_rendered,
            &mut applied_transform,
            &request,
            &latest,
        );
        // Fondu au noir ou générique à l'instant visé :
        // un seul second essai 10 s plus loin, jamais
        // une carte noire si l'image suivante est
        // lisible (audit conseil 23 déc. 2026).
        let outcome = match outcome {
            GenerateOutcome::Ready(image)
                if crate::home_thumbnails::is_near_black(&image.rgba)
                    && request.duration_s > request.seconds + 15.0 =>
            {
                let retry = ThumbRequest {
                    key: ThumbKey {
                        bucket: request.key.bucket + 10,
                        ..request.key.clone()
                    },
                    seconds: request.seconds + 10.0,
                    ..request.clone()
                };
                match generate(
                    &mut engine,
                    &mut loaded_source,
                    &mut last_rendered,
                    &mut applied_transform,
                    &retry,
                    &latest,
                ) {
                    GenerateOutcome::Ready(brighter)
                        if !crate::home_thumbnails::is_near_black(
                            &brighter.rgba) =>
                    {
                        GenerateOutcome::Ready(brighter)
                    }
                    _ => GenerateOutcome::Ready(image),
                }
            }
            other => other,
        };
        match outcome {
            GenerateOutcome::Ready(image) => {
                let _ = resp_tx.send(HomeThumbResponse::Ready {
                    identity: job.identity,
                    image,
                });
            }
            GenerateOutcome::Failed => {
                let _ = resp_tx.send(HomeThumbResponse::Failed {
                    identity: job.identity,
                });
            }
            GenerateOutcome::Superseded => {}
            GenerateOutcome::EngineDead => {
                let _ = resp_tx.send(HomeThumbResponse::Failed {
                    identity: job.identity,
                });
                break;
            }
        }
        // Basse priorité : l'accueil attend, la lecture
        // et le survol de timeline passent d'abord.
        std::thread::sleep(Duration::from_millis(30));
    }
    if let Some(mut mpv) = engine {
        mpv.teardown_render_sw();
        mpv.shutdown();
    }
}

/// Options du second moteur : muet, sans fenêtre, sans
/// sous-titres ni OSD, cache borné, décodage matériel
/// comme le principal (repli logiciel automatique de
/// libmpv si incompatible avec le rendu logiciel).
/// Remplacent les options « totale » du moteur principal
/// une à une, jamais en doublon.
const WORKER_OPTIONS: &[(&str, &str)] = &[
    ("vo", "libmpv"),
    ("ao", "null"),
    ("hwdec", "auto-safe"),
    ("profile", "default"),
    ("deband", "no"),
    ("interpolation", "no"),
    ("video-sync", "audio"),
    ("cache", "yes"),
    ("demuxer-max-bytes", "33554432"),
    ("demuxer-max-back-bytes", "8388608"),
    ("keep-open", "yes"),
    ("idle", "yes"),
    ("osc", "no"),
    ("osd-level", "0"),
    ("input-default-bindings", "no"),
    ("sub-auto", "no"),
    ("screenshot-format", "png"),
    ("ytdl", "no"),
    ("config", "no"),
    ("load-scripts", "no"),
    ("terminal", "no"),
    ("pause", "yes"),
    ("aid", "no"),
    ("sid", "no"),
    ("mute", "yes"),
    ("hr-seek", "yes"),
    ("vd-lavc-threads", "4"),
];

const EV_FILE_LOADED: i32 = 8;
const EV_END_FILE: i32 = 7;
const EV_PLAYBACK_RESTART: i32 = 21;
const EV_SHUTDOWN: i32 = 1;

/// Délais bornés du thread de travail : chargement
/// (source distante autorisée comprise), seek, et
/// stabilisation du survol avant de travailler.
const LOAD_TIMEOUT: Duration = Duration::from_millis(4000);
const SEEK_TIMEOUT: Duration = Duration::from_millis(2000);
/// Attente du drapeau « nouvelle image » après le seek :
/// sans lui, le rendu logiciel peut montrer l'image du
/// seek précédent (prouvé sur la DLL embarquée).
const FRAME_TIMEOUT: Duration = Duration::from_millis(1500);
const SETTLE: Duration = Duration::from_millis(12);
/// Repos avant préchargement : la souris encore en
/// mouvement annule par une nouvelle demande, le
/// préchargement ne part que sur un survol posé.
const PREFETCH_IDLE: Duration = Duration::from_millis(24);

fn worker_loop(
    rx: Receiver<ThumbRequest>,
    resp_tx: Sender<ThumbResponse>,
    latest: Arc<AtomicU64>,
) {
    let mut engine: Option<crate::mpv::Mpv> = None;
    let mut loaded_source = String::new();
    // Dernier instant réellement rendu : sans drapeau
    // « nouvelle image », seul ce même instant peut être
    // rendu sans risque d'image périmée.
    let mut last_rendered: Option<(String, f64)> = None;
    let mut applied_transform = String::new();
    let mut generated = GeneratedKeys::default();
    let mut previous_key: Option<ThumbKey> = None;
    // Demande reçue pendant l'attente de préchargement :
    // conservée, jamais perdue ni traitée en retard.
    let mut pending: Option<ThumbRequest> = None;
    loop {
        let first = match pending.take() {
            Some(request) => request,
            None => match rx.recv() {
                Ok(request) => request,
                Err(_) => break,
            },
        };
        // Stabilisation + dernière gagnante : un survol
        // rapide envoie beaucoup de pas, seul le dernier
        // mérite un seek.
        std::thread::sleep(SETTLE);
        let mut request = first;
        while let Ok(newer) = rx.try_recv() {
            request = newer;
        }
        if request.generation != latest.load(Ordering::Acquire) {
            continue;
        }
        // Source changée : les clés générées de
        // l'ancien film ne doivent pas faire sauter le
        // préchargement du nouveau (cache interface
        // évincé entre-temps, aller-retour A→B→A).
        if previous_key
            .as_ref()
            .is_some_and(|prev| prev.source != request.key.source)
        {
            generated.clear();
        }
        let direction = scrub_direction(previous_key.as_ref(), &request.key);
        previous_key = Some(request.key.clone());
        let result = generate(&mut engine, &mut loaded_source, &mut last_rendered, &mut applied_transform, &request, &latest);
        match result {
            GenerateOutcome::Ready(image) => {
                generated.record(image.key.clone());
                let _ = resp_tx.send(ThumbResponse::Ready(image));
                // Préchargement des pas voisins façon
                // IINA, seulement cache activé, survol
                // posé (repos interruptible) et pas
                // jamais déjà généré : le scrub suivant
                // trouve l'image en cache au lieu
                // d'attendre un seek, et aucun seek exact
                // invisible ne bloque une souris encore
                // en mouvement. Échec silencieux (jamais
                // compté contre la source).
                if !request.prefetch
                    || request.generation != latest.load(Ordering::Acquire)
                {
                    continue;
                }
                match rx.recv_timeout(PREFETCH_IDLE) {
                    Ok(newer) => {
                        pending = Some(newer);
                        continue;
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                }
                for delta in prefetch_order(direction) {
                    if request.generation != latest.load(Ordering::Acquire) {
                        break;
                    }
                    if let Ok(newer) = rx.try_recv() {
                        pending = Some(newer);
                        break;
                    }
                    let bucket = request.key.bucket + delta;
                    if bucket < 0 {
                        continue;
                    }
                    let neighbor_key = ThumbKey { bucket, ..request.key.clone() };
                    if generated.contains(&neighbor_key) {
                        continue;
                    }
                    let seconds = bucket_seconds(bucket, request.duration_s);
                    if seconds >= request.duration_s {
                        continue;
                    }
                    let neighbor = ThumbRequest {
                        key: neighbor_key,
                        seconds,
                        duration_s: request.duration_s,
                        generation: request.generation,
                        prefetch: false,
                        keyframe_only: false,
                    };
                    match generate(
                        &mut engine,
                        &mut loaded_source,
                        &mut last_rendered,
                        &mut applied_transform,
                        &neighbor,
                        &latest,
                    ) {
                        GenerateOutcome::Ready(image) => {
                            generated.record(image.key.clone());
                            let _ = resp_tx.send(ThumbResponse::Ready(image));
                        }
                        // Échec de voisin mémorisé : pas de
                        // seek exact répété à chaque survol
                        // proche ; le survol réel du pas
                        // reste demandable côté interface.
                        GenerateOutcome::Failed => {
                            generated.record(neighbor.key.clone());
                        }
                        GenerateOutcome::Superseded
                        | GenerateOutcome::EngineDead => {}
                    }
                }
            }
            GenerateOutcome::Failed => {
                // Un échec dépassé par un survol plus
                // récent ne doit pas compter contre la
                // source ni replier la bulle actuelle.
                if request.generation == latest.load(Ordering::Acquire) {
                    let _ = resp_tx.send(ThumbResponse::Failed(request.key));
                }
            }
            GenerateOutcome::Superseded => {}
            GenerateOutcome::EngineDead => {
                if request.generation == latest.load(Ordering::Acquire) {
                    let _ = resp_tx.send(ThumbResponse::Failed(request.key));
                }
                break;
            }
        }
    }
    if let Some(mut mpv) = engine {
        mpv.teardown_render_sw();
        mpv.shutdown();
    }
}

enum GenerateOutcome {
    Ready(ThumbImage),
    Failed,
    Superseded,
    /// Moteur impossible à créer (libmpv absente ou trop
    /// ancienne pour le rendu logiciel) : permanent, le
    /// thread se termine et l'interface n'insiste plus.
    EngineDead,
}

fn superseded(request: &ThumbRequest, latest: &AtomicU64) -> bool {
    request.generation != latest.load(Ordering::Acquire)
}

/// Attend un des événements visés, par tranches courtes
/// pour rester annulable, délai total borné.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WaitOutcome {
    Reached,
    Failed,
    Superseded,
}

/// Phase d'attente : le même `END_FILE` n'a pas le même
/// sens selon qu'on charge un nouveau fichier ou qu'on
/// cherche dans le fichier déjà chargé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WaitPhase {
    /// `loadfile replace` en cours : libmpv émet
    /// `END_FILE` raison STOP pour l'ancien fichier
    /// AVANT `FILE_LOADED` du nouveau (prouvé sur le PC
    /// de Redouane le 24 déc. 2026, séquence 7/2 puis
    /// 6 puis 8). Le traiter en échec ne laissait
    /// réussir que la première image du batch accueil,
    /// toutes les suivantes restaient en monogramme.
    Load,
    /// Seek dans le fichier chargé : toute fin de
    /// fichier est un vrai échec de la miniature.
    Seek,
}

/// Raison STOP de `mpv_end_file_reason` (client.h) :
/// fichier arrêté par une commande, ici le
/// `loadfile replace` du fichier suivant.
const END_FILE_REASON_STOP: i32 = 2;

/// Décision pure sur un événement pendant une attente :
/// `None` = continuer d'attendre. Pendant un
/// chargement, seul l'`END_FILE` STOP de l'ancien
/// fichier est ignoré ; une raison ERROR/EOF (fichier
/// illisible) échoue tout de suite, sans brûler le
/// délai complet par carte du batch.
fn wait_decision(
    phase: WaitPhase,
    wanted: &[i32],
    id: i32,
    end_reason: Option<i32>,
) -> Option<WaitOutcome> {
    if wanted.contains(&id) {
        return Some(WaitOutcome::Reached);
    }
    match id {
        EV_SHUTDOWN => Some(WaitOutcome::Failed),
        EV_END_FILE
            if phase == WaitPhase::Load
                && end_reason == Some(END_FILE_REASON_STOP) =>
        {
            None
        }
        EV_END_FILE => Some(WaitOutcome::Failed),
        _ => None,
    }
}

fn wait_for(
    mpv: &crate::mpv::Mpv,
    phase: WaitPhase,
    wanted: &[i32],
    timeout: Duration,
    request: &ThumbRequest,
    latest: &AtomicU64,
) -> WaitOutcome {
    let deadline = Instant::now() + timeout;
    loop {
        if superseded(request, latest) {
            return WaitOutcome::Superseded;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return WaitOutcome::Failed;
        }
        let slice = remaining.min(Duration::from_millis(10)).as_secs_f64();
        if let Some((id, _error, end_reason)) =
            mpv.wait_event_raw(slice)
        {
            if let Some(outcome) =
                wait_decision(phase, wanted, id, end_reason)
            {
                return outcome;
            }
        }
    }
}

fn drain_events(mpv: &crate::mpv::Mpv) {
    // Événements périmés (seek précédent) : borné, sans
    // attente, pour que le redémarrage compté soit bien
    // celui du seek qui suit.
    for _ in 0..64 {
        if mpv.wait_event_raw(0.0).is_none() {
            break;
        }
    }
}

fn generate(
    engine: &mut Option<crate::mpv::Mpv>,
    loaded_source: &mut String,
    last_rendered: &mut Option<(String, f64)>,
    applied_transform: &mut String,
    request: &ThumbRequest,
    latest: &AtomicU64,
) -> GenerateOutcome {
    if engine.is_none() {
        match crate::mpv::Mpv::new_with_overrides(WORKER_OPTIONS) {
            Ok(mut mpv) => {
                if mpv.init_render_sw().is_err() {
                    mpv.shutdown();
                    return GenerateOutcome::EngineDead;
                }
                *engine = Some(mpv);
                loaded_source.clear();
            }
            Err(_) => return GenerateOutcome::EngineDead,
        }
    }
    let mpv = engine.as_ref().expect("moteur miniature");
    if *loaded_source != request.key.source {
        // Événements périmés du fichier précédent vidés
        // avant la commande : le `FILE_LOADED` compté
        // ensuite est celui du fichier demandé, jamais
        // un redémarrage tardif de l'ancien (l'ancien
        // code acceptait aussi PLAYBACK_RESTART, qui
        // pouvait valider le mauvais fichier).
        drain_events(mpv);
        if mpv.command(&["loadfile", &request.key.source, "replace"]) < 0 {
            loaded_source.clear();
            return GenerateOutcome::Failed;
        }
        match wait_for(
            mpv,
            WaitPhase::Load,
            &[EV_FILE_LOADED],
            LOAD_TIMEOUT,
            request,
            latest,
        ) {
            WaitOutcome::Reached => {
                *loaded_source = request.key.source.clone();
            }
            WaitOutcome::Failed => {
                loaded_source.clear();
                return GenerateOutcome::Failed;
            }
            WaitOutcome::Superseded => {
                loaded_source.clear();
                return GenerateOutcome::Superseded;
            }
        }
    }
    if superseded(request, latest) {
        return GenerateOutcome::Superseded;
    }
    // Transformation du moteur principal (aspect, crop,
    // rotation manuels) reflétée sur le second moteur :
    // la miniature montre ce que l'utilisateur voit.
    // Changement de transformation = reconfiguration VO
    // dont le drapeau image peut viser l'ancienne image
    // (prouvé sur la DLL, course nondéterministe) : dans
    // ce cas seulement, seek en deux passes, la seconde
    // image est la bonne.
    let transform_changed = *applied_transform != request.key.transform;
    if transform_changed {
        let mut parts = request.key.transform.split('|');
        let aspect = parts.next().unwrap_or("");
        let crop = parts.next().unwrap_or("");
        let rotate = parts.next().unwrap_or("0");
        mpv.set_string(
            "video-aspect-override",
            if aspect.is_empty() { "-1" } else { aspect },
        );
        mpv.set_string("video-crop", crop);
        mpv.set_string("video-rotate", rotate);
        *applied_transform = request.key.transform.clone();
        *last_rendered = None;
    }
    let passes = if transform_changed { 2 } else { 1 };
    for _pass in 0..passes {
        drain_events(mpv);
        let target = format!("{:.3}", request.seconds.max(0.0));
        let seek_mode = if request.keyframe_only { "absolute+keyframes" } else { "absolute+exact" };
        if mpv.command(&["seek", &target, seek_mode]) < 0 {
            return GenerateOutcome::Failed;
        }
        match wait_for(
            mpv,
            WaitPhase::Seek,
            &[EV_PLAYBACK_RESTART],
            SEEK_TIMEOUT,
            request,
            latest,
        ) {
            WaitOutcome::Reached => {}
            WaitOutcome::Failed => return GenerateOutcome::Failed,
            WaitOutcome::Superseded => return GenerateOutcome::Superseded,
        }
        // Nouvelle image réellement prête avant de
        // rendre : drapeau MPV_RENDER_UPDATE_FRAME,
        // attente bornée et annulable. Sans drapeau au
        // délai, échec honnête plutôt qu'image du seek
        // précédent — sauf même instant déjà rendu
        // (changement de largeur seul : aucun nouveau
        // drapeau ne viendra, l'image présentée est
        // déjà la bonne).
        let deadline = Instant::now() + FRAME_TIMEOUT;
        let mut frame_ready = false;
        while Instant::now() < deadline {
            if mpv.render_update_flags() & 1 != 0 {
                frame_ready = true;
                break;
            }
            if superseded(request, latest) {
                return GenerateOutcome::Superseded;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let same_as_rendered = last_rendered.as_ref().is_some_and(|(source, secs)| {
            source == &request.key.source && (secs - request.seconds).abs() < 0.01
        });
        if !frame_ready && !same_as_rendered {
            return GenerateOutcome::Failed;
        }
    }
    if superseded(request, latest) {
        return GenerateOutcome::Superseded;
    }
    // L'image doit être celle de l'instant visé : un seek
    // qui a atterri loin (flux sans index, décalage de
    // départ) vaut échec plutôt que miniature mensongère.
    if let Some(pos) = mpv.get_double("time-pos") {
        // Tolérance liée au pas de quantification, pas
        // un ±5 s aveugle : le seek exact atterrit à
        // l'instant demandé (prouvé), tout écart au-delà
        // d'un demi-pas est une image mensongère.
        let tolerance = if request.keyframe_only {
            // Keyframe voisine acceptée pour une carte :
            // quelques secondes d'écart, jamais un autre
            // chapitre du film.
            15.0
        } else {
            (bucket_step_s(request.duration_s) * 0.5).max(0.75)
        };
        if (pos - request.seconds).abs() > tolerance {
            return GenerateOutcome::Failed;
        }
    }
    let dw = mpv.get_i64("dwidth").unwrap_or(0);
    let dh = mpv.get_i64("dheight").unwrap_or(0);
    if dw <= 0 || dh <= 0 {
        return GenerateOutcome::Failed;
    }
    let rotate = mpv.get_i64("video-params/rotate").unwrap_or(0);
    let width = request.key.width_px.clamp(24, RENDER_WIDTH_MAX_PX);
    let height = render_height_px(
        width,
        transform_aspect(&request.key.transform, dw, dh, rotate),
    );
    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    if !mpv.render_sw(width as i32, height as i32, &mut rgba) {
        return GenerateOutcome::Failed;
    }
    match ThumbImage::from_render(request.key.clone(), width, height, rgba) {
        Some(image) => {
            *last_rendered = Some((request.key.source.clone(), request.seconds));
            GenerateOutcome::Ready(image)
        }
        None => GenerateOutcome::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(bucket: i64) -> ThumbKey {
        ThumbKey { source: "film.mkv".into(), bucket, width_px: 254, transform: String::new() }
    }

    fn image(bucket: i64, w: u32, h: u32) -> ThumbImage {
        ThumbImage::from_render(key(bucket), w, h, vec![7u8; (w * h * 4) as usize]).unwrap()
    }

    #[test]
    fn reglages_assainis_et_largeur_rendu() {
        let s = ThumbnailSettings::sanitized(true, false, true, 9999.0);
        assert_eq!(s.width_pt, WIDTH_MAX_PT);
        let s = ThumbnailSettings::sanitized(true, false, true, f64::NAN);
        assert_eq!(s.width_pt, WIDTH_DEFAULT_PT);
        // Échelle unique hors musique : k = 1, largeur
        // 200 pt rendue à 200 px, sans l'ancien gonflement
        // viewport. Un k explicite (musique) reste suivi.
        assert_eq!(ThumbnailSettings::default().render_width_px(1.0), 200);
        assert_eq!(ThumbnailSettings::default().render_width_px(1.27), 254);
        assert_eq!(ThumbnailSettings::default().render_width_px(f32::NAN), 200);
        assert!(ThumbnailSettings::default().enabled);
        assert!(!ThumbnailSettings::default().remote);
    }

    #[test]
    fn chargement_ignore_end_file_stop_ancien_fichier() {
        // Séquence prouvée sur le PC de Redouane le
        // 24 déc. 2026 : loadfile replace émet
        // END_FILE raison STOP (7/2) de l'ancien film
        // avant FILE_LOADED (8) du nouveau. L'ancien
        // code échouait là : seule la première image
        // du batch accueil réussissait, les cartes
        // suivantes restaient en monogramme.
        let load = [EV_FILE_LOADED];
        assert_eq!(
            wait_decision(WaitPhase::Load, &load, EV_END_FILE, Some(2)),
            None,
            "STOP ancien fichier : continuer d'attendre"
        );
        assert_eq!(
            wait_decision(WaitPhase::Load, &load, EV_FILE_LOADED, None),
            Some(WaitOutcome::Reached)
        );
        // Fichier illisible : ERROR (4) ou EOF (0)
        // échouent tout de suite, pas après le délai
        // complet par carte.
        for reason in [0, 3, 4, 5] {
            assert_eq!(
                wait_decision(
                    WaitPhase::Load,
                    &load,
                    EV_END_FILE,
                    Some(reason)
                ),
                Some(WaitOutcome::Failed),
                "raison {reason}"
            );
        }
        // Raison absente (data nul, hors contrat) :
        // échec prudent, jamais un succès deviné.
        assert_eq!(
            wait_decision(WaitPhase::Load, &load, EV_END_FILE, None),
            Some(WaitOutcome::Failed)
        );
        // Un PLAYBACK_RESTART tardif ne valide plus un
        // chargement : seul FILE_LOADED compte.
        assert_eq!(
            wait_decision(
                WaitPhase::Load,
                &load,
                EV_PLAYBACK_RESTART,
                None
            ),
            None
        );
        assert_eq!(
            wait_decision(WaitPhase::Load, &load, EV_SHUTDOWN, None),
            Some(WaitOutcome::Failed)
        );
    }

    #[test]
    fn sequence_chargement_batch_trois_films() {
        // Batch accueil : chaque remplacement rejoue
        // END_FILE STOP puis FILE_LOADED ; aucun film
        // après le premier ne doit échouer sur l'ancien.
        let load = [EV_FILE_LOADED];
        for _film in 0..3 {
            let decisions: Vec<_> = [
                (EV_END_FILE, Some(2)),
                (6, None),
                (EV_FILE_LOADED, None),
            ]
            .into_iter()
            .map(|(id, reason)| {
                wait_decision(WaitPhase::Load, &load, id, reason)
            })
            .collect();
            assert_eq!(
                decisions,
                [None, None, Some(WaitOutcome::Reached)]
            );
        }
    }

    #[test]
    fn seek_end_file_toujours_echec() {
        // Pendant un seek, même un STOP est une vraie
        // fin : la miniature de timeline ne doit pas
        // attendre une image qui ne viendra pas.
        let seek = [EV_PLAYBACK_RESTART];
        for reason in [None, Some(0), Some(2), Some(4)] {
            assert_eq!(
                wait_decision(WaitPhase::Seek, &seek, EV_END_FILE, reason),
                Some(WaitOutcome::Failed),
                "raison {reason:?}"
            );
        }
        assert_eq!(
            wait_decision(
                WaitPhase::Seek,
                &seek,
                EV_PLAYBACK_RESTART,
                None
            ),
            Some(WaitOutcome::Reached)
        );
        assert_eq!(
            wait_decision(WaitPhase::Seek, &seek, EV_FILE_LOADED, None),
            None
        );
    }

    #[test]
    fn sources_distantes() {
        assert!(is_remote_source("https://exemple.test/film.mp4"));
        assert!(is_remote_source("smb://nas/film.mkv"));
        assert!(is_remote_source("\\\\nas\\films\\a.mkv"));
        assert!(!is_remote_source("D:\\dev\\multimedia\\film.mkv"));
        assert!(!is_remote_source("/home/redouane/film.mkv"));
        assert!(!is_remote_source("film.mkv"));
    }

    #[test]
    fn pas_et_centre_bornes() {
        assert_eq!(bucket_step_s(300.0), 1.0);
        assert_eq!(bucket_step_s(1800.0), 1.0);
        assert_eq!(bucket_step_s(7200.0), 2.0);
        assert_eq!(bucket_of(61.9, 300.0), 61);
        assert_eq!(bucket_of(-5.0, 300.0), 0);
        assert_eq!(bucket_seconds(61, 300.0), 61.5);
        // Jamais la toute fin : dernière image avant EOF.
        assert!(bucket_seconds(10_000, 300.0) < 300.0);
        assert_eq!(bucket_seconds(3, 0.0), 0.0);
    }

    #[test]
    fn tailles_affichage_et_rendu() {
        assert_eq!(display_size_pt(200.0, 9.0 / 16.0), (200.0, 112.5));
        let (w, h) = display_size_pt(320.0, 2.0);
        assert_eq!(h, HEIGHT_MAX_PT);
        assert_eq!(w, 120.0);
        assert_eq!(display_size_pt(f32::NAN, f32::NAN).0, WIDTH_DEFAULT_PT);
        assert_eq!(render_height_px(254, 9.0 / 16.0), 143);
        assert_eq!(render_height_px(480, 3.0), RENDER_WIDTH_MAX_PX);
    }

    #[test]
    fn transformation_normalisee_et_rapport() {
        assert_eq!(normalize_transform("-1", "", 0), "");
        assert_eq!(normalize_transform("", "", 360), "");
        assert_eq!(normalize_transform("4:3", "", 0), "4:3||0");
        assert_eq!(normalize_transform("-1", "1:1", 90), "-1|1:1|90");
        // Crop ratio prioritaire (dwidth ne le reflète pas).
        assert_eq!(transform_aspect("-1|1:1|0", 640, 360, 0), 1.0);
        assert_eq!(transform_aspect("-1|320x180+0+90|0", 640, 360, 0), 0.5625);
        assert_eq!(transform_aspect("4:3||0", 640, 360, 0), 0.75);
        assert_eq!(transform_aspect("", 640, 360, 0), 0.5625);
        assert!((transform_aspect("", 640, 360, 90) - 640.0 / 360.0).abs() < 0.001);
        assert_eq!(transform_aspect("", 0, 0, 0), 9.0 / 16.0);
    }

    #[test]
    fn image_validee_alpha_force() {
        let img = image(1, 4, 2);
        assert!(img.rgba.chunks_exact(4).all(|px| px[3] == 255));
        assert!(ThumbImage::from_render(key(1), 4, 2, vec![0; 10]).is_none());
        assert!(ThumbImage::from_render(key(1), 0, 2, Vec::new()).is_none());
        assert!(ThumbImage::from_render(
            key(1),
            RENDER_WIDTH_MAX_PX + 1,
            2,
            vec![0; ((RENDER_WIDTH_MAX_PX + 1) * 2 * 4) as usize],
        )
        .is_none());
    }

    #[test]
    fn cache_lru_borne() {
        let mut cache = ThumbCache::new();
        for bucket in 0..(CACHE_MAX_ENTRIES as i64 + 10) {
            cache.insert(image(bucket, 8, 8));
        }
        assert_eq!(cache.len(), CACHE_MAX_ENTRIES);
        assert!(cache.get(&key(0)).is_none(), "plus ancien évincé");
        assert!(cache.get(&key(CACHE_MAX_ENTRIES as i64 + 9)).is_some());
        // Même clé réinsérée : pas de doublon.
        let before = cache.len();
        cache.insert(image(CACHE_MAX_ENTRIES as i64 + 9, 8, 8));
        assert_eq!(cache.len(), before);
        cache.clear();
        assert!(cache.is_empty());
    }

    #[test]
    fn echecs_bornes_par_source() {
        let mut tracker = FailureTracker::new();
        assert!(tracker.may_request(&key(1)));
        tracker.record_failure(&key(1));
        assert!(!tracker.may_request(&key(1)), "pas redemandé en boucle");
        assert!(tracker.may_request(&key(2)));
        tracker.record_failure(&key(2));
        tracker.record_failure(&key(3));
        assert!(!tracker.may_request(&key(4)), "source abandonnée");
        // Média suivant : réarmé.
        let other = ThumbKey { source: "autre.mkv".into(), bucket: 4, width_px: 254, transform: String::new() };
        assert!(tracker.may_request(&other));
        // Abandon temporaire : après le délai, nouvel
        // essai autorisé sur la même source.
        let mut tracker = FailureTracker::new();
        let t0 = Instant::now();
        tracker.record_failure_at(&key(1), t0);
        tracker.record_failure_at(&key(2), t0);
        tracker.record_failure_at(&key(3), t0);
        assert!(!tracker.may_request_at(&key(4), t0 + Duration::from_secs(30)));
        assert!(tracker.may_request_at(
            &key(4), t0 + FAILURE_COOLDOWN + Duration::from_secs(1)));
        // Succès : compteur réarmé, pas fautifs gardés.
        let mut tracker = FailureTracker::new();
        tracker.record_failure(&key(1));
        tracker.record_success("film.mkv");
        tracker.record_failure(&key(2));
        tracker.record_failure(&key(3));
        assert!(tracker.may_request(&key(4)));
    }

    #[test]
    fn prechargement_direction_et_deja_genere() {
        // Sens du scrub : voisins vers l'avant d'abord,
        // vers l'arrière si la souris recule, inconnu =
        // avant d'abord sans sens inventé.
        assert_eq!(prefetch_order(1), [1, 2, -1, -2]);
        assert_eq!(prefetch_order(-1), [-1, -2, 1, 2]);
        assert_eq!(prefetch_order(0), [1, 2, -1, -2]);
        assert_eq!(scrub_direction(Some(&key(10)), &key(12)), 1);
        assert_eq!(scrub_direction(Some(&key(10)), &key(9)), -1);
        assert_eq!(scrub_direction(Some(&key(10)), &key(10)), 0);
        assert_eq!(scrub_direction(None, &key(10)), 0);
        let other = ThumbKey { source: "autre.mkv".into(), ..key(12) };
        assert_eq!(scrub_direction(Some(&key(10)), &other), 0);
        let wider = ThumbKey { width_px: 320, ..key(12) };
        assert_eq!(scrub_direction(Some(&key(10)), &wider), 0);
        // Déjà généré : jamais regénéré, mémoire bornée.
        let mut generated = GeneratedKeys::default();
        generated.record(key(11));
        assert!(generated.contains(&key(11)));
        assert!(!generated.contains(&key(12)));
        for bucket in 0..(GENERATED_MAX as i64 + 20) {
            generated.record(key(bucket));
        }
        assert_eq!(generated.keys.len(), GENERATED_MAX);
        assert!(!generated.contains(&key(0)), "plus ancien évincé");
        // Changement de source : mémoire vidée, le
        // préchargement du nouveau film repart.
        generated.clear();
        assert!(generated.keys.is_empty());
    }

    #[test]
    fn image_partagee_sans_copie_et_echec_par_transformation() {
        // Clone = compteur Arc, pas copie des pixels.
        let img = image(1, 8, 8);
        let copie = img.clone();
        assert!(Arc::ptr_eq(&img.rgba, &copie.rgba));
        // Échec sous une transformation : le même pas
        // reste demandable après crop/rotation.
        let mut tracker = FailureTracker::new();
        tracker.record_failure(&key(1));
        assert!(!tracker.may_request(&key(1)));
        let crop = ThumbKey { transform: "-1|1:1|0".into(), ..key(1) };
        assert!(tracker.may_request(&crop));
    }
}
