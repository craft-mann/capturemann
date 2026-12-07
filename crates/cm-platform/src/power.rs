//! Whether the computer runs on its battery now (VOC-3.AC7). `false` when the system does not
//! say, and on a computer with no battery.

/// Blocking (a few milliseconds): call it off the UI thread.
pub fn on_battery() -> bool {
    sys::on_battery()
}

/// `pmset -g batt` starts with `Now drawing from 'Battery Power'` or `'AC Power'`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn pmset_says_battery(out: &str) -> bool {
    out.lines()
        .next()
        .is_some_and(|l| l.contains("'Battery Power'"))
}

/// Linux: a power supply of type `Battery` that powers the computer (not a mouse or a headset,
/// whose scope is `Device`) and says it is discharging. `supplies` is the folder that
/// `/sys/class/power_supply` is.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn sysfs_says_battery(supplies: &std::path::Path) -> bool {
    let Ok(entries) = std::fs::read_dir(supplies) else {
        return false;
    };
    entries.flatten().any(|e| {
        let read = |name: &str| {
            std::fs::read_to_string(e.path().join(name))
                .map(|s| s.trim().to_owned())
                .unwrap_or_default()
        };
        read("type") == "Battery" && read("scope") != "Device" && read("status") == "Discharging"
    })
}

#[cfg(target_os = "macos")]
mod sys {
    pub fn on_battery() -> bool {
        crate::process::command("/usr/bin/pmset")
            .args(["-g", "batt"])
            .output()
            .is_ok_and(|o| super::pmset_says_battery(&String::from_utf8_lossy(&o.stdout)))
    }
}

#[cfg(windows)]
mod sys {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    pub fn on_battery() -> bool {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: the call only fills the struct it is handed.
        let ok = unsafe { GetSystemPowerStatus(&mut status) }.is_ok();
        // 0 is "offline" (on battery), 1 is online, 255 unknown.
        ok && status.ACLineStatus == 0
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod sys {
    pub fn on_battery() -> bool {
        super::sysfs_says_battery(std::path::Path::new("/sys/class/power_supply"))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn pmset_output_is_read_from_its_first_line() {
        assert!(pmset_says_battery(
            "Now drawing from 'Battery Power'\n -InternalBattery-0\t81%; discharging\n"
        ));
        assert!(!pmset_says_battery("Now drawing from 'AC Power'\n"));
        assert!(!pmset_says_battery(""));
    }

    #[test]
    fn only_the_computers_own_discharging_battery_counts() {
        let dir = std::env::temp_dir().join(format!("cm-power-{}", std::process::id()));
        let supply = |name: &str, files: &[(&str, &str)]| {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            for (f, v) in files {
                std::fs::write(dir.join(name).join(f), format!("{v}\n")).unwrap();
            }
        };
        supply("AC", &[("type", "Mains"), ("online", "1")]);
        supply(
            "mouse",
            &[
                ("type", "Battery"),
                ("scope", "Device"),
                ("status", "Discharging"),
            ],
        );
        supply("BAT0", &[("type", "Battery"), ("status", "Charging")]);
        assert!(!sysfs_says_battery(&dir));
        supply("BAT0", &[("status", "Discharging")]);
        assert!(sysfs_says_battery(&dir));
        assert!(!sysfs_says_battery(&dir.join("none")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
