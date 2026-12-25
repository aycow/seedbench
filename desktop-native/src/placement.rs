//! Remember outer pixel bounds, including Windows decorations. Never move an unrelated window.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Default, Debug)]
pub struct Saved {
    rect: [i32; 4],
    dpi: u32,
    maximized: bool,
}

#[cfg(any(windows, test))]
fn fit(work: [i32; 4], saved: Option<Saved>, dpi: u32, frame: [i32; 2]) -> [i32; 4] {
    let [left, top, right, bottom] = work;
    let scale = dpi.clamp(48, 960) as f64 / 96.;
    let axis = |i: usize, lo: i32, hi: i32, ideal: i32, minimum: i32| {
        let total = hi.saturating_sub(lo).max(1);
        let size = saved
            .map(|s| {
                (s.rect[i + 2].saturating_sub(s.rect[i]) as f64 * dpi as f64
                    / s.dpi.clamp(48, 960) as f64)
                    .round() as i32
            })
            .unwrap_or((ideal as f64 * scale) as i32 + frame[i]);
        let size = size
            .max((minimum as f64 * scale) as i32 + frame[i])
            .min(total);
        let first = saved
            .map(|s| s.rect[i])
            .unwrap_or(lo + (total - size) / 2)
            .clamp(lo, hi - size);
        (first, first + size)
    };
    let (x, r) = axis(0, left, right, 1440, 800);
    let (y, b) = axis(1, top, bottom, 900, 520);
    [x, y, r, b]
}

#[cfg(windows)]
#[derive(Default)]
pub struct Placement {
    previous: Option<([i32; 4], u32)>,
    last: Option<std::time::Instant>,
}

#[cfg(windows)]
impl Placement {
    pub fn update(
        &mut self,
        frame: &eframe::Frame,
        ctx: &eframe::egui::Context,
        local: &mut crate::distribution::Local,
    ) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::{
            Foundation::RECT,
            Graphics::Gdi::*,
            UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
        };
        let closing = ctx.input(|i| i.viewport().close_requested());
        if !closing && self.last.is_some_and(|t| t.elapsed().as_millis() < 180) {
            return;
        }
        let Ok(handle) = frame.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(window) = handle.as_raw() else {
            return;
        };
        let hwnd = window.hwnd.get() as _;
        self.last = Some(std::time::Instant::now());
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
        // SAFETY: the borrowed HWND belongs to this eframe invocation. Win32 output
        // structs are initialized locally, and no pointers survive this call.
        unsafe {
            if IsIconic(hwnd) != 0 {
                return;
            }
            let mut outer = RECT::default();
            let mut client = RECT::default();
            if GetWindowRect(hwnd, &mut outer) == 0 || GetClientRect(hwnd, &mut client) == 0 {
                return;
            }
            let initial = self.previous.is_none();
            let saved = local.window.filter(|s| {
                s.rect[0] < s.rect[2] && s.rect[1] < s.rect[3] && (48..=960).contains(&s.dpi)
            });
            let monitor = if let Some(s) = saved.filter(|_| initial) {
                let [left, top, right, bottom] = s.rect;
                MonitorFromRect(
                    &RECT {
                        left,
                        top,
                        right,
                        bottom,
                    },
                    MONITOR_DEFAULTTONEAREST,
                )
            } else {
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
            };
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return;
            }
            let w = info.rcWork;
            if w.right <= w.left || w.bottom <= w.top {
                return;
            }
            let work = [w.left, w.top, w.right, w.bottom];
            let dpi = GetDpiForWindow(hwnd).max(96);
            let mut bounds = [outer.left, outer.top, outer.right, outer.bottom];
            let maximized = IsZoomed(hwnd) != 0;
            let changed = self.previous != Some((work, dpi));
            self.previous = Some((work, dpi));
            if maximized {
                local
                    .window
                    .get_or_insert(Saved {
                        rect: work,
                        dpi,
                        maximized: true,
                    })
                    .maximized = true;
            } else {
                if changed {
                    let frame_size = [
                        outer.right - outer.left - client.right,
                        outer.bottom - outer.top - client.bottom,
                    ];
                    let choice = if initial {
                        saved
                    } else {
                        Some(Saved {
                            rect: bounds,
                            dpi,
                            maximized: false,
                        })
                    };
                    let target = fit(work, choice, dpi, frame_size);
                    if target != bounds {
                        let [x, y, r, b] = target;
                        if SetWindowPos(
                            hwnd,
                            std::ptr::null_mut(),
                            x,
                            y,
                            r - x,
                            b - y,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        ) != 0
                        {
                            bounds = target;
                        }
                    }
                }
                let restore = initial && saved.is_some_and(|s| s.maximized);
                local.window = Some(Saved {
                    rect: bounds,
                    dpi,
                    maximized: restore,
                });
                if restore {
                    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Maximized(true));
                }
            }
            if closing {
                local.store()
            }
        }
    }
}

#[test]
fn monitor_work_area_and_restored_geometry() {
    for (w, h, dpi) in [
        (1024, 768, 96),
        (1280, 720, 96),
        (1366, 768, 96),
        (1920, 1080, 96),
        (1920, 1080, 120),
        (2560, 1440, 144),
        (3840, 2160, 192),
    ] {
        for x in [-w, 0, w] {
            for area in [
                [x, 0, x + w, h - 48],
                [x + 60, -h, x + w, 0],
                [x, 60, x + w, h],
            ] {
                for saved in [
                    None,
                    Some(Saved {
                        rect: [-4096, -1990, -1024, 100],
                        dpi: 144,
                        maximized: true,
                    }),
                    Some(Saved {
                        rect: [2000, 900, 2750, 1500],
                        dpi: 96,
                        maximized: false,
                    }),
                ] {
                    let [l, t, r, b] = fit(area, saved, dpi, [16, 48]);
                    assert!(
                        area[0] <= l
                            && l < r
                            && r <= area[2]
                            && area[1] <= t
                            && t < b
                            && b <= area[3]
                    );
                }
            }
        }
    }
}
