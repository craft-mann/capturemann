//! Linux audio capture over PipeWire (see `specs/plans/linux-recording-plan.md`, section 2):
//! the microphone (the default source) and system audio (the monitor of the default sink,
//! `stream.capture.sink = true`), as an [`AudioSource`] with the same contract as `CpalSource`.
//!
//! The pure helpers (timestamping, sample decoding) are tested on every OS; the PipeWire part only
//! exists on Linux, elsewhere the factories answer `not_implemented`.

use cm_core::CmError;

use crate::source::{AudioSource, DeviceSelector, SourceFactory};

/// Sample rate the stream asks PipeWire for (the graph resamples; same as the track rate).
pub const STREAM_RATE: u32 = 48_000;

/// Capture time of the first frame of a buffer that was delivered at `now_ns` and holds `frames`
/// frames: the buffer ends about now, so it began `frames / rate` earlier. The graph's own latency
/// (one quantum, typically 21 ms) is not subtracted; the recorder's `stamp_offset_ms` is the place
/// for a measured constant.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn chunk_start_ns(now_ns: u64, frames: usize, rate: u32) -> u64 {
    let dur = (frames as u128 * 1_000_000_000 / u128::from(rate.max(1))) as u64;
    now_ns.saturating_sub(dur)
}

/// Capture time of the first frame of a buffer from PipeWire's own timing for the cycle
/// (`pw_time`): `now` is the graph cycle's start on the monotonic clock, `delay` (in `num/denom`
/// second ticks) is how long ago the device captured the cycle's first sample (0 for the monitor
/// of a sink, whose data is the mix of this very cycle). `None` when the report is unusable.
///
/// Unlike "callback time minus buffer length" this does not move when the graph changes its
/// quantum (another program starts playing and the cycle grows from 1024 to 2048 frames: that
/// made the old stamp jump back by one quantum, and the pipeline trimmed 21 ms of good audio as
/// an overlap) and it has none of the callback's scheduling jitter.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn graph_start_ns(
    now_ns: i64,
    delay_ticks: i64,
    rate_num: u32,
    rate_denom: u32,
) -> Option<u64> {
    if now_ns <= 0 || rate_num == 0 || rate_denom == 0 {
        return None;
    }
    let delay_ns =
        i128::from(delay_ticks) * i128::from(rate_num) * 1_000_000_000 / i128::from(rate_denom);
    // A delay beyond a second is not a device latency but a bogus report.
    if delay_ns.abs() > 1_000_000_000 {
        return None;
    }
    u64::try_from((i128::from(now_ns) - delay_ns).max(0)).ok()
}

/// Little-endian f32 bytes to samples (PipeWire hands over the mapped buffer as bytes).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn decode_f32le(bytes: &[u8], out: &mut Vec<f32>) {
    out.clear();
    let (words, _) = bytes.as_chunks::<4>();
    out.extend(words.iter().map(|b| f32::from_le_bytes(*b)));
}

/// Opens the microphone (default source) through PipeWire.
pub fn mic_factory() -> SourceFactory {
    Box::new(|sel: &DeviceSelector| open(sel, false))
}

/// Opens system audio: the monitor of the default sink.
pub fn monitor_factory() -> SourceFactory {
    Box::new(|sel: &DeviceSelector| open(sel, true))
}

/// Opens one app's sound (0.4.0 N2): the app's output stream, `id` as in
/// [`crate::app_audio::AudioApp::id`]. A stream the app replaces (a new call, a new tab playing)
/// is followed within about 2 s.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn app_factory(id: String) -> SourceFactory {
    Box::new(move |_sel: &DeviceSelector| imp::open_app(&id))
}

/// The apps with an output stream now (unsorted). Empty when PipeWire is not running.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn audio_apps() -> Result<Vec<crate::app_audio::AudioApp>, CmError> {
    if !available() {
        return Ok(Vec::new());
    }
    let reg = super::pw_registry::query().map_err(CmError::internal)?;
    Ok(reg.audio_apps(std::process::id()))
}

/// The apps using a microphone now (VOC-5).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn mic_users() -> Result<Vec<crate::meeting::MicUser>, CmError> {
    if !available() {
        return Ok(Vec::new());
    }
    let reg = super::pw_registry::query().map_err(CmError::internal)?;
    Ok(reg.mic_users(std::process::id()))
}

/// The microphone factory the app uses by default: PipeWire when its daemon is reachable (Linux),
/// else `fallback` (the cpal factory on macOS and Windows, and on a Linux without PipeWire).
pub fn prefer_pipewire_mic(fallback: SourceFactory) -> SourceFactory {
    if available() {
        mic_factory()
    } else {
        fallback
    }
}

/// The "Default microphone" entry used when the registry cannot be read.
pub fn default_mic_device() -> crate::MicDevice {
    crate::MicDevice {
        id: "default".into(),
        name: "Default microphone (PipeWire)".into(),
        default: true,
        channels: 1,
        sample_rate: STREAM_RATE,
        max_channels: 2,
        sample_rate_ranges: vec![crate::RateRange {
            min: STREAM_RATE,
            max: STREAM_RATE,
        }],
    }
}

/// The microphones `list_devices` shows when PipeWire serves the audio: every source node of the
/// registry (AUD-1), the default marked. The id is the node name, which the recording passes to
/// PipeWire as `target.object`. When the registry cannot be read (no `pw-dump`), the one default
/// entry.
pub fn mic_devices() -> Vec<crate::MicDevice> {
    match super::pw_registry::query() {
        Ok(reg) => {
            let devices = mic_devices_from(&reg);
            if devices.is_empty() {
                vec![default_mic_device()]
            } else {
                devices
            }
        }
        Err(_) => vec![default_mic_device()],
    }
}

/// [`mic_devices`] for a registry already read.
pub fn mic_devices_from(reg: &super::pw_registry::Registry) -> Vec<crate::MicDevice> {
    reg.sources()
        .map(|n| crate::MicDevice {
            id: n.name.clone(),
            name: n.description.clone(),
            default: reg.default_source.as_deref() == Some(n.name.as_str()),
            // The stream asks PipeWire for one channel; the device may have more.
            channels: 1,
            sample_rate: STREAM_RATE,
            max_channels: n.channels.max(1),
            sample_rate_ranges: vec![crate::RateRange {
                min: STREAM_RATE,
                max: STREAM_RATE,
            }],
        })
        .collect()
}

/// The Linux test-sound player (NEW-C): `pw-play` (PipeWire), then `paplay` (PulseAudio's tools,
/// also served by pipewire-pulse), then `aplay -q` (ALSA). `None` off Linux.
#[cfg(target_os = "linux")]
pub fn chime_player() -> Option<crate::chime::CommandPlayer> {
    Some(chime_player_for_order())
}

#[cfg(not(target_os = "linux"))]
pub fn chime_player() -> Option<crate::chime::CommandPlayer> {
    None
}

/// The candidates in order of preference.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn chime_player_for_order() -> crate::chime::CommandPlayer {
    crate::chime::CommandPlayer::new(vec![("pw-play", &[]), ("paplay", &[]), ("aplay", &["-q"])])
}

/// Is PipeWire usable here? (Linux with a reachable daemon.)
pub fn available() -> bool {
    imp::available()
}

fn open(sel: &DeviceSelector, monitor: bool) -> Result<Box<dyn AudioSource>, CmError> {
    imp::open(sel, monitor)
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use super::*;

    pub fn available() -> bool {
        false
    }

    pub fn open(_: &DeviceSelector, _: bool) -> Result<Box<dyn AudioSource>, CmError> {
        Err(CmError::not_implemented(
            "PipeWire audio capture exists on Linux only.",
        ))
    }

    #[allow(dead_code)]
    pub fn open_app(_: &str) -> Result<Box<dyn AudioSource>, CmError> {
        open(&DeviceSelector::Default, true)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{channel, RecvTimeoutError};
    use std::sync::Arc;
    use std::thread::JoinHandle;
    use std::time::Duration;

    use cm_core::{CmError, HostClock, SystemHostClock};
    use pipewire as pw;
    use pw::spa;

    use super::{chunk_start_ns, decode_f32le, graph_start_ns, STREAM_RATE};
    use crate::source::{AudioSource, DeviceSelector, SourceFormat, SourceSink};

    pub fn available() -> bool {
        // The daemon's socket decides; connecting is the only honest test.
        let dir = std::env::var_os("XDG_RUNTIME_DIR");
        dir.is_some_and(|d| std::path::Path::new(&d).join("pipewire-0").exists())
    }

    pub fn open(sel: &DeviceSelector, monitor: bool) -> Result<Box<dyn AudioSource>, CmError> {
        if !available() {
            return Err(CmError::not_found(
                "PipeWire is not running (no pipewire-0 socket in XDG_RUNTIME_DIR).",
            ));
        }
        let target = match sel {
            DeviceSelector::Default => None,
            DeviceSelector::Id(id) => Some(id.clone()),
        };
        let channels: u16 = if monitor { 2 } else { 1 };
        Ok(Box::new(PipeWireAudioSource {
            monitor,
            app: None,
            target,
            format: SourceFormat {
                sample_rate: STREAM_RATE,
                channels,
                device_name: if monitor {
                    "System audio (default output monitor)".into()
                } else {
                    "Default microphone".into()
                },
                device_id: if monitor {
                    "default-monitor"
                } else {
                    "default"
                }
                .into(),
            },
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
            default_seen: None,
            last_check: std::time::Instant::now(),
        }))
    }

    /// One app's output stream (0.4.0 N2): linked by its serial, never re-linked elsewhere by
    /// the session manager when it ends (silence until the app plays again).
    pub fn open_app(id: &str) -> Result<Box<dyn AudioSource>, CmError> {
        if !available() {
            return Err(CmError::not_found(
                "PipeWire is not running (no pipewire-0 socket in XDG_RUNTIME_DIR).",
            ));
        }
        let reg = crate::sys::pw_registry::query().map_err(CmError::internal)?;
        let stream = reg
            .app_stream(id)
            .ok_or_else(|| CmError::not_found(crate::app_audio::app_not_running_message(id)))?;
        let serial = stream.serial.ok_or_else(|| {
            CmError::internal(format!("PipeWire stream {} has no serial", stream.id))
        })?;
        Ok(Box::new(PipeWireAudioSource {
            monitor: false,
            app: Some(AppTarget {
                id: id.to_string(),
                serial,
            }),
            target: Some(serial.to_string()),
            format: SourceFormat {
                sample_rate: STREAM_RATE,
                channels: 2,
                device_name: format!("System audio ({})", stream.app_name),
                device_id: format!("pipewire-app:{id}"),
            },
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
            default_seen: None,
            last_check: std::time::Instant::now(),
        }))
    }

    struct AppTarget {
        id: String,
        serial: u64,
    }

    /// A PipeWire capture stream.
    pub struct PipeWireAudioSource {
        monitor: bool,
        /// Recording one app's stream instead of a device.
        app: Option<AppTarget>,
        target: Option<String>,
        format: SourceFormat,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
        /// The default device name when the stream started (only followed for `Default`).
        default_seen: Option<String>,
        last_check: std::time::Instant,
    }

    impl PipeWireAudioSource {
        fn default_key(&self) -> &'static str {
            if self.monitor {
                "default.audio.sink"
            } else {
                "default.audio.source"
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run_loop(
        monitor: bool,
        app: bool,
        target: Option<String>,
        channels: u16,
        mut sink: SourceSink,
        stop: Arc<AtomicBool>,
        ready: std::sync::mpsc::Sender<Result<(), CmError>>,
    ) {
        let fail = |m: String| CmError::internal(format!("PipeWire audio: {m}"));
        pw::init();
        let setup = || -> Result<_, CmError> {
            let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(|e| fail(e.to_string()))?;
            let context =
                pw::context::ContextRc::new(&mainloop, None).map_err(|e| fail(e.to_string()))?;
            let core = context
                .connect_rc(None)
                .map_err(|e| fail(format!("cannot reach the PipeWire daemon: {e}")))?;
            Ok((mainloop, context, core))
        };
        let (mainloop, _context, core) = match setup() {
            Ok(v) => v,
            Err(e) => {
                let _ = ready.send(Err(e));
                return;
            }
        };
        let mut props = pw::properties::properties! {
            *pw::keys::MEDIA_TYPE => "Audio",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Production",
        };
        if monitor {
            props.insert(*pw::keys::STREAM_CAPTURE_SINK, "true");
        }
        if let Some(t) = &target {
            props.insert("target.object", t.as_str());
        }
        if app {
            // When the app's stream ends, stay unlinked (silence) rather than fall back to the
            // default microphone; `needs_reopen` follows the app's next stream.
            props.insert("node.dont-reconnect", "true");
        }
        let stream = match pw::stream::StreamBox::new(&core, "capturemann-audio", props) {
            Ok(s) => s,
            Err(e) => {
                let _ = ready.send(Err(fail(e.to_string())));
                return;
            }
        };
        let notifier = sink.notifier();
        let clock = SystemHostClock;
        let mut scratch: Vec<f32> = Vec::with_capacity(8192);
        let ml_state = mainloop.clone();
        let ready_state = ready.clone();
        let _listener = stream
            .add_local_listener_with_user_data(())
            .state_changed(move |_, _, _old, new| match new {
                pw::stream::StreamState::Streaming => {
                    let _ = ready_state.send(Ok(()));
                }
                pw::stream::StreamState::Error(m) => {
                    let _ = ready_state.send(Err(fail(m.clone())));
                    notifier.disconnected(m);
                    ml_state.quit();
                }
                _ => {}
            })
            .process(move |stream, _| {
                let Some(mut buffer) = stream.dequeue_buffer() else {
                    return;
                };
                let now = clock.now_ns();
                let Some(d) = buffer.datas_mut().first_mut() else {
                    return;
                };
                let size = d.chunk().size() as usize;
                let Some(bytes) = d.data() else { return };
                decode_f32le(&bytes[..size.min(bytes.len())], &mut scratch);
                let frames = scratch.len() / usize::from(channels.max(1));
                if frames > 0 {
                    // The graph's own cycle time first (see `graph_start_ns`); the callback's wall
                    // time, which jitters by several ms, only when PipeWire gives none.
                    let start = stream
                        .time()
                        .ok()
                        .and_then(|t| {
                            let r = t.rate();
                            graph_start_ns(t.now(), t.delay(), r.num, r.denom)
                        })
                        .unwrap_or_else(|| chunk_start_ns(now, frames, STREAM_RATE));
                    sink.push(start, &scratch);
                }
            })
            .register();
        let _listener = match _listener {
            Ok(l) => l,
            Err(e) => {
                let _ = ready.send(Err(fail(e.to_string())));
                return;
            }
        };
        let mut info = spa::param::audio::AudioInfoRaw::new();
        info.set_format(spa::param::audio::AudioFormat::F32LE);
        info.set_rate(STREAM_RATE);
        info.set_channels(u32::from(channels));
        let obj = spa::pod::Object {
            type_: spa::sys::SPA_TYPE_OBJECT_Format,
            id: spa::sys::SPA_PARAM_EnumFormat,
            properties: info.into(),
        };
        let bytes = match spa::pod::serialize::PodSerializer::serialize(
            std::io::Cursor::new(Vec::new()),
            &spa::pod::Value::Object(obj),
        ) {
            Ok((c, _)) => c.into_inner(),
            Err(e) => {
                let _ = ready.send(Err(fail(format!("{e:?}"))));
                return;
            }
        };
        let Some(pod) = spa::pod::Pod::from_bytes(&bytes) else {
            let _ = ready.send(Err(fail("format pod".into())));
            return;
        };
        if let Err(e) = stream.connect(
            spa::utils::Direction::Input,
            None,
            pw::stream::StreamFlags::AUTOCONNECT
                | pw::stream::StreamFlags::MAP_BUFFERS
                | pw::stream::StreamFlags::RT_PROCESS,
            &mut [pod],
        ) {
            let _ = ready.send(Err(fail(e.to_string())));
            return;
        }
        let (ml_t, stop_t) = (mainloop.clone(), Arc::clone(&stop));
        let timer = mainloop.loop_().add_timer(move |_| {
            if stop_t.load(Ordering::Relaxed) {
                ml_t.quit();
            }
        });
        timer.update_timer(
            Some(Duration::from_millis(50)),
            Some(Duration::from_millis(50)),
        );
        mainloop.run();
    }

    impl AudioSource for PipeWireAudioSource {
        fn format(&self) -> SourceFormat {
            self.format.clone()
        }

        fn start(&mut self, sink: SourceSink) -> Result<(), CmError> {
            self.stop.store(false, Ordering::Relaxed);
            self.default_seen = crate::sys::pw_registry::default_name(self.default_key());
            self.last_check = std::time::Instant::now();
            let (tx, rx) = channel();
            let (monitor, app, target, channels) = (
                self.monitor,
                self.app.is_some(),
                self.target.clone(),
                self.format.channels,
            );
            let stop = Arc::clone(&self.stop);
            self.thread = Some(
                std::thread::Builder::new()
                    .name("cm-pw-audio".into())
                    .spawn(move || run_loop(monitor, app, target, channels, sink, stop, tx))
                    .map_err(|e| CmError::internal(format!("audio thread: {e}")))?,
            );
            match rx.recv_timeout(Duration::from_secs(10)) {
                Ok(Ok(())) => Ok(()),
                Ok(Err(e)) => {
                    self.stop();
                    Err(e)
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.stop();
                    Err(CmError::internal(
                        "PipeWire did not start the audio stream in time.",
                    ))
                }
                Err(RecvTimeoutError::Disconnected) => {
                    self.stop();
                    Err(CmError::internal("the PipeWire audio thread ended early"))
                }
            }
        }

        /// AUD-1: a recording on the default device follows a changed default. WirePlumber
        /// re-links the stream by itself, but with a new format and a gap; reopening keeps the
        /// track's bookkeeping honest. Looked at every 2 s (a short `pw-metadata` run).
        fn needs_reopen(&mut self) -> bool {
            if self.last_check.elapsed() < Duration::from_secs(2) {
                return false;
            }
            if let Some(app) = &self.app {
                // 0.4.0 N2: the app plays through another stream now (its old one ended or a
                // newer one runs): reopen, and the factory links the new one.
                self.last_check = std::time::Instant::now();
                return crate::sys::pw_registry::query().is_ok_and(|reg| {
                    reg.app_stream(&app.id)
                        .and_then(|s| s.serial)
                        .is_some_and(|s| s != app.serial)
                });
            }
            if self.target.is_some() {
                return false;
            }
            self.last_check = std::time::Instant::now();
            let now = crate::sys::pw_registry::default_name(self.default_key());
            match (&self.default_seen, now) {
                (Some(seen), Some(now)) => *seen != now,
                _ => false,
            }
        }

        fn stop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }

        fn gap_reason(&self) -> &'static str {
            // An app's stream sends nothing while the app is quiet or its stream has ended.
            if self.app.is_some() {
                "idle"
            } else {
                "dropout"
            }
        }
    }

    impl Drop for PipeWireAudioSource {
        fn drop(&mut self) {
            self.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buffer_started_one_duration_before_it_was_delivered() {
        // 480 frames at 48 kHz are 10 ms.
        assert_eq!(chunk_start_ns(1_000_000_000, 480, 48_000), 990_000_000);
        assert_eq!(chunk_start_ns(5, 480, 48_000), 0);
        assert_eq!(chunk_start_ns(10, 0, 0), 10);
    }

    #[test]
    fn graph_time_does_not_depend_on_the_buffer_length() {
        // The same cycle start gives the same stamp for a 1024 and a 2048 frame buffer.
        let a = graph_start_ns(25_000_000_000, 0, 1, 48_000);
        assert_eq!(a, Some(25_000_000_000));
        // A device that captured the first sample 1024 ticks ago.
        assert_eq!(
            graph_start_ns(25_000_000_000, 1024, 1, 48_000),
            Some(25_000_000_000 - 21_333_333)
        );
        // A negative delay (data ahead of the cycle) moves the stamp later.
        assert_eq!(
            graph_start_ns(25_000_000_000, -480, 1, 48_000),
            Some(25_010_000_000)
        );
    }

    #[test]
    fn an_unusable_graph_report_is_ignored() {
        assert_eq!(graph_start_ns(0, 0, 1, 48_000), None);
        assert_eq!(graph_start_ns(-5, 0, 1, 48_000), None);
        assert_eq!(graph_start_ns(1_000, 0, 0, 0), None);
        assert_eq!(graph_start_ns(1_000, 0, 1, 0), None);
        assert_eq!(graph_start_ns(5_000_000_000, 96_000, 1, 48_000), None);
        // Early in the clock the stamp cannot go below zero.
        assert_eq!(graph_start_ns(1_000, 480, 1, 48_000), Some(0));
    }

    #[test]
    fn the_registry_becomes_the_picker_list_with_the_default_marked() {
        use crate::sys::pw_registry::{PwNode, Registry};
        let node = |id, name: &str, ch| PwNode {
            id,
            name: name.into(),
            description: format!("{name} (desc)"),
            class: "Audio/Source".into(),
            channels: ch,
        };
        let reg = Registry {
            nodes: vec![node(1, "a", 2), node(2, "b", 0)],
            streams: Vec::new(),
            mic_streams: Vec::new(),
            default_source: Some("b".into()),
            default_sink: None,
        };
        let list = mic_devices_from(&reg);
        assert_eq!(list.len(), 2);
        assert_eq!(
            (list[0].id.as_str(), list[0].default, list[0].max_channels),
            ("a", false, 2)
        );
        assert_eq!(
            (list[1].id.as_str(), list[1].default, list[1].max_channels),
            ("b", true, 1)
        );
        assert_eq!(list[1].name, "b (desc)");
    }

    #[test]
    fn f32_bytes_decode_and_ragged_tails_are_ignored() {
        let mut out = vec![9.0];
        let mut b = Vec::new();
        for v in [0.5f32, -1.0] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.push(7);
        decode_f32le(&b, &mut out);
        assert_eq!(out, vec![0.5, -1.0]);
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn other_systems_answer_not_implemented() {
        assert!(!available());
        let e = (mic_factory())(&DeviceSelector::Default).err().unwrap();
        assert_eq!(e.code(), cm_core::ErrorCode::NotImplemented);
    }
}
