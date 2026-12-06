//! What PipeWire's registry says about audio devices (parity matrix NEW-B, AUD-1): the nodes that
//! are microphones or outputs, their names, and which ones are the defaults.
//!
//! It reads the registry the way a user would, through the tools PipeWire ships (`pw-dump` for the
//! whole graph as JSON, `pw-metadata` for one default): no extra library, and the parsing is plain
//! text handling that is tested on every OS with captured output. A system without those tools
//! answers an error and the caller falls back to the one "default" entry. The recorder polls
//! [`default_name`] a few times a minute (a short process), never `pw-dump`.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use serde_json::Value;
use std::process::Stdio;

/// One audio node of the graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PwNode {
    pub id: u64,
    /// `node.name`: stable, what `target.object` takes.
    pub name: String,
    /// `node.description`: what a person sees.
    pub description: String,
    /// `media.class`, e.g. `Audio/Source`.
    pub class: String,
    /// `audio.channels` when the node says it, else 0.
    pub channels: u16,
}

/// An app's output stream (`Stream/Output/Audio`): what "record one app" links to (0.4.0 N2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PwStream {
    pub id: u64,
    /// `object.serial`: what `target.object` takes for a stream (ids are reused, serials not).
    pub serial: Option<u64>,
    /// `application.process.binary`, else `application.name`: the app id the picker shows.
    pub app_id: String,
    /// `application.name`, else the id.
    pub app_name: String,
    /// `application.process.id`.
    pub pid: Option<u32>,
    /// The node is running (sound flows), not idle or suspended.
    pub running: bool,
}

/// The audio part of the registry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Registry {
    pub nodes: Vec<PwNode>,
    /// Apps' output streams.
    pub streams: Vec<PwStream>,
    /// Apps recording from a microphone now (VOC-5): input streams that run and capture
    /// neither an output (system audio) nor a level meter.
    pub mic_streams: Vec<PwStream>,
    /// `node.name` of `default.audio.source` in the `default` metadata.
    pub default_source: Option<String>,
    /// `node.name` of `default.audio.sink`.
    pub default_sink: Option<String>,
}

impl Registry {
    /// Microphones: real and virtual sources (not video sources, not sink monitors).
    pub fn sources(&self) -> impl Iterator<Item = &PwNode> {
        self.nodes
            .iter()
            .filter(|n| n.class == "Audio/Source" || n.class == "Audio/Source/Virtual")
    }

    /// Output devices (sinks); their monitors are what "system audio" records.
    #[allow(dead_code)] // the output picker (system-audio device choice) will use it
    pub fn sinks(&self) -> impl Iterator<Item = &PwNode> {
        self.nodes
            .iter()
            .filter(|n| n.class == "Audio/Sink" || n.class == "Audio/Sink/Virtual")
    }
}

/// Parses the JSON `pw-dump` prints.
pub fn parse_pw_dump(json: &str) -> Result<Registry, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("pw-dump output: {e}"))?;
    let objects = v.as_array().ok_or("pw-dump output is not a list")?;
    let mut reg = Registry::default();
    for o in objects {
        let ty = o.get("type").and_then(Value::as_str).unwrap_or_default();
        if ty == "PipeWire:Interface:Node" {
            let Some(props) = o.pointer("/info/props") else {
                continue;
            };
            let class = props
                .get("media.class")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if class == "Stream/Output/Audio" {
                if let Some(s) = parse_stream(o, props) {
                    reg.streams.push(s);
                }
                continue;
            }
            if class == "Stream/Input/Audio" {
                let flag = |k: &str| match props.get(k) {
                    Some(Value::Bool(b)) => *b,
                    Some(Value::String(s)) => s.trim() == "true",
                    _ => false,
                };
                if let Some(s) = parse_stream(o, props) {
                    if s.running && !flag("stream.capture.sink") && !flag("stream.monitor") {
                        reg.mic_streams.push(s);
                    }
                }
                continue;
            }
            if !class.starts_with("Audio/") {
                continue;
            }
            let Some(name) = props.get("node.name").and_then(Value::as_str) else {
                continue;
            };
            let description = props
                .get("node.description")
                .or_else(|| props.get("node.nick"))
                .and_then(Value::as_str)
                .unwrap_or(name);
            reg.nodes.push(PwNode {
                id: o.get("id").and_then(Value::as_u64).unwrap_or(0),
                name: name.to_string(),
                description: description.to_string(),
                class: class.to_string(),
                channels: props
                    .get("audio.channels")
                    .and_then(Value::as_u64)
                    .and_then(|c| u16::try_from(c).ok())
                    .unwrap_or(0),
            });
        } else if ty == "PipeWire:Interface:Metadata"
            && o.pointer("/props/metadata.name").and_then(Value::as_str) == Some("default")
        {
            for m in o
                .get("metadata")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let key = m.get("key").and_then(Value::as_str).unwrap_or_default();
                let name = m
                    .pointer("/value/name")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                match key {
                    "default.audio.source" => reg.default_source = name,
                    "default.audio.sink" => reg.default_sink = name,
                    _ => {}
                }
            }
        }
    }
    Ok(reg)
}

/// A text or number property (`pw-dump` writes some numbers as strings).
fn num_prop(props: &Value, key: &str) -> Option<u64> {
    match props.get(key)? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn parse_stream(o: &Value, props: &Value) -> Option<PwStream> {
    let text = |k: &str| {
        props
            .get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let name = text("application.name");
    let app_id = text("application.process.binary").or_else(|| name.clone())?;
    Some(PwStream {
        id: o.get("id").and_then(Value::as_u64).unwrap_or(0),
        serial: num_prop(props, "object.serial"),
        app_name: name.unwrap_or_else(|| app_id.clone()),
        app_id,
        pid: num_prop(props, "application.process.id").and_then(|p| u32::try_from(p).ok()),
        running: o.pointer("/info/state").and_then(Value::as_str) == Some("running"),
    })
}

impl Registry {
    /// The apps with an output stream (one entry per stream; [`crate::app_audio::sort_apps`]
    /// merges them), leaving out the process `own_pid`.
    pub fn audio_apps(&self, own_pid: u32) -> Vec<crate::app_audio::AudioApp> {
        self.streams
            .iter()
            .filter(|s| s.pid != Some(own_pid))
            .map(|s| crate::app_audio::AudioApp {
                id: s.app_id.clone(),
                name: s.app_name.clone(),
                playing: Some(s.running),
            })
            .collect()
    }

    /// The apps using a microphone now (VOC-5), leaving out the process `own_pid`.
    pub fn mic_users(&self, own_pid: u32) -> Vec<crate::meeting::MicUser> {
        self.mic_streams
            .iter()
            .filter(|s| s.pid != Some(own_pid))
            .map(|s| crate::meeting::MicUser::new(s.app_id.clone()))
            .collect()
    }

    /// The stream of app `id` to record: a running one first, then the newest (highest id).
    pub fn app_stream(&self, id: &str) -> Option<&PwStream> {
        self.streams
            .iter()
            .filter(|s| s.app_id == id)
            .max_by_key(|s| (s.running, s.id))
    }
}

/// Parses `pw-metadata -n default 0 <key>` output: a line like
/// `update: id:0 key:'default.audio.source' value:'{"name":"alsa_input..."}' type:'Spa:String:JSON'`.
/// A removed default prints no `update` line.
pub fn parse_metadata_default(output: &str, key: &str) -> Option<String> {
    let marker = format!("key:'{key}' value:'");
    let line = output.lines().find(|l| l.contains(&marker))?;
    let rest = &line[line.find(&marker)? + marker.len()..];
    let value = &rest[..rest.find("' type:").unwrap_or(rest.len())];
    let v: Value = serde_json::from_str(value).ok()?;
    v.get("name").and_then(Value::as_str).map(str::to_string)
}

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = cm_platform::process::command(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{program} exited with {}", out.status));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Reads the registry now (one `pw-dump` run, about 50 ms).
pub fn query() -> Result<Registry, String> {
    parse_pw_dump(&run("pw-dump", &[])?)
}

/// The current default for `key` (`default.audio.source` or `default.audio.sink`), one short
/// `pw-metadata` run; `None` when the tool is missing or no default is set.
pub fn default_name(key: &str) -> Option<String> {
    parse_metadata_default(&run("pw-metadata", &["-n", "default", "0", key]).ok()?, key)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Trimmed `pw-dump` of the lab laptop (Ubuntu 24.04, PipeWire 1.0.5) plus a USB headset.
    const DUMP: &str = r#"[
      {"id":0,"type":"PipeWire:Interface:Core","info":{"props":{}}},
      {"id":36,"type":"PipeWire:Interface:Metadata","props":{"metadata.name":"default"},
       "metadata":[
         {"subject":0,"key":"default.video.source","type":"Spa:String:JSON","value":{"name":"v4l2_input.cam"}},
         {"subject":0,"key":"default.audio.sink","type":"Spa:String:JSON","value":{"name":"alsa_output.analog-stereo"}},
         {"subject":0,"key":"default.audio.source","type":"Spa:String:JSON","value":{"name":"alsa_input.usb-headset"}}]},
      {"id":31,"type":"PipeWire:Interface:Metadata","props":{"metadata.name":"settings"},
       "metadata":[{"subject":0,"key":"default.audio.source","value":{"name":"not-this-one"}}]},
      {"id":45,"type":"PipeWire:Interface:Node","info":{"props":{"media.class":"Video/Source","node.name":"v4l2_input.cam","node.description":"Integrated Camera"}}},
      {"id":51,"type":"PipeWire:Interface:Node","info":{"props":{"media.class":"Audio/Sink","node.name":"alsa_output.analog-stereo","node.description":"Built-in Audio Analog Stereo","audio.channels":2}}},
      {"id":52,"type":"PipeWire:Interface:Node","info":{"props":{"media.class":"Audio/Source","node.name":"alsa_input.pci.analog-stereo","node.description":"Built-in Audio Analog Stereo","audio.channels":2}}},
      {"id":70,"type":"PipeWire:Interface:Node","info":{"props":{"media.class":"Audio/Source","node.name":"alsa_input.usb-headset","node.nick":"USB Headset","audio.channels":1}}},
      {"id":71,"type":"PipeWire:Interface:Node","info":{"props":{"media.class":"Stream/Output/Audio","node.name":"firefox"}}},
      {"id":80,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Output/Audio","node.name":"Firefox","object.serial":512,"application.name":"Firefox","application.process.binary":"firefox","application.process.id":"4242"}}},
      {"id":81,"type":"PipeWire:Interface:Node","info":{"state":"idle","props":{"media.class":"Stream/Output/Audio","node.name":"Firefox","object.serial":530,"application.name":"Firefox","application.process.binary":"firefox","application.process.id":4242}}},
      {"id":82,"type":"PipeWire:Interface:Node","info":{"state":"idle","props":{"media.class":"Stream/Output/Audio","node.name":"zoom","object.serial":540,"application.name":"ZOOM VoiceEngine","application.process.binary":"zoom","application.process.id":5000}}},
      {"id":83,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Output/Audio","node.name":"chime","object.serial":541,"application.name":"pw-play","application.process.id":77}}}
    ]"#;

    /// VOC-5: only a running recording of a microphone counts; a capture of the speakers, a
    /// level meter, a waiting stream and our own process do not.
    #[test]
    fn voc_5_only_real_microphone_users_are_listed() {
        let node = |id: u64, binary: &str, state: &str, extra: &str, pid: u32| {
            format!(
                r#"{{"id":{id},"type":"PipeWire:Interface:Node","info":{{"state":"{state}","props":{{
                "media.class":"Stream/Input/Audio","application.process.binary":"{binary}",
                "application.process.id":"{pid}"{extra}}}}}}}"#
            )
        };
        let dump = format!(
            "[{}]",
            [
                node(1, "zoom", "running", "", 10),
                node(2, "obs", "running", r#","stream.capture.sink":"true""#, 11),
                node(3, "pavucontrol", "running", r#","stream.monitor":true"#, 12),
                node(4, "firefox", "suspended", "", 13),
                node(5, "cm-daemon", "running", "", 77),
            ]
            .join(",")
        );
        let users = parse_pw_dump(&dump).unwrap().mic_users(77);
        assert_eq!(users, vec![crate::meeting::MicUser::new("zoom")]);
    }

    /// 0.4.0 N2: apps' output streams become the app list; a stream without a name is skipped;
    /// the stream to record is a running one of the app; our own process is left out.
    #[test]
    fn output_streams_become_the_app_list() {
        let r = parse_pw_dump(DUMP).unwrap();
        assert_eq!(r.streams.len(), 4, "the nameless stream 71 is skipped");
        let apps = crate::app_audio::sort_apps(r.audio_apps(77));
        let got: Vec<(&str, &str, Option<bool>)> = apps
            .iter()
            .map(|a| (a.id.as_str(), a.name.as_str(), a.playing))
            .collect();
        assert_eq!(
            got,
            [
                ("firefox", "Firefox", Some(true)),
                ("zoom", "ZOOM VoiceEngine", Some(false))
            ]
        );
        let s = r.app_stream("firefox").unwrap();
        assert_eq!((s.id, s.serial, s.pid), (80, Some(512), Some(4242)));
        assert_eq!(r.app_stream("zoom").unwrap().serial, Some(540));
        assert!(r.app_stream("vlc").is_none());
        // Streams are not microphones or outputs.
        assert_eq!(r.sources().count(), 2);
    }

    #[test]
    fn microphones_sinks_and_defaults_come_from_the_dump() {
        let r = parse_pw_dump(DUMP).unwrap();
        let mics: Vec<_> = r.sources().map(|n| n.name.as_str()).collect();
        assert_eq!(
            mics,
            ["alsa_input.pci.analog-stereo", "alsa_input.usb-headset"]
        );
        assert_eq!(r.sinks().count(), 1);
        assert_eq!(r.default_source.as_deref(), Some("alsa_input.usb-headset"));
        assert_eq!(r.default_sink.as_deref(), Some("alsa_output.analog-stereo"));
    }

    #[test]
    fn a_node_without_a_description_uses_its_nick_then_its_name() {
        let r = parse_pw_dump(DUMP).unwrap();
        let usb = r.sources().find(|n| n.id == 70).unwrap();
        assert_eq!(usb.description, "USB Headset");
        assert_eq!(usb.channels, 1);
    }

    /// AUD-1 on a machine with PipeWire: the real registry lists a source and names the default
    /// (run with `--ignored --nocapture`; opens no stream).
    #[test]
    #[ignore = "needs a running PipeWire"]
    fn the_real_registry_lists_sources_and_a_default() {
        let r = query().unwrap();
        for n in r.sources() {
            println!("source {} {:?} ch={}", n.name, n.description, n.channels);
        }
        for n in r.sinks() {
            println!("sink {} {:?}", n.name, n.description);
        }
        println!("defaults: {:?} / {:?}", r.default_source, r.default_sink);
        assert!(r.sources().count() >= 1);
        assert_eq!(default_name("default.audio.source"), r.default_source);
        assert_eq!(default_name("default.audio.sink"), r.default_sink);
    }

    #[test]
    fn an_unreadable_dump_is_an_error() {
        assert!(parse_pw_dump("not json").is_err());
        assert!(parse_pw_dump("{}").is_err());
        assert_eq!(parse_pw_dump("[]").unwrap(), Registry::default());
    }

    #[test]
    fn the_metadata_tool_output_names_the_default() {
        let out = "Found \"default\" metadata 36\nupdate: id:0 key:'default.audio.source' value:'{\"name\":\"alsa_input.x\"}' type:'Spa:String:JSON'\n";
        assert_eq!(
            parse_metadata_default(out, "default.audio.source").as_deref(),
            Some("alsa_input.x")
        );
        assert_eq!(parse_metadata_default(out, "default.audio.sink"), None);
        assert_eq!(
            parse_metadata_default("Found \"default\" metadata 36\n", "default.audio.source"),
            None
        );
    }
}
