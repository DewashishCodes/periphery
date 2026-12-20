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

