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

// One entry per finger slot (link collection) that reports X and Y.
unsafe fn axes(ppd: PHIDP_PREPARSED_DATA) -> Vec<Axis> {
    let mut caps = HIDP_CAPS::default();
    if HidP_GetCaps(ppd, &mut caps) != HIDP_STATUS_SUCCESS {
        return vec![];
    }
    let mut n = caps.NumberInputValueCaps;
    let mut vcs = vec![HIDP_VALUE_CAPS::default(); n as usize];
    if n == 0 || HidP_GetValueCaps(HidP_Input, vcs.as_mut_ptr(), &mut n, ppd) != HIDP_STATUS_SUCCESS
    {
        return vec![];
    }
    let mut out: Vec<Axis> = vec![];
    for vc in &vcs[..n as usize] {
        if vc.UsagePage != 0x01 {
            continue;
        }
        let usage = if vc.IsRange.as_bool() {
            vc.Anonymous.Range.UsageMin
        } else {
            vc.Anonymous.NotRange.Usage
        };
        if usage != 0x30 && usage != 0x31 {
            continue;
        }
        let idx = match out.iter().position(|a| a.link == vc.LinkCollection) {
            Some(i) => i,
            None => {
                out.push(Axis { link: vc.LinkCollection, x_max: 0, y_max: 0, has_confidence: false });
                out.len() - 1
            }
        };
        if usage == 0x30 {
            out[idx].x_max = vc.LogicalMax;
        } else {
            out[idx].y_max = vc.LogicalMax;
        }
    }
    out.retain(|a| a.x_max > 0 && a.y_max > 0);
    for a in &mut out {
        // Does this finger slot report confidence (0x0D / 0x47)?
        let mut cap = [HIDP_BUTTON_CAPS::default()];
        let mut len = 1u16;
        let st = HidP_GetSpecificButtonCaps(HidP_Input, 0x0D, a.link, 0x47, cap.as_mut_ptr(), &mut len, ppd);
        a.has_confidence = st == HIDP_STATUS_SUCCESS && len > 0;
    }
    out
}

