pub mod config;
#[cfg(feature = "files")]
pub mod download;
pub mod hotkey;
pub mod hud_placement;
pub mod insertion;
pub mod install_location;
pub mod spoken_endings;

#[cfg(feature = "runtime")]
pub mod audio;
#[cfg(feature = "runtime")]
pub mod clip_archive;
#[cfg(feature = "runtime")]
pub mod engine;
#[cfg(feature = "runtime")]
pub mod insert;
#[cfg(feature = "runtime")]
pub mod output;
#[cfg(feature = "runtime")]
pub mod transcribe;
pub mod transcript;
pub mod uk_english;

#[cfg(all(feature = "runtime", target_os = "linux"))]
pub mod linux_insert;
#[cfg(all(feature = "runtime", target_os = "linux"))]
pub mod linux_output;
#[cfg(all(feature = "runtime", target_os = "macos"))]
pub mod mac_ax;
#[cfg(all(feature = "runtime", target_os = "macos"))]
pub mod mac_hotkey;
#[cfg(target_os = "macos")]
pub mod mac_mic;
#[cfg(all(feature = "runtime", target_os = "macos"))]
pub mod mac_output;
#[cfg(all(feature = "runtime", target_os = "macos"))]
pub mod mac_paste;
#[cfg(all(feature = "runtime", target_os = "linux"))]
pub mod rdev_hotkey;
#[cfg(all(feature = "runtime", target_os = "windows"))]
pub mod win_capture;
#[cfg(all(feature = "runtime", target_os = "windows"))]
pub mod win_hotkey;
#[cfg(all(feature = "runtime", target_os = "windows"))]
pub mod win_insert;
#[cfg(all(feature = "runtime", target_os = "windows"))]
pub mod win_output;
