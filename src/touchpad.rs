// Reads Precision Touchpad contacts from a WM_INPUT message.
// Positions are normalised: x 0 (left) to 1 (right), y 0 (top) to 1 (bottom).

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::UI::Input::*;

// Per-device report layout, looked up once and reused for every report.
thread_local! {
    static DEVICES: RefCell<HashMap<isize, Device>> = RefCell::new(HashMap::new());
}

struct Device {
    pp: Vec<u64>,
    axes: Vec<Axis>,
    // Some pads spread one picture of the pad (a frame) over several reports.
    // These two carry a frame from one report to the next.
    pending: Vec<(f32, f32)>,
    remaining: u32, // contacts of the current frame still to come
}

struct Axis {
    link: u16,
    x_max: i32,
    y_max: i32,
    // The pad marks each contact as a finger (confidence set) or a palm.
    has_confidence: bool,
}

/// True if this PC has a Precision Touchpad. Also true when we cannot tell.
pub fn present() -> bool {
    unsafe {
        let entry = size_of::<RAWINPUTDEVICELIST>() as u32;
        let mut n = 0u32;
        GetRawInputDeviceList(None, &mut n, entry);
        let mut list = vec![RAWINPUTDEVICELIST::default(); n as usize];
        let got = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut n, entry);
        if got == u32::MAX {
            return true;
        }
        list[..got as usize].iter().any(|d| {
            if d.dwType != RIM_TYPEHID {
                return false;
            }
            let mut info: RID_DEVICE_INFO = std::mem::zeroed();
            let mut size = size_of::<RID_DEVICE_INFO>() as u32;
            info.cbSize = size;
            let r = GetRawInputDeviceInfoW(
                d.hDevice,
                RIDI_DEVICEINFO,
                Some(&mut info as *mut _ as *mut c_void),
                &mut size,
            );
            // Usage page 0x0D (digitizer), usage 0x05 (touch pad).
            r != u32::MAX && r != 0 && info.Anonymous.hid.usUsagePage == 0x0D && info.Anonymous.hid.usUsage == 0x05
        })
    }
}

unsafe fn preparsed(dev: HANDLE) -> Option<Vec<u64>> {
    let mut size = 0u32;
    GetRawInputDeviceInfoW(dev, RIDI_PREPARSEDDATA, None, &mut size);
    if size == 0 {
        return None;
    }
    let mut buf = vec![0u64; (size as usize + 7) / 8];
    let got = GetRawInputDeviceInfoW(
        dev,
        RIDI_PREPARSEDDATA,
        Some(buf.as_mut_ptr() as *mut c_void),
        &mut size,
    );
    if got == u32::MAX || got == 0 {
        return None;
    }
    Some(buf)
}

