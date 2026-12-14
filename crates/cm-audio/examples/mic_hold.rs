//! Holds the microphone open for N seconds (default 20) and prints the level; stores no sound.
//! Copy the program to a call app's name (for example `zoom.exe`) to test the meeting notice (VOC-5).
use std::time::Duration;

fn main() {
    let secs: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    let m = cm_audio::MicMonitor::start(&Default::default()).expect("microphone");
    for _ in 0..secs {
        std::thread::sleep(Duration::from_secs(1));
        println!("{:?}", m.level_handle().read());
    }
}
