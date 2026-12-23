//! Fondations du lecteur neuf Pandia façon IINA.
//! Prototype 0B : composition vidéo libmpv sous Slint.

pub mod about;
pub mod accessibility;
pub mod atomic_write;
pub mod clipboard;
pub mod actions;
pub mod aspect_lock;
pub mod context_menu;
pub mod cover_art;
pub mod custom_crop;
pub mod default_apps;
pub mod diagnostic;
pub mod delogo;
pub mod audio_devices;
pub mod equalizer;
pub mod events;
pub mod fullscreen_status;
pub mod history;
pub mod home_thumbnails;
pub mod inspector;
pub mod install;
pub mod jump_list;
pub mod launch;
pub mod media_keys;
pub mod menu_nav;
pub mod menus;
pub mod music_mode;
pub mod osd_settings;
pub mod osd_time;
pub mod panels;
pub mod pause_conditions;
pub mod playlist_ops;
pub mod power;
pub mod resume;
pub mod saved_filters;
pub mod screenshot;
pub mod seek_preview;
pub mod seek_thumbnails;
pub mod single_instance;
pub mod smtc;
pub mod shortcuts;
pub mod layout;
pub mod log_window;
pub mod metrics;
pub mod mpv;
pub mod settings;
pub mod settings_window;
pub mod state;
pub mod taskbar;
pub mod theme;
pub mod tracks;
pub mod trash;
pub mod update_network;
pub mod update_trigger;
pub mod window_chrome;

pub fn fmt_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "0:00".into();
    }
    let s = seconds as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn temps() {
        assert_eq!(fmt_time(0.0), "0:00");
        assert_eq!(fmt_time(65.0), "1:05");
        assert_eq!(fmt_time(3661.0), "1:01:01");
        assert_eq!(fmt_time(f64::NAN), "0:00");
    }
}
