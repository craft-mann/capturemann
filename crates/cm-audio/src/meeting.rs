//! Who else is using the microphone, and whether to ask about recording (VOC-5, 0.4.0 N3).
//!
//! The system parts (`sys::mic_users`) only list the programs that capture audio now; no sound
//! is read. This file holds what is the same everywhere: which programs are meeting apps or
//! browsers, and when a new one is worth one question.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::app_audio::{exe_id, ProcInfo};

/// A program capturing the microphone now, as the system names it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MicUser {
    /// The program first, then the programs that started it (a call app's microphone is often
    /// held by a helper: a browser's audio process, a WebView). macOS: bundle ids; Windows:
    /// lower-case program file names; Linux: `application.process.binary`.
    pub ids: Vec<String>,
}

impl MicUser {
    pub fn new(id: impl Into<String>) -> MicUser {
        MicUser {
            ids: vec![id.into()],
        }
    }
}

/// Windows: the microphone users from the capture sessions `(pid, active)` and the process list:
/// each active one with its parents, `own` and its children left out.
pub fn users_from_sessions(sessions: &[(u32, bool)], procs: &[ProcInfo], own: u32) -> Vec<MicUser> {
    sessions
        .iter()
        .filter(|(pid, active)| *active && *pid != 0)
        .filter_map(|(pid, _)| {
            let mut ids = Vec::new();
            let mut p = *pid;
            // Bounded: a reused parent id can make a loop.
            for _ in 0..8 {
                if p == own {
                    return None;
                }
                let Some(me) = procs.iter().find(|x| x.pid == p) else {
                    break;
                };
                ids.push(exe_id(&me.exe));
                if me.parent == p || me.parent == 0 {
                    break;
                }
                p = me.parent;
            }
            (!ids.is_empty()).then_some(MicUser { ids })
        })
        .collect()
}

/// A meeting app or a browser that uses the microphone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeetingApp {
    /// What `system_audio: { app }` takes on this system (AUD-2).
    pub id: String,
    /// The product name shown in the notice.
    pub name: &'static str,
    /// A web browser: the notice says "Microphone in use in", never a web service.
    pub browser: bool,
}

struct Known {
    name: &'static str,
    browser: bool,
    /// macOS bundle ids; a helper's id is the bundle id followed by a dot and more.
    bundles: &'static [&'static str],
    /// Windows program files and Linux binaries, lower case.
    programs: &'static [&'static str],
}

const fn call(
    name: &'static str,
    bundles: &'static [&'static str],
    programs: &'static [&'static str],
) -> Known {
    Known {
        name,
        browser: false,
        bundles,
        programs,
    }
}

const fn browser(
    name: &'static str,
    bundles: &'static [&'static str],
    programs: &'static [&'static str],
) -> Known {
    Known {
        name,
        browser: true,
        bundles,
        programs,
    }
}

/// The apps the notice is about (VOC-5): one table, an entry per product.
const KNOWN: &[Known] = &[
    call("Zoom", &["us.zoom.xos"], &["zoom.exe", "zoom"]),
    call(
        "Teams",
        &["com.microsoft.teams2", "com.microsoft.teams"],
        &["ms-teams.exe", "teams.exe", "teams", "teams-for-linux"],
    ),
    call(
        "Slack",
        &["com.tinyspeck.slackmacgap"],
        &["slack.exe", "slack"],
    ),
    call(
        "Webex",
        &["Cisco-Systems.Spark", "com.webex.meetingmanager"],
        &[
            "webex.exe",
            "ciscocollabhost.exe",
            "ciscocollabhost",
            "atmgr.exe",
        ],
    ),
    browser(
        "Chrome",
        &["com.google.Chrome"],
        &["chrome.exe", "chrome", "google-chrome"],
    ),
    browser(
        "Chromium",
        &["org.chromium.Chromium"],
        &["chromium", "chromium-browser"],
    ),
    browser(
        "Edge",
        &["com.microsoft.edgemac"],
        &["msedge.exe", "msedge"],
    ),
    browser(
        "Firefox",
        &["org.mozilla.firefox"],
        &["firefox.exe", "firefox", "firefox-bin"],
    ),
    browser("Brave", &["com.brave.Browser"], &["brave.exe", "brave"]),
    browser("Arc", &["company.thebrowser.Browser"], &["arc.exe"]),
    browser("Safari", &["com.apple.Safari", "com.apple.WebKit.GPU"], &[]),
];

/// The meeting app or browser behind `user`, if it is one: the first of its ids that is known.
pub fn classify(user: &MicUser) -> Option<MeetingApp> {
    user.ids.iter().find_map(|id| {
        let lower = id.to_lowercase();
        KNOWN.iter().find_map(|k| {
            let bundle = k.bundles.iter().find(|b| {
                let b = b.to_lowercase();
                lower == b || lower.strip_prefix(&b).is_some_and(|r| r.starts_with('.'))
            });
            // A macOS helper is recorded as its app; elsewhere the program is the app id.
            let app_id = match bundle {
                Some(b) => (*b).to_string(),
                None if k.programs.contains(&lower.as_str()) => id.clone(),
                None => return None,
            };
            Some(MeetingApp {
                id: app_id,
                name: k.name,
                browser: k.browser,
            })
        })
    })
}

/// How long an app must have left the microphone alone before a new use is a new call.
pub const NEW_CALL_AFTER: Duration = Duration::from_secs(60);

/// Remembers which apps were already seen using the microphone, so a call is asked about once.
#[derive(Debug, Default)]
pub struct MeetingWatch {
    /// App name -> when it was last seen using the microphone.
    seen: HashMap<&'static str, Instant>,
}

impl MeetingWatch {
    /// Takes one reading of the microphone users and returns the apps to ask about now.
    /// `quiet` (a recording is running) and `never` (app names the user turned down for good)
    /// still count as seen, so no question follows later for the same call.
    pub fn observe(
        &mut self,
        now: Instant,
        users: &[MicUser],
        quiet: bool,
        never: &[String],
    ) -> Vec<MeetingApp> {
        self.seen
            .retain(|_, last| now.saturating_duration_since(*last) < NEW_CALL_AFTER);
        let mut ask = Vec::new();
        for app in users.iter().filter_map(classify) {
            let new = self.seen.insert(app.name, now).is_none();
            if new && !quiet && !never.iter().any(|n| n == app.name) {
                ask.push(app);
            }
        }
        ask
    }

    /// Forgets everything (the switch was turned off).
    pub fn clear(&mut self) {
        self.seen.clear();
    }
}

/// Whether this system can say who uses the microphone, and why not when it cannot.
pub fn meeting_notice_support() -> (bool, Option<String>) {
    crate::sys::mic_users_support()
}

/// The programs capturing the microphone now, CaptureMann itself left out. Reads no sound and
/// never prompts for a permission.
pub fn mic_users() -> Result<Vec<MicUser>, cm_core::CmError> {
    crate::sys::mic_users()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn users(ids: &[&str]) -> Vec<MicUser> {
        ids.iter().map(|i| MicUser::new(*i)).collect()
    }

    /// VOC-5.AC2, AC3, AC8: meeting apps and browsers are known by every system's names, helpers
    /// count as their app, other programs are not meetings.
    #[test]
    fn voc_5_ac8_helpers_and_programs_are_named_as_their_app() {
        let c = |id: &str| classify(&MicUser::new(id)).map(|a| (a.id, a.name, a.browser));
        assert_eq!(
            c("com.google.Chrome.helper"),
            Some(("com.google.Chrome".into(), "Chrome", true))
        );
        assert_eq!(
            c("us.zoom.xos"),
            Some(("us.zoom.xos".into(), "Zoom", false))
        );
        assert_eq!(c("firefox"), Some(("firefox".into(), "Firefox", true)));
        assert_eq!(c("com.apple.VoiceMemos"), None);
        assert_eq!(c("dictation.exe"), None);
        // A bundle id is a whole name, not a text prefix.
        assert_eq!(c("us.zoom.xosphere"), None);
        // Teams on Windows: the WebView holds the microphone, its parent is the app.
        let webview = MicUser {
            ids: vec!["msedgewebview2.exe".into(), "ms-teams.exe".into()],
        };
        let a = classify(&webview).unwrap();
        assert_eq!((a.id.as_str(), a.name), ("ms-teams.exe", "Teams"));
    }

    /// VOC-5.AC4, AC8 (Windows): only active capture sessions, with their parents; our own
    /// process tree is not a call.
    #[test]
    fn voc_5_windows_sessions_carry_their_parents() {
        let p = |pid, parent, exe: &str| ProcInfo {
            pid,
            parent,
            exe: exe.into(),
        };
        let procs = [
            p(100, 0, "explorer.exe"),
            p(200, 100, "ms-teams.exe"),
            p(210, 200, "msedgewebview2.exe"),
            p(300, 100, "zoom.exe"),
            p(500, 100, "capturemann.exe"),
            p(510, 500, "helper.exe"),
        ];
        let got = users_from_sessions(
            &[
                (210, true),
                (300, false),
                (500, true),
                (510, true),
                (0, true),
            ],
            &procs,
            500,
        );
        assert_eq!(got.len(), 1);
        assert_eq!(classify(&got[0]).unwrap().name, "Teams");
    }

    /// VOC-5.AC4 to AC6: one question per call, none while recording or for a refused app.
    #[test]
    fn voc_5_ac5_a_call_is_asked_about_once() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let mut w = MeetingWatch::default();
        let names = |v: Vec<MeetingApp>| v.into_iter().map(|a| a.name).collect::<Vec<_>>();
        let zoom = users(&["zoom"]);
        assert_eq!(names(w.observe(t, &zoom, false, &[])), ["Zoom"]);
        assert!(w.observe(t + s(3), &zoom, false, &[]).is_empty());
        // Muted for half a minute, then back: the same call.
        assert!(w.observe(t + s(30), &[], false, &[]).is_empty());
        assert!(w.observe(t + s(33), &zoom, false, &[]).is_empty());
        // Left alone for a minute: a new call.
        assert_eq!(names(w.observe(t + s(100), &zoom, false, &[])), ["Zoom"]);
        // A call that starts during a recording is not asked about afterwards either.
        let slack = users(&["slack"]);
        assert!(w.observe(t + s(200), &slack, true, &[]).is_empty());
        assert!(w.observe(t + s(203), &slack, false, &[]).is_empty());
        let never = vec!["Chrome".to_string()];
        assert!(w
            .observe(t + s(300), &users(&["chrome"]), false, &never)
            .is_empty());
        w.clear();
        assert_eq!(names(w.observe(t + s(301), &slack, false, &[])), ["Slack"]);
    }
}
