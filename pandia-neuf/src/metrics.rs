//! Mesures du prototype 0B : temps de rendu, images/s,
//! redimensionnements, mémoire du processus. Redouane 14:23 :
//! aucune limite bloquante — on mesure pour prouver la
//! fluidité/stabilité, pas pour brider.

use std::time::{Duration, Instant};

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
}

impl Metrics {
    pub fn new() -> Self {
        Self { started: Some(Instant::now()), ..Default::default() }
    }
    pub fn record_render(&mut self, size: (u32, u32), took: Duration) {
        if self.last_size != (0, 0) && size != self.last_size {
            self.resizes += 1;
        }
        self.last_size = size;
        self.frames += 1;
        self.render_total += took;
        self.render_max = self.render_max.max(took);
        let now = Instant::now();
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
    pub fn render_avg_ms(&self) -> f64 {
        if self.frames == 0 { 0.0 }
        else { self.render_total.as_secs_f64() * 1000.0 / self.frames as f64 }
    }
    pub fn summary(&self) -> String {
        format!(
            "images {} · {:.1} img/s · rendu moy {:.2} ms max {:.2} ms · resize {} · RAM {}",
            self.frames, self.fps, self.render_avg_ms(),
            self.render_max.as_secs_f64() * 1000.0, self.resizes,
            process_rss_mb().map(|m| format!("{m:.0} Mo")).unwrap_or_else(|| "n/d".into())
        )
    }
}

/// RSS du processus : Linux /proc, Windows
/// K32GetProcessMemoryInfo (kernel32, chargement dynamique,
/// aucune dépendance ajoutée).
pub fn process_rss_mb() -> Option<f64> {
    #[cfg(windows)]
    {
        return windows_rss_mb();
    }
    #[cfg(not(windows))]
    {
        linux_rss_mb()
    }
}

#[cfg(not(windows))]
fn linux_rss_mb() -> Option<f64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: f64 = rest.trim().trim_end_matches("kB").trim().parse().ok()?;
            return Some(kb / 1024.0);
        }
    }
    None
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
        assert!(m.summary().contains("images 2"));
    }
}

#[cfg(windows)]
fn windows_rss_mb() -> Option<f64> {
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
        let kernel = libloading::Library::new("kernel32.dll").ok()?;
        let get_current: libloading::Symbol<unsafe extern "system" fn() -> *mut c_void> =
            kernel.get(b"GetCurrentProcess\0").ok()?;
        let get_info: libloading::Symbol<
            unsafe extern "system" fn(*mut c_void, *mut ProcessMemoryCounters, u32) -> i32,
        > = kernel.get(b"K32GetProcessMemoryInfo\0").ok()?;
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
        if ok != 0 && counters.working_set_size > 0 {
            Some(counters.working_set_size as f64 / 1_048_576.0)
        } else {
            None
        }
    }
}
