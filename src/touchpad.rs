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

/// The frames in one WM_INPUT message. A frame is the list of fingers touching
/// the pad at one moment; an empty frame means the last finger lifted.
/// None if the message is not a touchpad report.
pub unsafe fn read(h: HRAWINPUT) -> Option<Vec<Vec<(f32, f32)>>> {
    let hdr = size_of::<RAWINPUTHEADER>() as u32;
    let mut size = 0u32;
    GetRawInputData(h, RID_INPUT, None, &mut size, hdr);
    if size == 0 {
        return None;
    }
    let mut buf = vec![0u64; (size as usize + 7) / 8];
    if GetRawInputData(h, RID_INPUT, Some(buf.as_mut_ptr() as *mut c_void), &mut size, hdr)
        == u32::MAX
    {
        return None;
    }
    let raw = &*(buf.as_ptr() as *const RAWINPUT);
    if raw.header.dwType != RIM_TYPEHID.0 {
        return None;
    }
    let key = raw.header.hDevice.0 as isize;
    DEVICES.with_borrow_mut(|devices| {
        if !devices.contains_key(&key) {
            let pp = preparsed(raw.header.hDevice)?;
            let axes = axes(PHIDP_PREPARSED_DATA(pp.as_ptr() as isize));
            devices.insert(key, Device { pp, axes, pending: vec![], remaining: 0 });
        }
        let d = devices.get_mut(&key)?;
        if d.axes.is_empty() {
            return None;
        }
        let ppd = PHIDP_PREPARSED_DATA(d.pp.as_ptr() as isize);
        let slots = d.axes.len() as u32;

        let hid = &raw.data.hid;
        let len = hid.dwSizeHid as usize;
        let base = hid.bRawData.as_ptr() as *mut u8;
        let mut frames = vec![];
        // One message can hold several reports. Each is handled by itself, so two
        // reports of the same finger are never mistaken for two fingers.
        for i in 0..hid.dwCount as usize {
            let report = std::slice::from_raw_parts_mut(base.add(i * len), len);
            // Contact count (0x0D / 0x54): how many contacts the frame has. It is
            // set in the first report of a frame and zero in the ones that follow.
            let mut count = 0u32;
            if HidP_GetUsageValue(HidP_Input, 0x0D, 0, 0x54, &mut count, ppd, report)
                != HIDP_STATUS_SUCCESS
            {
                frames.push(contacts_in(report, ppd, &d.axes)); // no count: one report, one frame
                continue;
            }
            if count > 0 || d.remaining == 0 {
                d.pending.clear();
                d.remaining = count;
            }
            let found = contacts_in(report, ppd, &d.axes);
            d.pending.extend(found);
            d.remaining = d.remaining.saturating_sub(slots);
            if d.remaining == 0 {
                frames.push(std::mem::take(&mut d.pending));
            }
        }
        Some(frames)
    })
}

// Fingers that are down in one report.
unsafe fn contacts_in(report: &mut [u8], ppd: PHIDP_PREPARSED_DATA, ax: &[Axis]) -> Vec<(f32, f32)> {
    let mut contacts = vec![];
    for a in ax {
        // Tip switch (0x0D / 0x42) tells us the contact is really down.
        let mut usages = [0u16; 8];
        let mut ulen = usages.len() as u32;
        let st = HidP_GetUsages(HidP_Input, 0x0D, a.link, usages.as_mut_ptr(), &mut ulen, ppd, report);
        if st != HIDP_STATUS_SUCCESS {
            continue;
        }
        let on = &usages[..ulen as usize];
        // Confidence (0x47) is cleared for a palm. Skip palms, as Windows does.
        if !on.contains(&0x42) || (a.has_confidence && !on.contains(&0x47)) {
            continue;
        }
        let (mut x, mut y) = (0u32, 0u32);
        if HidP_GetUsageValue(HidP_Input, 0x01, a.link, 0x30, &mut x, ppd, report) != HIDP_STATUS_SUCCESS
            || HidP_GetUsageValue(HidP_Input, 0x01, a.link, 0x31, &mut y, ppd, report)
                != HIDP_STATUS_SUCCESS
        {
            continue;
        }
        contacts.push((x as f32 / a.x_max as f32, y as f32 / a.y_max as f32));
    }
    contacts
}
