// The settings window. Runs as its own process (this program with --settings),
// so the tray app stays small. Every change is saved at once and the tray app
// is told to reload.

use eframe::egui::{self, Color32, RichText, Rounding, Stroke};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OFN_NODEREFERENCELINKS, OPENFILENAMEW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

use crate::config::{Action, Config, Slot, CORNER_NAMES};
use crate::keys;
use crate::shared::{self, SETTINGS_TITLE};

const ACCENT: Color32 = Color32::from_rgb(76, 141, 255);
const BG: Color32 = Color32::from_rgb(17, 17, 19);
const CARD: Color32 = Color32::from_rgb(27, 27, 31);
const LINE: Color32 = Color32::from_rgb(44, 44, 50);
const MUTED: Color32 = Color32::from_rgb(146, 146, 156);
const OFF: Color32 = Color32::from_rgb(70, 70, 78);
const WARN: Color32 = Color32::from_rgb(255, 120, 110);

pub fn run() {
    unsafe {
        // Only one settings window: if it is already open, bring it forward.
        let _mutex = CreateMutexW(None, false, w!("PeripherySettingsWindow"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(hwnd) = FindWindowW(PCWSTR::null(), &HSTRING::from(SETTINGS_TITLE)) {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE); // it was minimized
                }
                let _ = SetForegroundWindow(hwnd);
            }
            return;
        }
    }
    let icon = egui::IconData {
        rgba: shared::APP_ICON_RGBA.to_vec(),
        width: shared::APP_ICON_SIZE,
        height: shared::APP_ICON_SIZE,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(SETTINGS_TITLE)
            .with_inner_size([440.0, 700.0])
            .with_min_inner_size([440.0, 420.0])
            .with_max_inner_size([440.0, 1400.0])
            .with_maximize_button(false)
            .with_icon(icon),
        ..Default::default()
    };
    let _ = eframe::run_native(
        SETTINGS_TITLE,
        options,
        Box::new(|cc| {
            style(&cc.egui_ctx);
            Ok(Box::new(App::new()))
        }),
    );
}

fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(12, 12, 14); // text boxes
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.rounding = Rounding::same(6.0);
    }
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(40, 40, 46);
    v.widgets.inactive.bg_fill = Color32::from_rgb(40, 40, 46);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.interact_size.y = 26.0;
    });
}

struct App {
    cfg: Config,
    saved: Config, // what is on disk, to notice changes
    autostart: bool,
    recording: Option<usize>, // corner whose shortcut is being recorded
    focused: bool,
    has_touchpad: bool,
}

impl App {
    fn new() -> App {
        let cfg = Config::load();
        App {
            saved: cfg.clone(),
            cfg,
            autostart: shared::autostart_on(),
            recording: None,
            focused: true,
            has_touchpad: crate::touchpad::present(),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Coming back to the window: pick up changes made from the tray menu.
        let focused = ctx.input(|i| i.focused);
        if focused && !self.focused {
            self.cfg = Config::load();
            self.saved = self.cfg.clone();
            self.autostart = shared::autostart_on();
        }
        self.focused = focused;

        self.record_shortcut(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::symmetric(18.0, 14.0)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    self.header(ui);
                    ui.add_enabled_ui(self.cfg.enabled, |ui| {
                        pad_picture(ui, &self.cfg);
                        self.edges(ui);
                        self.corners(ui);
                        self.feel(ui);
                    });
                    self.general(ui);
                    ui.add_space(6.0);
                });
            });

        if self.cfg != self.saved {
            self.cfg.save();
            self.saved = self.cfg.clone();
            shared::notify_tray_app();
        }
    }
}

impl App {
    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Periphery").size(22.0).strong().color(Color32::WHITE));
                let (note, color) = if !self.has_touchpad {
                    ("No precision touchpad found on this PC, so gestures cannot work.", WARN)
                } else if self.cfg.enabled {
                    ("Your touchpad edges and corners are live.", MUTED)
                } else {
                    ("Turned off. The touchpad behaves as normal.", MUTED)
                };
                ui.label(RichText::new(note).size(12.5).color(color));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                toggle(ui, &mut self.cfg.enabled);
            });
        });
    }

    fn edges(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.cfg;
        let (vol_side, bri_side) = if c.swap_sides { ("Left", "Right") } else { ("Right", "Left") };
        card(ui, "EDGES", |ui| {
            row(ui, "Volume", &format!("{vol_side} edge, slide up and down"), |ui| {
                toggle(ui, &mut c.volume);
            });
            divider(ui);
            row(ui, "Brightness", &format!("{bri_side} edge, slide up and down"), |ui| {
                toggle(ui, &mut c.brightness);
            });
            divider(ui);
            row(ui, "Switch windows", "Bottom edge, slide sideways", |ui| {
                toggle(ui, &mut c.windows);
            });
            divider(ui);
            row(ui, "Switch tabs", "Top edge, slide sideways", |ui| {
                toggle(ui, &mut c.tabs);
            });
            divider(ui);
            row(ui, "Swap sides", "Volume on the left, brightness on the right", |ui| {
                toggle(ui, &mut c.swap_sides);
            });
        });
    }

    fn corners(&mut self, ui: &mut egui::Ui) {
        card(ui, "CORNER DOUBLE-TAP", |ui| {
            small(ui, "Each corner can open any app, file or web address, press a keyboard shortcut, or run a built-in action.", MUTED);
            ui.add_space(4.0);
            for i in 0..4 {
                if i > 0 {
                    divider(ui);
                }
                let slot = &mut self.cfg.corners[i];
                row(ui, CORNER_NAMES[i], "", |ui| {
                    egui::ComboBox::from_id_salt(("corner", i))
                        .width(170.0)
                        .selected_text(slot.label())
                        .show_ui(ui, |ui| {
                            // The user's own actions come first so they are not missed.
                            let is_run = matches!(slot, Slot::Run(_));
                            if ui.selectable_label(is_run, "Open app or file").clicked() && !is_run {
                                *slot = Slot::Run(String::new());
                            }
                            let is_keys = matches!(slot, Slot::Keys(_));
                            if ui.selectable_label(is_keys, "Keyboard shortcut").clicked() && !is_keys {
                                *slot = Slot::Keys(String::new());
                            }
                            ui.separator();
                            for a in Action::ALL {
                                let on = *slot == Slot::Builtin(a);
                                if ui.selectable_label(on, a.label()).clicked() {
                                    *slot = Slot::Builtin(a);
                                }
                            }
                        });
                });
                match slot {
                    Slot::Keys(text) => {
                        ui.horizontal(|ui| {
                            if self.recording == Some(i) {
                                ui.label(RichText::new("Press the shortcut now").color(ACCENT));
                                if ui.button("Cancel").clicked() {
                                    self.recording = None;
                                }
                            } else {
                                ui.add(
                                    egui::TextEdit::singleline(text)
                                        .hint_text("for example ctrl+shift+esc")
                                        .desired_width(250.0),
                                );
                                if ui.button("Record").clicked() {
                                    self.recording = Some(i);
                                }
                            }
                        });
                        if !text.trim().is_empty() && keys::parse(text).is_none() {
                            small(ui, "That is not a shortcut I can press. Use names like ctrl, shift, alt, win, f5, tab.", WARN);
                        } else {
                            small(ui, "Record cannot capture the Windows key. Type it instead, like win+e.", MUTED);
                        }
                    }
                    Slot::Run(text) => {
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Browse…").clicked() {
                                    if let Some(path) = browse() {
                                        *text = path;
                                    }
                                }
                                ui.add(
                                    egui::TextEdit::singleline(text)
                                        .hint_text("notepad.exe, a file or folder path, or a web address")
                                        .desired_width(f32::INFINITY),
                                );
                            });
                        });
                        small(ui, "Arguments can follow the app name. Put a path with spaces in quotes.", MUTED);
                    }
                    Slot::Builtin(_) => {}
                }
            }
        });
    }

    fn feel(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.cfg;
        card(ui, "FEEL", |ui| {
            row(ui, "Edge width", "How much of the pad counts as an edge", |ui| {
                segmented(ui, &mut c.edge, ["Narrow", "Normal", "Wide"]);
            });
            divider(ui);
            row(ui, "Slide speed", "How far you slide for the full range", |ui| {
                segmented(ui, &mut c.speed, ["Slow", "Normal", "Fast"]);
            });
            divider(ui);
            row(ui, "Hold pointer still", "The cursor stays put while you slide", |ui| {
                toggle(ui, &mut c.hold_pointer);
            });
            divider(ui);
            row(ui, "Fine control", "Hold Shift while sliding for 4x finer steps", |ui| {
                toggle(ui, &mut c.fine_control);
            });
            divider(ui);
            row(ui, "Precise sliding", "Always use the finer steps", |ui| {
                toggle(ui, &mut c.precise);
            });
        });
    }

    fn general(&mut self, ui: &mut egui::Ui) {
        card(ui, "GENERAL", |ui| {
            row(ui, "Start with Windows", "Run Periphery when you sign in", |ui| {
                if toggle(ui, &mut self.autostart).changed() {
                    shared::set_autostart(self.autostart);
                }
            });
        });
    }

    // While recording, the next key press (with its modifiers) becomes the shortcut.
    fn record_shortcut(&mut self, ctx: &egui::Context) {
        let Some(i) = self.recording else { return };
        // Some(text) is the shortcut pressed, Some("") means cancel.
        let pressed = ctx.input(|input| {
            input.events.iter().find_map(|e| match e {
                // Ctrl+C, X and V arrive as copy, cut and paste, not as keys.
                egui::Event::Copy => Some("ctrl+c".to_string()),
                egui::Event::Cut => Some("ctrl+x".to_string()),
                egui::Event::Paste(_) => Some("ctrl+v".to_string()),
                egui::Event::Key { key, pressed: true, modifiers: m, .. } => {
                    if *key == egui::Key::Escape && m.is_none() {
                        return Some(String::new()); // plain Esc cancels
                    }
                    let mut text = String::new();
                    for (held, name) in [(m.ctrl, "ctrl+"), (m.alt, "alt+"), (m.shift, "shift+")] {
                        if held {
                            text.push_str(name);
                        }
                    }
                    Some(text + &key.name().to_lowercase())
                }
                _ => None,
            })
        });
        let Some(text) = pressed else { return };
        self.recording = None;
        if text.is_empty() {
            return;
        }
        if let Slot::Keys(slot_text) = &mut self.cfg.corners[i] {
            *slot_text = text;
        }
    }
}

// ---- small building blocks ----

// Shows the Windows file picker. Gives the chosen path, in quotes if it has
// spaces so that arguments can be typed after it.
fn browse() -> Option<String> {
    let filter: Vec<u16> = "Apps and shortcuts\0*.exe;*.lnk;*.bat;*.cmd\0All files\0*.*\0\0"
        .encode_utf16()
        .collect();
    let mut file = [0u16; 1024];
    unsafe {
        let owner = FindWindowW(PCWSTR::null(), &HSTRING::from(SETTINGS_TITLE)).unwrap_or_default();
        let mut ofn = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: owner,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: PWSTR(file.as_mut_ptr()),
            nMaxFile: file.len() as u32,
            // Keep a picked shortcut as it is, so its own arguments still apply.
            Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_NODEREFERENCELINKS,
            ..Default::default()
        };
        if !GetOpenFileNameW(&mut ofn).as_bool() {
            return None; // cancelled
        }
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    let path = String::from_utf16_lossy(&file[..len]);
    Some(if path.contains(' ') { format!("\"{path}\"") } else { path })
}

fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(12.0);
    ui.label(RichText::new(title).size(11.0).color(MUTED).strong());
    ui.add_space(2.0);
    egui::Frame::none()
        .fill(CARD)
        .rounding(Rounding::same(10.0))
        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

fn row(ui: &mut egui::Ui, title: &str, hint: &str, right: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).size(14.0).color(Color32::from_gray(235)));
            if !hint.is_empty() {
                ui.label(RichText::new(hint).size(11.5).color(MUTED));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
}

fn divider(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, LINE);
}

fn small(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).size(11.0).color(color));
}

fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(38.0, 22.0), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool(response.id, *on);
    let fade = if ui.is_enabled() { 1.0 } else { 0.4 };
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
    let track = Color32::from_rgb(mix(OFF.r(), ACCENT.r()), mix(OFF.g(), ACCENT.g()), mix(OFF.b(), ACCENT.b()));
    ui.painter().rect_filled(rect, Rounding::same(11.0), track.gamma_multiply(fade));
    let x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), 8.0, Color32::WHITE.gamma_multiply(fade));
    response
}

// Three choices side by side. Called inside a right-to-left layout, so added in reverse.
fn segmented(ui: &mut egui::Ui, value: &mut u8, names: [&str; 3]) {
    ui.spacing_mut().item_spacing.x = 4.0;
    for (i, name) in names.iter().enumerate().rev() {
        ui.selectable_value(value, i as u8, *name);
    }
}

// A drawing of the touchpad: edges and corners that are switched on light up.
fn pad_picture(ui: &mut egui::Ui, cfg: &Config) {
    ui.add_space(14.0);
    let size = egui::vec2(ui.available_width(), 132.0);
    let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let pad = egui::Rect::from_center_size(area.center(), egui::vec2(214.0, 126.0));
    let p = ui.painter();
    p.rect_filled(pad, Rounding::same(14.0), CARD);
    p.rect_stroke(pad, Rounding::same(14.0), Stroke::new(1.0_f32, LINE));

    let lit = |on: bool| if on && cfg.enabled { ACCENT } else { OFF };
    let (right_on, left_on) =
        if cfg.swap_sides { (cfg.brightness, cfg.volume) } else { (cfg.volume, cfg.brightness) };
    let inset = 9.0;
    let gap = 30.0; // leave the corners clear
    let bar = |a: egui::Pos2, b: egui::Pos2, on: bool| {
        p.line_segment([a, b], Stroke::new(4.0_f32, lit(on)));
    };
    bar(
        egui::pos2(pad.right() - inset, pad.top() + gap),
        egui::pos2(pad.right() - inset, pad.bottom() - gap),
        right_on,
    );
    bar(
        egui::pos2(pad.left() + inset, pad.top() + gap),
        egui::pos2(pad.left() + inset, pad.bottom() - gap),
        left_on,
    );
    bar(
        egui::pos2(pad.left() + gap, pad.bottom() - inset),
        egui::pos2(pad.right() - gap, pad.bottom() - inset),
        cfg.windows,
    );
    bar(
        egui::pos2(pad.left() + gap, pad.top() + inset),
        egui::pos2(pad.right() - gap, pad.top() + inset),
        cfg.tabs,
    );
    let d = 15.0;
    let corners = [
        egui::pos2(pad.left() + d, pad.top() + d),
        egui::pos2(pad.right() - d, pad.top() + d),
        egui::pos2(pad.left() + d, pad.bottom() - d),
        egui::pos2(pad.right() - d, pad.bottom() - d),
    ];
    for (pos, slot) in corners.iter().zip(&cfg.corners) {
        p.circle_filled(*pos, 4.5, lit(!slot.is_nothing()));
    }

    // Labels inside the pad, next to each edge.
    let label = |pos: egui::Pos2, align: egui::Align2, text: &str, on: bool| {
        let color = if on && cfg.enabled { Color32::from_gray(215) } else { Color32::from_gray(95) };
        p.text(pos, align, text, egui::FontId::proportional(11.0), color);
    };
    let (right_name, left_name) =
        if cfg.swap_sides { ("Brightness", "Volume") } else { ("Volume", "Brightness") };
    label(egui::pos2(pad.right() - 20.0, pad.center().y), egui::Align2::RIGHT_CENTER, right_name, right_on);
    label(egui::pos2(pad.left() + 20.0, pad.center().y), egui::Align2::LEFT_CENTER, left_name, left_on);
    label(egui::pos2(pad.center().x, pad.top() + 18.0), egui::Align2::CENTER_TOP, "Tabs", cfg.tabs);
    label(egui::pos2(pad.center().x, pad.bottom() - 18.0), egui::Align2::CENTER_BOTTOM, "Windows", cfg.windows);
}
