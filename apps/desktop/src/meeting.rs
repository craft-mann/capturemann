//! The notice when a meeting starts (VOC-5, 0.4.0 N3): the settings and what the notice says.
//! Who uses the microphone and when to ask is `cm_audio::meeting`; the loop that reads it is
//! `ui::app::watch`.

use cm_audio::MeetingApp;
use cm_i18n::{tr, tr_ctx};
use serde_json::{Map, Value};

use crate::toast::{ToastAction, ToastKind, ToastSpec};

/// The switch, off by default (VOC-5.AC1). App-only: no agent can write it.
pub const KEY_NOTICE: &str = "meetings.notice";
/// Names of the apps the user said **Never ask** for.
pub const KEY_NEVER_ASK: &str = "meetings.never_ask";

pub fn enabled(s: &Map<String, Value>) -> bool {
    s.get(KEY_NOTICE).and_then(Value::as_bool).unwrap_or(false)
}

pub fn never_ask(s: &Map<String, Value>) -> Vec<String> {
    s.get(KEY_NEVER_ASK)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

/// The list with `name` added (once), as stored.
pub fn with_never_ask(mut list: Vec<String>, name: &str) -> Vec<String> {
    if !list.iter().any(|n| n == name) {
        list.push(name.to_string());
    }
    list
}

/// The question about one app (VOC-5.AC2): a browser is "Microphone in use", never a service.
pub fn notice(app: &MeetingApp) -> ToastSpec {
    let app = app.clone();
    ToastSpec::live(move || {
        let title = if app.browser {
            tr!("Microphone in use in {app}", app = app.name)
        } else {
            tr!("Meeting detected in {app}", app = app.name)
        };
        ToastSpec::new(ToastKind::Info, title)
            .body(tr!("Record audio?"))
            .button(
                tr_ctx!("button", "Record"),
                ToastAction::MeetingRecord(app.id.clone()),
            )
            .button(tr!("Not now"), ToastAction::MeetingNotNow)
            .button(
                tr!("Never ask for {app}", app = app.name),
                ToastAction::MeetingNeverAsk(app.name.to_string()),
            )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn voc_5_ac1_off_by_default_and_never_ask_is_kept_once() {
        let mut s = Map::new();
        assert!(!enabled(&s));
        s.insert(KEY_NOTICE.into(), json!(true));
        s.insert(KEY_NEVER_ASK.into(), json!(["Slack"]));
        assert!(enabled(&s));
        let list = with_never_ask(never_ask(&s), "Zoom");
        assert_eq!(with_never_ask(list, "Zoom"), ["Slack", "Zoom"]);
    }

    /// VOC-5.AC2, AC7: the wording differs for a browser; the notice stays until answered.
    #[test]
    fn voc_5_ac2_the_notice_names_the_app() {
        let app = |name, browser| MeetingApp {
            id: "x".into(),
            name,
            browser,
        };
        let zoom = notice(&app("Zoom", false));
        assert_eq!(zoom.title, tr!("Meeting detected in {app}", app = "Zoom"));
        assert_eq!(zoom.buttons.len(), 3);
        assert_eq!(
            zoom.buttons[0].action,
            ToastAction::MeetingRecord("x".into())
        );
        let chrome = notice(&app("Chrome", true));
        assert_eq!(
            chrome.title,
            tr!("Microphone in use in {app}", app = "Chrome")
        );
        let mut q = crate::toast::ToastQueue::default();
        q.push(chrome, std::time::Instant::now());
        assert!(q.toasts()[0].sticky());
    }
}
