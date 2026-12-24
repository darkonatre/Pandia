//! Mesures réelles de fluidité et de ressources : rendus
//! interface par seconde, temps de rendu (moyenne, p95, max),
//! images perdues libmpv, RAM du processus (courante et pic),
//! CPU du processus (pourcentage d'un cœur). Aucune limite
//! bloquante : on mesure pour prouver, pas pour brider.
//! Échantillonnage borné (au plus 2 fois par seconde, anneau
//! p95 de 240 rendus), aucune donnée personnelle : que des
//! nombres, affichés dans le diagnostic copiable et le journal.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Anneau borné des derniers temps de rendu pour le p95.
const RENDER_RING: usize = 240;
/// Échantillonnage RAM/CPU au plus toutes les 500 ms.
const SAMPLE_EVERY: Duration = Duration::from_millis(500);
/// Au-delà de 2 s sans rendu, le taux affiché retombe à 0
/// (pause, fenêtre masquée) au lieu d'un vieux chiffre figé.
const FPS_STALE_AFTER: Duration = Duration::from_secs(2);
/// Intervalle entre deux rendus au-delà duquel on est en
/// repos (pause, aucun redessin demandé), pas en saccade :
/// exclu des frame times, sinon une pause gonflerait le p95.
const FRAME_INTERVAL_MAX: Duration = Duration::from_millis(250);
/// Image longue : intervalle actif au-delà de 25 ms
/// (sous 40 rendus/s pendant une animation continue,
/// visible même sur écran 60 Hz, très visible à 144 Hz).
const LONG_FRAME_AFTER: Duration = Duration::from_millis(25);
/// Blocage franc : intervalle actif au-delà de 100 ms,
/// compté à part des images longues (un stall de 300 ms
/// n'a pas le même sens qu'une image à 26 ms).
const STALL_AFTER: Duration = Duration::from_millis(100);

/// Instantané typé des mesures, consommé par le diagnostic
/// copiable (diagnostic.rs) : aucun texte libre, donc aucun
/// chemin ni identifiant ne peut y entrer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PerfSnapshot {
    pub uptime_s: f64,
    pub renders: u64,
    /// Rendus interface par seconde (fenêtre glissante 1 s),
    /// pas le fps de la vidéo (propriété libmpv séparée).
    pub render_fps: f64,
    pub render_avg_ms: Option<f64>,
    pub render_p95_ms: Option<f64>,
    pub render_max_ms: Option<f64>,
    /// Frame time réel : intervalle entre rendus actifs
    /// (repos > 250 ms exclu), p95 de l'anneau. Distinct du
    /// temps de rendu : c'est lui que l'œil perçoit.
    pub frame_interval_p95_ms: Option<f64>,
    /// Plus long intervalle actif de la session (≤ 250 ms
    /// par définition, repos exclu) : le pire à-coups
    /// réel, que le p95 de l'anneau peut masquer.
    pub frame_interval_max_ms: Option<f64>,
    /// Part d'images longues parmi les intervalles
    /// actifs, en % : comparable entre sessions de
    /// durées différentes, contrairement au compteur.
    pub long_frame_percent: Option<f64>,
    /// Intervalles actifs mesurés dans la session.
    pub frame_intervals: u64,
    /// Images longues (> 25 ms) parmi les intervalles actifs.
    pub long_frames: u64,
    /// Blocages francs (> 100 ms) parmi les intervalles.
    pub stall_frames: u64,
    pub resizes: u64,
    /// Dernier `frame-drop-count` libmpv connu.
    pub frame_drops: Option<i64>,
    /// Plus haut `frame-drop-count` vu dans la session
    /// (le compteur libmpv repart à zéro à chaque fichier).
    pub frame_drops_peak: Option<i64>,
    pub ram_mb: Option<f64>,
    pub ram_peak_mb: Option<f64>,
    /// CPU récent du processus, en % d'un cœur (peut dépasser
    /// 100 si plusieurs threads travaillent).
    pub cpu_percent: Option<f64>,
}

#[derive(Default)]
pub struct Metrics {
    pub started: Option<Instant>,
    pub frames: u64,
    pub render_total: Duration,
    pub render_max: Duration,
    pub resizes: u64,
    pub last_size: (u32, u32),
    window_start: Option<Instant>,
    window_frames: u64,
    pub fps: f64,
    last_render_at: Option<Instant>,
    render_ring: VecDeque<Duration>,
    interval_ring: VecDeque<Duration>,
    frame_intervals: u64,
    frame_interval_max: Duration,
    long_frames: u64,
    stall_frames: u64,
    frame_drops: Option<i64>,
    frame_drops_peak: Option<i64>,
    ram_mb: Option<f64>,
    ram_peak_mb: Option<f64>,
    cpu_percent: Option<f64>,
    last_sample_at: Option<Instant>,
    last_cpu_total: Option<Duration>,
}

impl Metrics {
    pub fn new() -> Self {
        Self { started: Some(Instant::now()), ..Default::default() }
    }

    pub fn record_render(&mut self, size: (u32, u32), took: Duration) {
        self.record_render_at(size, took, Instant::now());
    }

    fn record_render_at(&mut self, size: (u32, u32), took: Duration, now: Instant) {
        if self.last_size != (0, 0) && size != self.last_size {
            self.resizes += 1;
        }
        self.last_size = size;
        self.frames += 1;
        self.render_total += took;
        self.render_max = self.render_max.max(took);
        if self.render_ring.len() >= RENDER_RING {
            self.render_ring.pop_front();
        }
        self.render_ring.push_back(took);
        if let Some(prev) = self.last_render_at {
            let gap = now.duration_since(prev);
            if gap <= FRAME_INTERVAL_MAX {
                self.frame_intervals += 1;
                self.frame_interval_max =
                    self.frame_interval_max.max(gap);
                if gap > LONG_FRAME_AFTER {
                    self.long_frames += 1;
                }
                if gap > STALL_AFTER {
                    self.stall_frames += 1;
                }
                if self.interval_ring.len() >= RENDER_RING {
                    self.interval_ring.pop_front();
                }
                self.interval_ring.push_back(gap);
            }
        }
        self.last_render_at = Some(now);
        match self.window_start {
            None => { self.window_start = Some(now); self.window_frames = 1; }
            Some(t) => {
                self.window_frames += 1;
                let dt = now.duration_since(t).as_secs_f64();
                if dt >= 1.0 {
                    self.fps = self.window_frames as f64 / dt;
                    self.window_start = Some(now);
                    self.window_frames = 0;
                }
            }
        }
    }

    /// Compteur d'images perdues libmpv (événement observé).
    /// Valeurs négatives rejetées, pic de session conservé.
    pub fn record_frame_drops(&mut self, drops: i64) {
        if drops < 0 {
            return;
        }
        self.frame_drops = Some(drops);
        self.frame_drops_peak = Some(self.frame_drops_peak.map_or(drops, |p| p.max(drops)));
    }

    /// Échantillon RAM/CPU réel, borné à 2 par seconde :
    /// appelé par la minuterie 100 ms sans coût notable.
    pub fn sample(&mut self) {
        let now = Instant::now();
        if let Some(t) = self.last_sample_at {
            if now.duration_since(t) < SAMPLE_EVERY {
                return;
            }
        }
        let (ram, peak) = process_ram_mb();
        self.sample_at(now, ram, peak, process_cpu_total());
    }

    fn sample_at(
        &mut self,
        now: Instant,
        ram_mb: Option<f64>,
        ram_peak_mb: Option<f64>,
        cpu_total: Option<Duration>,
    ) {
        if let (Some(prev_at), Some(prev_cpu), Some(cpu)) =
            (self.last_sample_at, self.last_cpu_total, cpu_total)
        {
            self.cpu_percent = cpu_percent(cpu.saturating_sub(prev_cpu), now.duration_since(prev_at));
        }
        if cpu_total.is_some() {
            self.last_cpu_total = cpu_total;
        }
        self.last_sample_at = Some(now);
        if let Some(ram) = ram_mb.filter(|v| v.is_finite() && *v > 0.0) {
            self.ram_mb = Some(ram);
            self.ram_peak_mb = Some(self.ram_peak_mb.map_or(ram, |p| p.max(ram)));
        }
        if let Some(peak) = ram_peak_mb.filter(|v| v.is_finite() && *v > 0.0) {
            self.ram_peak_mb = Some(self.ram_peak_mb.map_or(peak, |p| p.max(peak)));
        }
    }

    pub fn render_avg_ms(&self) -> f64 {
        if self.frames == 0 { 0.0 }
        else { self.render_total.as_secs_f64() * 1000.0 / self.frames as f64 }
    }

    fn render_fps_at(&self, now: Instant) -> f64 {
        match self.last_render_at {
            Some(t) if now.duration_since(t) <= FPS_STALE_AFTER => self.fps,
            _ => 0.0,
        }
    }

    pub fn snapshot(&self) -> PerfSnapshot {
        let now = Instant::now();
        PerfSnapshot {
            uptime_s: self.started.map_or(0.0, |t| now.duration_since(t).as_secs_f64()),
            renders: self.frames,
            render_fps: self.render_fps_at(now),
            render_avg_ms: (self.frames > 0).then(|| self.render_avg_ms()),
            render_p95_ms: percentile95_ms(&self.render_ring),
            render_max_ms: (self.frames > 0)
                .then(|| self.render_max.as_secs_f64() * 1000.0),
            frame_interval_p95_ms: percentile95_ms(&self.interval_ring),
            frame_interval_max_ms: (self.frame_intervals > 0)
                .then(|| self.frame_interval_max.as_secs_f64() * 1000.0),
            long_frame_percent: (self.frame_intervals > 0).then(|| {
                self.long_frames as f64 * 100.0
                    / self.frame_intervals as f64
            }),
            frame_intervals: self.frame_intervals,
            long_frames: self.long_frames,
            stall_frames: self.stall_frames,
            resizes: self.resizes,
            frame_drops: self.frame_drops,
            frame_drops_peak: self.frame_drops_peak,
            ram_mb: self.ram_mb,
            ram_peak_mb: self.ram_peak_mb,
            cpu_percent: self.cpu_percent,
        }
    }

    /// Ligne journal/écran : mêmes nombres que le diagnostic,
    /// forme courte. RAM/CPU viennent du dernier échantillon
    /// (aucune lecture système ici).
    pub fn summary(&self) -> String {
        let s = self.snapshot();
        let num = |v: Option<f64>, unit: &str| {
            v.map(|x| format!("{x:.0} {unit}")).unwrap_or_else(|| "n/d".into())
        };
        format!(
            "session {:.0} s · rendus {} · {:.1} rendus/s · rendu moy {} p95 {} max {} · frame p95 {} max {} · images longues {}/{} ({}) (blocages {}) · resize {} · images perdues {} (pic {}) · RAM {} (pic {}) · CPU {}",
            s.uptime_s,
            s.renders,
            s.render_fps,
            s.render_avg_ms.map(|v| format!("{v:.2} ms")).unwrap_or_else(|| "n/d".into()),
            s.render_p95_ms.map(|v| format!("{v:.2} ms")).unwrap_or_else(|| "n/d".into()),
            s.render_max_ms.map(|v| format!("{v:.2} ms")).unwrap_or_else(|| "n/d".into()),
            s.frame_interval_p95_ms.map(|v| format!("{v:.2} ms")).unwrap_or_else(|| "n/d".into()),
            s.frame_interval_max_ms.map(|v| format!("{v:.2} ms")).unwrap_or_else(|| "n/d".into()),
            s.long_frames,
            s.frame_intervals,
            s.long_frame_percent.map(|v| format!("{v:.1} %")).unwrap_or_else(|| "n/d".into()),
            s.stall_frames,
            s.resizes,
            s.frame_drops.map(|v| v.to_string()).unwrap_or_else(|| "n/d".into()),
            s.frame_drops_peak.map(|v| v.to_string()).unwrap_or_else(|| "n/d".into()),
            num(s.ram_mb, "Mo"),
            num(s.ram_peak_mb, "Mo"),
            s.cpu_percent.map(|v| format!("{v:.0} % d'un cœur")).unwrap_or_else(|| "n/d".into()),
        )
    }
}

/// % d'un cœur : temps CPU écoulé / temps réel écoulé.
/// Borné à 64 cœurs, `None` si fenêtre trop courte pour
/// être honnête (< 100 ms) ou valeurs absurdes.
fn cpu_percent(cpu_delta: Duration, wall_delta: Duration) -> Option<f64> {
    let wall = wall_delta.as_secs_f64();
    if wall < 0.1 {
        return None;
    }
    let pct = cpu_delta.as_secs_f64() / wall * 100.0;
    pct.is_finite().then(|| pct.clamp(0.0, 6400.0))
}

/// p95 des temps de rendu de l'anneau, en millisecondes.
fn percentile95_ms(ring: &VecDeque<Duration>) -> Option<f64> {
    if ring.is_empty() {
        return None;
    }
    let mut sorted: Vec<Duration> = ring.iter().copied().collect();
    sorted.sort_unstable();
    // Rang p95 (méthode du rang le plus proche, borné).
    let rank = ((sorted.len() as f64 * 0.95).ceil() as usize).clamp(1, sorted.len());
    Some(sorted[rank - 1].as_secs_f64() * 1000.0)
}

/// RAM du processus : (courante, pic) en Mo. Linux /proc,
/// Windows K32GetProcessMemoryInfo (kernel32, chargement
/// dynamique, aucune dépendance ajoutée).
pub fn process_ram_mb() -> (Option<f64>, Option<f64>) {
    #[cfg(windows)]
    {
        return windows_ram_mb();
    }
    #[cfg(not(windows))]
    {
        linux_ram_mb()
    }
}

/// Compatibilité : RAM courante seule.
pub fn process_rss_mb() -> Option<f64> {
    process_ram_mb().0
}

/// Temps CPU total du processus (utilisateur + noyau).
pub fn process_cpu_total() -> Option<Duration> {
    #[cfg(windows)]
    {
        return windows_cpu_total();
    }
    #[cfg(not(windows))]
    {
        linux_cpu_total()
    }
}

#[cfg(not(windows))]
fn linux_ram_mb() -> (Option<f64>, Option<f64>) {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return (None, None);
    };
    parse_linux_status_ram(&status)
}

#[cfg(not(windows))]
fn parse_linux_status_ram(status: &str) -> (Option<f64>, Option<f64>) {
    let mut rss = None;
    let mut hwm = None;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            rss = rest.trim().trim_end_matches("kB").trim().parse::<f64>().ok().map(|kb| kb / 1024.0);
        } else if let Some(rest) = line.strip_prefix("VmHWM:") {
            hwm = rest.trim().trim_end_matches("kB").trim().parse::<f64>().ok().map(|kb| kb / 1024.0);
        }
    }
    (rss, hwm)
}

#[cfg(not(windows))]
fn linux_cpu_total() -> Option<Duration> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let ticks = parse_linux_stat_cpu_ticks(&stat)?;
    // USER_HZ vaut 100 sur Linux x86_64/aarch64 en pratique ;
    // sysconf(_SC_CLK_TCK) donne la vraie valeur.
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if hz <= 0 {
        return None;
    }
    Some(Duration::from_secs_f64(ticks as f64 / hz as f64))
}

/// utime + stime (champs 14 et 15) de /proc/self/stat.
/// Le nom de commande (champ 2, entre parenthèses) peut
/// contenir espaces et parenthèses : on part de la dernière
/// parenthèse fermante.
#[cfg(not(windows))]
fn parse_linux_stat_cpu_ticks(stat: &str) -> Option<u64> {
    let after = stat.rsplit_once(')')?.1;
    let fields: Vec<&str> = after.split_whitespace().collect();
    // fields[0] = champ 3 (état) ; utime = champ 14, stime = 15.
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    utime.checked_add(stime)
}

/// kernel32 chargé une seule fois pour la session :
/// l'échantillonnage 2/s ne recharge pas la DLL à chaque fois.
#[cfg(windows)]
fn kernel32() -> Option<&'static libloading::Library> {
    static LIB: std::sync::OnceLock<Option<libloading::Library>> =
        std::sync::OnceLock::new();
    // SAFETY : kernel32.dll est une DLL système toujours
    // présente, chargée par nom comme le reste du code.
    LIB.get_or_init(|| unsafe { libloading::Library::new("kernel32.dll") }.ok())
        .as_ref()
}

#[cfg(windows)]
fn windows_ram_mb() -> (Option<f64>, Option<f64>) {
    use std::ffi::c_void;
    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    unsafe {
        let Some(kernel) = kernel32() else {
            return (None, None);
        };
        let Ok(get_current) = kernel
            .get::<unsafe extern "system" fn() -> *mut c_void>(b"GetCurrentProcess\0")
        else {
            return (None, None);
        };
        let Ok(get_info) = kernel.get::<
            unsafe extern "system" fn(*mut c_void, *mut ProcessMemoryCounters, u32) -> i32,
        >(b"K32GetProcessMemoryInfo\0") else {
            return (None, None);
        };
        let mut counters = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
        };
        let ok = get_info(get_current(), &mut counters, counters.cb);
        if ok == 0 {
            return (None, None);
        }
        let mb = |bytes: usize| (bytes > 0).then(|| bytes as f64 / 1_048_576.0);
        (mb(counters.working_set_size), mb(counters.peak_working_set_size))
    }
}

#[cfg(windows)]
fn windows_cpu_total() -> Option<Duration> {
    use std::ffi::c_void;
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    impl FileTime {
        fn to_duration(self) -> Duration {
            // FILETIME : intervalles de 100 ns.
            let ticks = ((self.high as u64) << 32) | self.low as u64;
            Duration::from_nanos(ticks.saturating_mul(100))
        }
    }
    unsafe {
        let kernel = kernel32()?;
        let get_current: libloading::Symbol<unsafe extern "system" fn() -> *mut c_void> =
            kernel.get(b"GetCurrentProcess\0").ok()?;
        let get_times: libloading::Symbol<
            unsafe extern "system" fn(
                *mut c_void,
                *mut FileTime,
                *mut FileTime,
                *mut FileTime,
                *mut FileTime,
            ) -> i32,
        > = kernel.get(b"GetProcessTimes\0").ok()?;
        let (mut creation, mut exit, mut kernel_time, mut user_time) =
            (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
        let ok = get_times(
            get_current(),
            &mut creation,
            &mut exit,
            &mut kernel_time,
            &mut user_time,
        );
        (ok != 0).then(|| kernel_time.to_duration() + user_time.to_duration())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesures_base() {
        let mut m = Metrics::new();
        m.record_render((1920, 1080), Duration::from_millis(2));
        m.record_render((1280, 720), Duration::from_millis(4));
        assert_eq!(m.frames, 2);
        assert_eq!(m.resizes, 1);
        assert!((m.render_avg_ms() - 3.0).abs() < 0.01);
        assert!(m.summary().contains("rendus 2"));
    }

    #[test]
    fn p95_borne_et_anneau_limite() {
        let mut m = Metrics::new();
        for i in 1..=100u64 {
            m.record_render((800, 600), Duration::from_millis(i));
        }
        let p95 = m.snapshot().render_p95_ms.unwrap();
        assert!((p95 - 95.0).abs() < 0.01, "p95={p95}");
        for _ in 0..1000 {
            m.record_render((800, 600), Duration::from_millis(1));
        }
        assert_eq!(m.render_ring.len(), RENDER_RING);
        assert!(m.snapshot().render_p95_ms.unwrap() <= 1.01);
    }

    #[test]
    fn fps_perime_retombe_a_zero() {
        let mut m = Metrics::new();
        let t0 = Instant::now();
        m.record_render_at((800, 600), Duration::from_millis(1), t0);
        m.record_render_at((800, 600), Duration::from_millis(1), t0 + Duration::from_secs(1));
        assert!(m.render_fps_at(t0 + Duration::from_secs(1)) > 0.0);
        assert_eq!(m.render_fps_at(t0 + Duration::from_secs(10)), 0.0);
    }

    #[test]
    fn frame_times_repos_exclu_images_longues_comptees() {
        let mut m = Metrics::new();
        let t0 = Instant::now();
        // Animation continue à ~144 Hz : intervalles 7 ms.
        for i in 0..20u64 {
            m.record_render_at((800, 600), Duration::from_millis(1), t0 + Duration::from_millis(i * 7));
        }
        // Une saccade de 40 ms, puis une pause de 5 s (repos).
        m.record_render_at((800, 600), Duration::from_millis(1), t0 + Duration::from_millis(19 * 7 + 40));
        m.record_render_at((800, 600), Duration::from_millis(1), t0 + Duration::from_secs(6));
        let s = m.snapshot();
        assert_eq!(s.frame_intervals, 20, "pause exclue : {s:?}");
        assert_eq!(s.long_frames, 1);
        let p95 = s.frame_interval_p95_ms.unwrap();
        assert!(p95 <= 40.0 && p95 >= 7.0, "p95 frame {p95}");
        assert!(m.summary().contains("images longues 1/20 (5.0 %) (blocages 0)"));
        assert!(s.frame_interval_max_ms.unwrap() > 25.0);
        assert!((s.long_frame_percent.unwrap() - 5.0).abs() < 0.01);
    }

    #[test]
    fn drops_pic_et_negatifs_rejetes() {
        let mut m = Metrics::new();
        m.record_frame_drops(12);
        m.record_frame_drops(3); // nouveau fichier : compteur reparti
        m.record_frame_drops(-5);
        let s = m.snapshot();
        assert_eq!(s.frame_drops, Some(3));
        assert_eq!(s.frame_drops_peak, Some(12));
    }

    #[test]
    fn cpu_pourcentage_d_un_coeur() {
        assert_eq!(cpu_percent(Duration::from_millis(500), Duration::from_secs(1)), Some(50.0));
        assert_eq!(cpu_percent(Duration::from_secs(2), Duration::from_secs(1)), Some(200.0));
        assert_eq!(cpu_percent(Duration::from_millis(10), Duration::from_millis(50)), None);
        assert_eq!(cpu_percent(Duration::from_secs(3600), Duration::from_secs(1)), Some(6400.0));
    }

    #[test]
    fn echantillon_ram_pic_et_cpu() {
        let mut m = Metrics::new();
        let t0 = Instant::now();
        m.sample_at(t0, Some(200.0), Some(260.0), Some(Duration::from_secs(10)));
        assert_eq!(m.snapshot().cpu_percent, None, "premier échantillon : pas de delta");
        m.sample_at(t0 + Duration::from_secs(2), Some(180.0), None, Some(Duration::from_secs(11)));
        let s = m.snapshot();
        assert_eq!(s.ram_mb, Some(180.0));
        assert_eq!(s.ram_peak_mb, Some(260.0));
        assert_eq!(s.cpu_percent, Some(50.0));
        // Valeurs absurdes ignorées, jamais affichées.
        m.sample_at(t0 + Duration::from_secs(3), Some(f64::NAN), Some(-1.0), None);
        assert_eq!(m.snapshot().ram_mb, Some(180.0));
    }

    #[cfg(not(windows))]
    #[test]
    fn parse_linux_stat_et_status() {
        // Nom de commande avec espaces et parenthèse.
        let stat = "123 (pandia (neuf) x) S 1 2 3 4 5 6 7 8 9 10 150 50 0 0";
        assert_eq!(parse_linux_stat_cpu_ticks(stat), Some(200));
        assert_eq!(parse_linux_stat_cpu_ticks("garbage"), None);
        let (rss, hwm) = parse_linux_status_ram("VmHWM:\t  307200 kB\nVmRSS:\t  204800 kB\n");
        assert_eq!(rss, Some(200.0));
        assert_eq!(hwm, Some(300.0));
    }

    #[test]
    fn mesures_reelles_processus() {
        // Le processus de test lui-même : RAM et CPU lisibles
        // sur Linux comme sur Windows, valeurs plausibles.
        let mut m = Metrics::new();
        m.sample();
        std::thread::sleep(Duration::from_millis(600));
        m.sample();
        let s = m.snapshot();
        assert!(s.ram_mb.unwrap_or(0.0) > 0.0, "RAM réelle : {s:?}");
        assert!(s.ram_peak_mb.unwrap_or(0.0) >= s.ram_mb.unwrap_or(0.0));
        assert!(s.cpu_percent.is_some(), "CPU réel : {s:?}");
    }
}
