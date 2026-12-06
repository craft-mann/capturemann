//! macOS: which programs capture audio input now (VOC-5), from Core Audio's process objects.
//! Reading these properties opens no device, reads no sound and asks for no permission.

use std::ffi::c_void;
use std::ptr::NonNull;

use cm_core::CmError;
use objc2_core_foundation::{CFRetained, CFString};

use crate::meeting::MicUser;

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectHasProperty(object: u32, address: *const Address) -> u8;
    fn AudioObjectGetPropertyDataSize(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
    ) -> i32;
    fn AudioObjectGetPropertyData(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> i32;
}

const SYSTEM_OBJECT: u32 = 1;

const fn four(c: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*c)
}

const PROCESS_LIST: u32 = four(b"prs#");
const PID: u32 = four(b"ppid");
const BUNDLE_ID: u32 = four(b"pbid");
const RUNNING_INPUT: u32 = four(b"piri");

fn global(selector: u32) -> Address {
    Address {
        selector,
        scope: four(b"glob"),
        element: 0,
    }
}

/// Whether this macOS has the process objects.
pub fn available() -> bool {
    // SAFETY: a valid address of the system object.
    unsafe { AudioObjectHasProperty(SYSTEM_OBJECT, &global(PROCESS_LIST)) != 0 }
}

/// One fixed-size property of `object`.
fn value<T: Copy + Default>(object: u32, selector: u32) -> Option<T> {
    let mut out = T::default();
    let mut size = std::mem::size_of::<T>() as u32;
    // SAFETY: `out` has `size` bytes; Core Audio writes no more than that.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            &global(selector),
            0,
            std::ptr::null(),
            &mut size,
            (&mut out as *mut T).cast(),
        )
    };
    (status == 0 && size as usize == std::mem::size_of::<T>()).then_some(out)
}

fn bundle_id(object: u32) -> Option<String> {
    let raw = value::<usize>(object, BUNDLE_ID)?;
    let ptr = NonNull::new(raw as *mut CFString)?;
    // SAFETY: the property returns a CFString that the caller owns (one retain).
    let text = unsafe { CFRetained::from_raw(ptr) };
    Some(text.to_string()).filter(|s| !s.is_empty())
}

fn processes() -> Result<Vec<u32>, CmError> {
    let address = global(PROCESS_LIST);
    let mut size = 0u32;
    // SAFETY: a valid address and out value.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(SYSTEM_OBJECT, &address, 0, std::ptr::null(), &mut size)
    };
    if status != 0 {
        return Err(CmError::internal(format!(
            "Core Audio process list: {status}"
        )));
    }
    let mut ids = vec![0u32; size as usize / std::mem::size_of::<u32>()];
    // SAFETY: `ids` holds `size` bytes; `size` comes back as the bytes written.
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM_OBJECT,
            &address,
            0,
            std::ptr::null(),
            &mut size,
            ids.as_mut_ptr().cast(),
        )
    };
    if status != 0 {
        return Err(CmError::internal(format!(
            "Core Audio process list: {status}"
        )));
    }
    ids.truncate(size as usize / std::mem::size_of::<u32>());
    Ok(ids)
}

/// The programs with a running audio input, CaptureMann left out.
pub fn mic_users() -> Result<Vec<MicUser>, CmError> {
    let own = std::process::id() as i32;
    Ok(processes()?
        .into_iter()
        .filter(|&p| value::<u32>(p, RUNNING_INPUT).is_some_and(|v| v != 0))
        .filter(|&p| value::<i32>(p, PID) != Some(own))
        .filter_map(bundle_id)
        .filter(|b| !b.starts_with("dev.capturemann."))
        .map(MicUser::new)
        .collect())
}
