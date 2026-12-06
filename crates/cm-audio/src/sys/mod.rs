//! Platform bindings. All `unsafe` in this crate lives under this module, each block with a SAFETY
//! comment.

#[cfg(target_os = "macos")]
pub mod mac_mic_users;
#[cfg(target_os = "macos")]
pub mod mac_permission;
#[cfg(target_os = "macos")]
pub mod mac_sck;
#[cfg(windows)]
pub mod win_consent;
#[cfg(windows)]
pub mod win_process_loopback;

pub mod linux_pipewire;
pub mod pw_registry;

use crate::app_audio::{AudioApp, SystemAudioScope};
#[allow(unused_imports)] // which ones depends on the OS
use crate::source::{AudioSource, DeviceSelector, SourceFactory};

/// The system-audio source of this OS (AUD-2), for all sounds or one app (0.4.0 N2).
pub fn system_audio_factory(
    exclude_bundle_ids: Vec<String>,
    scope: SystemAudioScope,
) -> SourceFactory {
    #[cfg(target_os = "macos")]
    {
        Box::new(move |_sel: &DeviceSelector| {
            Ok(
                Box::new(mac_sck::SckAudioSource::open(&exclude_bundle_ids, &scope)?)
                    as Box<dyn AudioSource>,
            )
        })
    }
    #[cfg(target_os = "windows")]
    {
        let _ = &exclude_bundle_ids;
        Box::new(move |_sel: &DeviceSelector| {
            if let SystemAudioScope::App { id } = &scope {
                // Only the process loopback can pick an app; an older Windows says so.
                let (ok, why) = app_filter_support();
                if !ok {
                    return Err(cm_core::CmError::not_implemented(why.unwrap_or_default()));
                }
                return Ok(
                    Box::new(win_process_loopback::ProcessLoopbackSource::for_app(id)?)
                        as Box<dyn AudioSource>,
                );
            }
            // Without our own sound where Windows allows it (process loopback), else the plain
            // loopback of the default output.
            if win_process_loopback::available() {
                return Ok(Box::new(win_process_loopback::ProcessLoopbackSource::new())
                    as Box<dyn AudioSource>);
            }
            Ok(
                Box::new(crate::cpal_source::CpalSource::open_default_output_loopback()?)
                    as Box<dyn AudioSource>,
            )
        })
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        // Linux: the monitor of the default sink through PipeWire, or one app's output stream
        // (answers `not_implemented` on any other system). Our own audio cannot be excluded.
        let _ = &exclude_bundle_ids;
        match scope {
            SystemAudioScope::All => linux_pipewire::monitor_factory(),
            SystemAudioScope::App { id } => linux_pipewire::app_factory(id),
        }
    }
}

/// Whether this system can record one app (0.4.0 N2), and why not.
pub fn app_filter_support() -> (bool, Option<String>) {
    #[cfg(target_os = "macos")]
    {
        let ok = mac_sck::macos_major_version() >= 13;
        (
            ok,
            (!ok).then(|| "Recording one app needs macOS 13 or later.".to_string()),
        )
    }
    #[cfg(target_os = "windows")]
    {
        let ok = win_process_loopback::available();
        (
            ok,
            (!ok).then(|| {
                "Recording one app needs Windows 10 version 2004 (build 19041) or later."
                    .to_string()
            }),
        )
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let ok = linux_pipewire::available();
        (
            ok,
            (!ok).then(|| "Recording one app needs PipeWire (not running here).".to_string()),
        )
    }
}

/// The apps of this system that can be recorded on their own now (unsorted).
pub fn audio_apps() -> Result<Vec<AudioApp>, cm_core::CmError> {
    #[cfg(target_os = "macos")]
    {
        mac_sck::running_apps()
    }
    #[cfg(target_os = "windows")]
    {
        win_process_loopback::audio_apps()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        linux_pipewire::audio_apps()
    }
}

/// Whether this system says who uses the microphone (VOC-5), and why not.
pub fn mic_users_support() -> (bool, Option<String>) {
    #[cfg(target_os = "macos")]
    {
        let ok = mac_sck::macos_major_version() >= 14 && mac_mic_users::available();
        (ok, (!ok).then(|| "Needs macOS 14 or later.".to_string()))
    }
    #[cfg(target_os = "windows")]
    {
        (true, None)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let ok = linux_pipewire::available();
        (
            ok,
            (!ok).then(|| "Needs PipeWire (not running here).".to_string()),
        )
    }
}

/// The programs capturing a microphone now, CaptureMann left out (VOC-5).
pub fn mic_users() -> Result<Vec<crate::meeting::MicUser>, cm_core::CmError> {
    #[cfg(target_os = "macos")]
    {
        if !mic_users_support().0 {
            return Ok(Vec::new());
        }
        mac_mic_users::mic_users()
    }
    #[cfg(target_os = "windows")]
    {
        win_process_loopback::mic_users()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        linux_pipewire::mic_users()
    }
}
