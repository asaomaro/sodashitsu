pub mod audio_recording;
pub mod conversation;
pub mod extension_actions;
pub mod extension_notices;
#[cfg(all(target_os = "linux", feature = "native-ui"))]
pub mod materials;
pub mod notice_detail;
pub mod notices;
pub mod os_speech;
pub mod portrait_catalog;
#[cfg(all(target_os = "linux", feature = "native-ui"))]
pub mod preferences;
#[cfg(target_os = "linux")]
pub mod reminder_voice;
pub mod reminders;
#[cfg(any(
    all(target_os = "linux", feature = "native-ui"),
    feature = "native-windows-capture"
))]
pub mod screenshot;
#[cfg(target_os = "linux")]
pub mod settings_voice;
pub mod terminal_panel;
#[cfg(target_os = "linux")]
pub mod voice_profile;
pub mod windows_assistant;
#[cfg(target_os = "windows")]
pub mod windows_native_ui;
#[cfg(target_os = "windows")]
pub mod windows_terminal_ui;
pub mod windows_voice;
