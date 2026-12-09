//! System audio on Windows without CaptureMann's own sound (AUD-2): WASAPI *process loopback*
//! (`ActivateAudioInterfaceAsync` on `VAD\Process_Loopback`, Windows 10 build 19041 or later, officially
//! 20348), in the mode that captures everything the computer plays except the target process tree. The
//! target is this process, so the app's chimes, previews and its own playback stay out of the recording.
//! Where the activation is refused (an older Windows) the caller falls back to the plain loopback of the
//! default output (`cpal_source`), which cannot exclude anything.
//!
//! **One app (0.4.0 N2).** The same activation in *include* mode records only one process tree: the
//! top process of the chosen program (see [`crate::app_audio::app_root_pid`]). The app list comes
//! from the audio sessions of the default output.
//!
//! The capture runs on its own thread (COM multithreaded apartment, an event-driven shared-mode stream of
//! 48 kHz stereo float; the virtual device cannot report a mix format, so the format is asked for and
//! converted by the audio engine).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use cm_core::CmError;
use windows::core::{implement, w, Interface, Ref, HRESULT};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, ActivateAudioInterfaceAsync, AudioSessionStateActive,
    IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
    IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
    AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    DEVICE_STATE_ACTIVE, PROCESS_LOOPBACK_MODE, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, WAVEFORMATEX,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, BLOB, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    CreateEventW, OpenProcess, SetEvent, WaitForSingleObject, PROCESS_SYNCHRONIZE,
};
use windows::Win32::System::Variant::VT_BLOB;

use crate::app_audio::{AudioApp, ProcInfo};
use crate::source::{AudioSource, SinkNotifier, SourceFormat, SourceSink};

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
/// `WAVE_FORMAT_IEEE_FLOAT` (mmreg.h).
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

/// Signals an event when the activation of the audio interface has finished.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(HANDLE);

impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(
        &self,
        _operation: Ref<'_, IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        // SAFETY: the event handle outlives the activation (the starting thread waits for it).
        unsafe { SetEvent(self.0) }
    }
}

fn err(what: &str, e: windows::core::Error) -> CmError {
    CmError::platform_rejected(format!("Windows process loopback: {what}: {e}"), None)
}

/// Whether this Windows accepts the process loopback (an older one refuses the activation): tried once on a
/// short-lived thread with its own COM apartment, the stream is stopped at once.
pub fn available() -> bool {
    std::thread::Builder::new()
        .name("process-loopback-probe".into())
        .spawn(|| {
            // SAFETY: plain COM start-up on this thread; undone before it ends.
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            let ok = match open(Target::ExcludeSelf) {
                Ok(opened) => {
                    drop(opened);
                    true
                }
                Err(e) => {
                    log::info!("process loopback is not available: {e}");
                    false
                }
            };
            if com {
                // SAFETY: balances the CoInitializeEx above.
                unsafe { CoUninitialize() };
            }
            ok
        })
        .ok()
        .and_then(|h| h.join().ok())
        .unwrap_or(false)
}

/// What the process loopback records.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// Everything except this process's tree.
    ExcludeSelf,
    /// Only this process tree (one app, 0.4.0 N2).
    Include { pid: u32, name: String },
}

/// System audio without this process's own sound, or one app's sound.
pub struct ProcessLoopbackSource {
    target: Target,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ProcessLoopbackSource {
    pub fn new() -> Self {
        ProcessLoopbackSource {
            target: Target::ExcludeSelf,
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
        }
    }

    /// Only the sound of program `id` (`chrome.exe`) and the processes it starts; `not_found`
    /// when the program is not running.
    pub fn for_app(id: &str) -> Result<Self, CmError> {
        let procs = processes();
        let sessions = on_com_thread(sessions).unwrap_or_default();
        let pid = crate::app_audio::app_root_pid(id, &sessions, &procs)
            .ok_or_else(|| CmError::not_found(crate::app_audio::app_not_running_message(id)))?;
        let name = procs
            .iter()
            .find(|p| p.pid == pid)
            .map_or_else(|| id.to_string(), |p| p.exe.clone());
        Ok(ProcessLoopbackSource {
            target: Target::Include { pid, name },
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
        })
    }
}

/// Runs `f` on a short-lived thread with its own COM apartment.
fn on_com_thread<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, CmError> + Send + 'static,
) -> Result<T, CmError> {
    std::thread::Builder::new()
        .name("audio-sessions".into())
        .spawn(move || {
            // SAFETY: plain COM start-up on this thread; undone before it ends.
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            let r = f();
            if com {
                // SAFETY: balances the CoInitializeEx above.
                unsafe { CoUninitialize() };
            }
            r
        })
        .map_err(|e| CmError::internal(format!("audio session thread: {e}")))?
        .join()
        .map_err(|_| CmError::internal("the audio session thread panicked"))?
}

fn e(what: &'static str) -> impl Fn(windows::core::Error) -> CmError {
    move |x| err(what, x)
}

/// The audio sessions of the default output: `(process id, active)`. Needs COM on this thread.
fn sessions() -> Result<Vec<(u32, bool)>, CmError> {
    // SAFETY: COM calls on this thread's apartment with valid out values; every interface is
    // released when dropped.
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(e("devices"))?;
        let output = devices
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(e("default output"))?;
        sessions_of(&output)
    }
}

/// The audio sessions of every active microphone: `(process id, active)`. Needs COM.
fn capture_sessions() -> Result<Vec<(u32, bool)>, CmError> {
    // SAFETY: as in `sessions`.
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(e("devices"))?;
        let inputs = devices
            .EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
            .map_err(e("microphones"))?;
        let mut out = Vec::new();
        for i in 0..inputs.GetCount().map_err(e("microphone count"))? {
            // One device that cannot be read (just unplugged) does not hide the others.
            if let Ok(found) = inputs
                .Item(i)
                .map_err(e("microphone"))
                .and_then(|d| sessions_of(&d))
            {
                out.extend(found);
            }
        }
        Ok(out)
    }
}

/// The sessions of one endpoint.
///
/// # Safety
/// COM must be initialised on this thread.
unsafe fn sessions_of(device: &IMMDevice) -> Result<Vec<(u32, bool)>, CmError> {
    // SAFETY: the caller initialised COM; interfaces are released when dropped.
    unsafe {
        let manager: IAudioSessionManager2 = device
            .Activate(CLSCTX_ALL, None)
            .map_err(e("session manager"))?;
        let list = manager.GetSessionEnumerator().map_err(e("sessions"))?;
        let mut out = Vec::new();
        for i in 0..list.GetCount().map_err(e("session count"))? {
            let Ok(control) = list.GetSession(i) else {
                continue;
            };
            let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(pid) = control2.GetProcessId() else {
                continue;
            };
            let active = control
                .GetState()
                .is_ok_and(|s| s == AudioSessionStateActive);
            out.push((pid, active));
        }
        Ok(out)
    }
}

/// Every process: id, parent and program file name (one snapshot).
fn processes() -> Vec<ProcInfo> {
    let mut out = Vec::new();
    // SAFETY: a process snapshot handle, closed below; the entry's size is set before use.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snap, &mut entry).is_ok();
        while more {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            out.push(ProcInfo {
                pid: entry.th32ProcessID,
                parent: entry.th32ParentProcessID,
                exe: String::from_utf16_lossy(&entry.szExeFile[..len]),
            });
            more = Process32NextW(snap, &mut entry).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// The apps with an audio session on the default output (unsorted), CaptureMann left out.
pub fn audio_apps() -> Result<Vec<AudioApp>, CmError> {
    let sessions = on_com_thread(sessions)?;
    Ok(crate::app_audio::apps_from_sessions(
        &sessions,
        &processes(),
        std::process::id(),
    ))
}

/// The programs capturing a microphone now, each with the programs that started it (VOC-5);
/// CaptureMann and its children left out.
pub fn mic_users() -> Result<Vec<crate::meeting::MicUser>, CmError> {
    let sessions = on_com_thread(capture_sessions)?;
    Ok(crate::meeting::users_from_sessions(
        &sessions,
        &processes(),
        std::process::id(),
    ))
}

impl Default for ProcessLoopbackSource {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioSource for ProcessLoopbackSource {
    fn format(&self) -> SourceFormat {
        let (device_name, device_id) = match &self.target {
            Target::ExcludeSelf => (
                "System audio (without CaptureMann)".to_string(),
                "wasapi:process-loopback".to_string(),
            ),
            Target::Include { pid, name } => (
                format!("System audio ({name})"),
                format!("wasapi:process-loopback:{pid}"),
            ),
        };
        SourceFormat {
            sample_rate: RATE,
            channels: CHANNELS,
            device_name,
            device_id,
        }
    }

    fn start(&mut self, sink: SourceSink) -> Result<(), CmError> {
        let stop = Arc::clone(&self.stop);
        stop.store(false, Ordering::SeqCst);
        let target = self.target.clone();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), CmError>>();
        let handle = std::thread::Builder::new()
            .name("process-loopback".into())
            .spawn(move || capture_thread(target, sink, stop, ready_tx))
            .map_err(|e| CmError::internal(format!("process loopback thread: {e}")))?;
        match ready_rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(())) => {
                self.thread = Some(handle);
                Ok(())
            }
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => {
                self.stop.store(true, Ordering::SeqCst);
                Err(CmError::platform_rejected(
                    "Windows process loopback: the activation did not finish",
                    None,
                ))
            }
        }
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }

    fn gap_reason(&self) -> &'static str {
        // A loopback sends nothing while nothing plays.
        "idle"
    }
}

impl Drop for ProcessLoopbackSource {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Everything the capture thread owns: released in order before the apartment ends.
struct Opened {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: HANDLE,
}

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: the stream was started by `open` and is stopped once; the event was created there.
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.event);
        }
    }
}

fn open(target: Target) -> Result<Opened, CmError> {
    let (pid, mode): (u32, PROCESS_LOOPBACK_MODE) = match target {
        Target::ExcludeSelf => (
            std::process::id(),
            PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
        ),
        Target::Include { pid, .. } => (pid, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE),
    };
    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: mode,
            },
        },
    };
    // Never dropped: `PROPVARIANT`'s drop would free the blob, which lives on this stack (heap corruption,
    // 0xC0000374, in the first version).
    let prop = std::mem::ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                        pBlobData: &params as *const _ as *mut u8,
                    },
                },
            }),
        },
    });
    // SAFETY: an auto-reset event handle owned by this function until `Opened` takes it.
    let done = unsafe { CreateEventW(None, false, false, None) }.map_err(|e| err("event", e))?;
    let handler: IActivateAudioInterfaceCompletionHandler = Done(done).into();
    // SAFETY: `prop` and `params` live until the call returns (the blob is copied by the activation); the
    // handler is an agile COM object that only sets the event.
    let op = unsafe {
        ActivateAudioInterfaceAsync(
            w!("VAD\\Process_Loopback"),
            &IAudioClient::IID,
            Some(&*prop),
            &handler,
        )
    }
    .map_err(|e| err("activate", e));
    let op = match op {
        Ok(op) => op,
        Err(e) => {
            // SAFETY: closes the event created above, once.
            unsafe {
                let _ = CloseHandle(done);
            }
            return Err(e);
        }
    };
    // SAFETY: waits on the event created above.
    let waited = unsafe { WaitForSingleObject(done, 5000) };
    if waited != WAIT_OBJECT_0 {
        // SAFETY: closes the event created above, once.
        unsafe {
            let _ = CloseHandle(done);
        }
        return Err(CmError::platform_rejected(
            "Windows process loopback: the activation timed out",
            None,
        ));
    }
    // SAFETY: closes the event created above, once; it is not used again.
    unsafe {
        let _ = CloseHandle(done);
    }
    let mut result = HRESULT(0);
    let mut unknown = None;
    // SAFETY: both out parameters are valid locals; the operation has completed.
    unsafe { op.GetActivateResult(&mut result, &mut unknown) }.map_err(|e| err("result", e))?;
    result.ok().map_err(|e| err("activation refused", e))?;
    let client: IAudioClient = unknown
        .ok_or_else(|| CmError::internal("Windows process loopback: no audio client"))?
        .cast()
        .map_err(|e| err("audio client", e))?;

    let bytes = u32::from(CHANNELS) * 4;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
        nChannels: CHANNELS,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * bytes,
        nBlockAlign: bytes as u16,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
        | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    // SAFETY: `format` lives for the call; shared mode, 20 ms buffer in 100 ns units.
    unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 200_000, 0, &format, None) }
        .map_err(|e| err("initialize", e))?;
    // SAFETY: a fresh auto-reset event handed to the stream.
    let event = unsafe { CreateEventW(None, false, false, None) }.map_err(|e| err("event", e))?;
    // SAFETY: the stream was initialized with the event-callback flag.
    if let Err(e) = unsafe { client.SetEventHandle(event) } {
        // SAFETY: closes the event created above, once.
        unsafe {
            let _ = CloseHandle(event);
        }
        return Err(err("event handle", e));
    }
    // SAFETY: the client is initialized; the service interface belongs to it.
    let capture: IAudioCaptureClient =
        unsafe { client.GetService() }.map_err(|e| err("capture client", e))?;
    // SAFETY: starts the initialized stream.
    unsafe { client.Start() }.map_err(|e| err("start", e))?;
    Ok(Opened {
        client,
        capture,
        event,
    })
}

fn capture_thread(
    target: Target,
    mut sink: SourceSink,
    stop: Arc<AtomicBool>,
    ready: mpsc::Sender<Result<(), CmError>>,
) {
    // SAFETY: plain COM start-up on this thread; undone at the end.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let notifier: SinkNotifier = sink.notifier();
    // One app (N2): the loopback is bound to the process it started on. When that process ends
    // (the app quit and may start again) the recorder is told, as for a lost device, and its
    // factory looks the program up again, so a restarted app is followed.
    let watch: Option<HANDLE> = match &target {
        Target::Include { pid, .. } => {
            // SAFETY: opens a handle of a process for waiting; closed below.
            unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, *pid) }.ok()
        }
        Target::ExcludeSelf => None,
    };
    let mut ended = false;
    match open(target) {
        Err(e) => {
            let _ = ready.send(Err(e));
        }
        Ok(opened) => {
            let _ = ready.send(Ok(()));
            let mut scratch: Vec<f32> = Vec::with_capacity(4800 * usize::from(CHANNELS));
            while !stop.load(Ordering::SeqCst) {
                // SAFETY: waits on the stream's event.
                let _ = unsafe { WaitForSingleObject(opened.event, 100) };
                if let (false, Some(h)) = (ended, watch) {
                    // SAFETY: the handle was opened above and is closed after the loop.
                    if unsafe { WaitForSingleObject(h, 0) } == WAIT_OBJECT_0 {
                        ended = true;
                        notifier.disconnected("the app ended");
                    }
                }
                loop {
                    // SAFETY: the capture client belongs to the started stream.
                    let next = unsafe { opened.capture.GetNextPacketSize() };
                    let _frames = match next {
                        Ok(0) => break,
                        Ok(n) => n,
                        Err(e) => {
                            notifier.disconnected(e.to_string());
                            break;
                        }
                    };
                    let mut data = std::ptr::null_mut();
                    let mut got = 0u32;
                    let mut flags = 0u32;
                    let mut qpc = 0u64;
                    // SAFETY: the out parameters are valid locals; the buffer is released below.
                    let r = unsafe {
                        opened.capture.GetBuffer(
                            &mut data,
                            &mut got,
                            &mut flags,
                            None,
                            Some(&mut qpc),
                        )
                    };
                    if r.is_err() {
                        break;
                    }
                    let n = got as usize * usize::from(CHANNELS);
                    scratch.clear();
                    if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null() {
                        scratch.resize(n, 0.0);
                    } else {
                        // SAFETY: the buffer holds `got` frames of interleaved f32 until released.
                        let src = unsafe { std::slice::from_raw_parts(data as *const f32, n) };
                        scratch.extend_from_slice(src);
                    }
                    // SAFETY: releases the buffer taken above with the frame count it returned.
                    let _ = unsafe { opened.capture.ReleaseBuffer(got) };
                    // QPC position is in 100 ns units on the capture clock.
                    sink.push(qpc.saturating_mul(100), &scratch);
                }
            }
            drop(opened);
        }
    }
    if let Some(h) = watch {
        // SAFETY: closes the handle opened above.
        let _ = unsafe { CloseHandle(h) };
    }
    if com {
        // SAFETY: balances the CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
}
