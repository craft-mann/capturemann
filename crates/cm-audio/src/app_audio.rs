//! One app's sound as the system-audio track (AUD-2.AC4 to AC7, 0.4.0 N2).
//!
//! The Record sheet and `start_recording { system_audio: { app } }` choose **All sounds** or one
//! app. Each system names an app its own way, and the id is what the list gives and the recording
//! takes back:
//!
//! * macOS: the bundle id (`com.google.Chrome`); ScreenCaptureKit's application filter.
//! * Windows: the program file name, lower case (`chrome.exe`); WASAPI process loopback in
//!   include mode on the program's top process (its whole process tree), Windows 10 build 19041
//!   or later.
//! * Linux: the PipeWire `application.process.binary` of an output stream (else its
//!   `application.name`); the recording links to that stream node.
//!
//! A browser is one app: choosing it records every tab.

use serde::{Deserialize, Serialize};

/// An app that can be recorded on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioApp {
    /// What `system_audio: { app }` takes (see the module notes).
    pub id: String,
    /// What a person sees.
    pub name: String,
    /// Whether it plays sound now; `None` where the system cannot tell (macOS lists running apps).
    pub playing: Option<bool>,
}

/// What the system-audio track records.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum SystemAudioScope {
    /// Everything the computer plays (CaptureMann's own sound left out where the system allows).
    #[default]
    All,
    /// One app, by [`AudioApp::id`].
    App { id: String },
}

impl SystemAudioScope {
    pub fn app(&self) -> Option<&str> {
        match self {
            SystemAudioScope::All => None,
            SystemAudioScope::App { id } => Some(id),
        }
    }
}

/// The message of the `not_found` error when the chosen app is not there at the start.
pub fn app_not_running_message(id: &str) -> String {
    format!(
        "The app \"{id}\" is not playing sound or not running now. Start it (and its sound), or record All sounds."
    )
}

/// Sorts a list for the picker: apps playing sound first, then by name; one entry per id.
pub fn sort_apps(mut apps: Vec<AudioApp>) -> Vec<AudioApp> {
    apps.sort_by(|a, b| {
        let p = |x: &AudioApp| x.playing == Some(true);
        p(b).cmp(&p(a))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut out: Vec<AudioApp> = Vec::with_capacity(apps.len());
    for a in apps {
        match out.iter_mut().find(|o| o.id == a.id) {
            // Two processes of one app: playing if either plays.
            Some(o) => {
                if a.playing == Some(true) {
                    o.playing = Some(true);
                }
            }
            None => out.push(a),
        }
    }
    out
}

/// One process as Windows lists it (a snapshot of all processes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    pub parent: u32,
    /// The program file name (`chrome.exe`).
    pub exe: String,
}

/// The app id of a program file name: lower case (`Chrome.EXE` -> `chrome.exe`).
pub fn exe_id(exe: &str) -> String {
    exe.trim().to_lowercase()
}

fn exe_name(exe: &str) -> String {
    let e = exe.trim();
    let stem = e
        .len()
        .checked_sub(4)
        .filter(|&i| e.is_char_boundary(i) && e[i..].eq_ignore_ascii_case(".exe"))
        .map_or(e, |i| &e[..i]);
    stem.to_string()
}

/// Windows: the app list from the audio sessions of the output (`(pid, active)`; pid 0 is the
/// system sounds) and the process list; CaptureMann (`own`) and its children are left out.
pub fn apps_from_sessions(sessions: &[(u32, bool)], procs: &[ProcInfo], own: u32) -> Vec<AudioApp> {
    let ours = |pid: u32| {
        let mut p = pid;
        for _ in 0..64 {
            if p == own {
                return true;
            }
            match procs.iter().find(|x| x.pid == p) {
                Some(x) if x.parent != p && x.parent != 0 => p = x.parent,
                _ => return false,
            }
        }
        false
    };
    sessions
        .iter()
        .filter(|(pid, _)| *pid != 0 && !ours(*pid))
        .filter_map(|(pid, active)| {
            let p = procs.iter().find(|x| x.pid == *pid)?;
            Some(AudioApp {
                id: exe_id(&p.exe),
                name: exe_name(&p.exe),
                playing: Some(*active),
            })
        })
        .collect()
}

/// Windows: the process to capture for app `id` in include mode (its whole tree is recorded):
/// the top process of that program (a browser's sound comes from a child process), starting
/// from one that has an active audio session, else one with any session, else any process of the
/// program. `None` when the program is not running.
pub fn app_root_pid(id: &str, sessions: &[(u32, bool)], procs: &[ProcInfo]) -> Option<u32> {
    let id = exe_id(id);
    let of_app = |pid: u32| procs.iter().any(|p| p.pid == pid && exe_id(&p.exe) == id);
    let start = sessions
        .iter()
        .filter(|(pid, active)| *active && of_app(*pid))
        .chain(sessions.iter().filter(|(pid, _)| of_app(*pid)))
        .map(|(pid, _)| *pid)
        .next()
        .or_else(|| procs.iter().find(|p| exe_id(&p.exe) == id).map(|p| p.pid))?;
    let mut top = start;
    for _ in 0..64 {
        let Some(me) = procs.iter().find(|p| p.pid == top) else {
            break;
        };
        match procs.iter().find(|p| p.pid == me.parent) {
            Some(parent) if parent.pid != top && exe_id(&parent.exe) == id => top = parent.pid,
            _ => break,
        }
    }
    Some(top)
}

/// Whether this system can record one app, and why not when it cannot.
pub fn app_filter_support() -> (bool, Option<String>) {
    crate::sys::app_filter_support()
}

/// The apps that can be recorded on their own now (CaptureMann itself left out), sorted by
/// [`sort_apps`]. Never prompts for a permission.
pub fn audio_apps() -> Result<Vec<AudioApp>, cm_core::CmError> {
    Ok(sort_apps(crate::sys::audio_apps()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, playing: Option<bool>) -> AudioApp {
        AudioApp {
            id: id.into(),
            name: name.into(),
            playing,
        }
    }

    #[test]
    fn playing_apps_come_first_then_by_name_and_ids_are_merged() {
        let apps = sort_apps(vec![
            app("zoom.exe", "Zoom", Some(false)),
            app("chrome.exe", "chrome", Some(false)),
            app("teams.exe", "Teams", Some(true)),
            app("chrome.exe", "chrome", Some(true)),
            app("b.exe", "B", None),
        ]);
        let ids: Vec<&str> = apps.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["chrome.exe", "teams.exe", "b.exe", "zoom.exe"]);
        assert_eq!(apps[0].playing, Some(true));
    }

    fn procs() -> Vec<ProcInfo> {
        let p = |pid, parent, exe: &str| ProcInfo {
            pid,
            parent,
            exe: exe.into(),
        };
        vec![
            p(4, 0, "System"),
            p(100, 4, "explorer.exe"),
            p(200, 100, "Chrome.exe"),
            p(210, 200, "chrome.exe"), // the audio service of the browser
            p(300, 100, "Teams.exe"),
            p(500, 100, "capturemann.exe"),
            p(510, 500, "powershell.exe"), // the chime of the system-audio check
        ]
    }

    /// 0.4.0 N2 (Windows): the sessions become the app list without CaptureMann, its children
    /// and the system sounds; the process recorded is the top process of the program.
    #[test]
    fn windows_sessions_become_apps_and_the_top_process_is_recorded() {
        let sessions = [(0, true), (210, true), (300, false), (510, true)];
        let apps = sort_apps(apps_from_sessions(&sessions, &procs(), 500));
        let got: Vec<(&str, &str, Option<bool>)> = apps
            .iter()
            .map(|a| (a.id.as_str(), a.name.as_str(), a.playing))
            .collect();
        assert_eq!(
            got,
            [
                ("chrome.exe", "chrome", Some(true)),
                ("teams.exe", "Teams", Some(false))
            ]
        );
        assert_eq!(app_root_pid("chrome.exe", &sessions, &procs()), Some(200));
        assert_eq!(app_root_pid("CHROME.EXE", &[], &procs()), Some(200));
        assert_eq!(app_root_pid("teams.exe", &sessions, &procs()), Some(300));
        assert_eq!(app_root_pid("zoom.exe", &sessions, &procs()), None);
    }

    #[test]
    fn the_scope_names_its_app_and_reads_as_json() {
        let s: SystemAudioScope =
            serde_json::from_str(r#"{"kind":"app","id":"com.google.Chrome"}"#).unwrap();
        assert_eq!(s.app(), Some("com.google.Chrome"));
        assert_eq!(SystemAudioScope::default().app(), None);
    }
}
