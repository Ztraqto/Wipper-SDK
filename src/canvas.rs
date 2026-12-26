//! The size of the picture a timelapse begins with. It stays that size for good (its parts become
//! one video), so it is measured once, from what is recorded: as the Wipper plugin does.

use wipper_protocol::request::{Request, Target};
use wipper_protocol::{screen, timelapse as link};

/// The picture `request` records now, in pixels; None while its source cannot be seen.
pub(crate) fn measure(request: &Request) -> Option<[u32; 2]> {
    let bottom = request
        .layers
        .iter()
        .find(|l| !matches!(l.target, Target::Cursor | Target::None))?;
    let rect = system::physical(|| match &bottom.target {
        Target::Region { rect } => Some(*rect),
        Target::Monitor { index } => screen::monitors().get(*index as usize).copied(),
        Target::Window { hwnd } => system::window(*hwnd),
        Target::Daw => system::main_window(request.daw_process()),
        Target::None | Target::Cursor => None,
    })?;
    Some(link::canvas_size(rect, bottom.crop))
}

#[cfg(windows)]
mod system {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        SetThreadDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, GetWindowThreadProcessId,
        IsWindowVisible, WS_EX_TOOLWINDOW,
    };
    pub use wipper_protocol::screen::shown_rect as window;

    /// Physical pixels while it lives, whatever the program told Windows about its scaling.
    struct Physical(DPI_AWARENESS_CONTEXT);

    impl Physical {
        fn new() -> Self {
            // SAFETY: a constant of the system; only this thread is changed.
            Self(unsafe {
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
            })
        }
    }

    impl Drop for Physical {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: what the call in `new` returned, on the same thread.
                unsafe { SetThreadDpiAwarenessContext(self.0) };
            }
        }
    }

    /// Asks `f` on a thread that sees physical pixels.
    pub fn physical<T>(f: impl FnOnce() -> T) -> T {
        let _physical = Physical::new();
        f()
    }

    /// The largest visible window of its own of process `pid`: the one the Engine records.
    pub fn main_window(pid: u32) -> Option<[i32; 4]> {
        struct Find {
            pid: u32,
            best: Option<([i32; 4], i64)>,
        }
        unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> i32 {
            // SAFETY: the structure below, for the time of the enumeration; questions about a
            // window.
            let (find, ours) = unsafe {
                let find = &mut *(data as *mut Find);
                if IsWindowVisible(hwnd) == 0 {
                    return 1;
                }
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                let mut cloaked = 0u32;
                let known = DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAKED as u32,
                    (&raw mut cloaked).cast(),
                    size_of::<u32>() as u32,
                );
                let ours = pid == find.pid
                    && GetWindow(hwnd, GW_OWNER).is_null()
                    && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
                    && !(known == 0 && cloaked != 0);
                (find, ours)
            };
            if ours && let Some(r) = window(hwnd as i64) {
                let area = i64::from(r[2] - r[0]) * i64::from(r[3] - r[1]);
                if find.best.is_none_or(|(_, best)| area > best) {
                    find.best = Some((r, area));
                }
            }
            1
        }
        let mut find = Find { pid, best: None };
        // SAFETY: `each` runs only during the call, with the structure.
        unsafe { EnumWindows(Some(each), &raw mut find as LPARAM) };
        find.best.map(|(r, _)| r)
    }
}

#[cfg(target_os = "macos")]
mod system {
    use wipper_protocol::macos::{CGRect, on_screen_windows_bare};

    /// Points, which [`super::link::canvas_size`] makes pixels.
    pub fn physical<T>(f: impl FnOnce() -> T) -> T {
        f()
    }

    pub fn window(window: i64) -> Option<[i32; 4]> {
        on_screen_windows_bare()
            .iter()
            .find(|w| i64::from(w.id) == window)
            .map(|w| w.bounds.corners())
    }

    /// The largest ordinary window of process `pid`: the one the Engine records.
    pub fn main_window(pid: u32) -> Option<[i32; 4]> {
        let area = |r: &CGRect| r.size.width * r.size.height;
        on_screen_windows_bare()
            .into_iter()
            .filter(|w| w.pid == pid && w.layer == 0 && w.alpha > 0.0 && w.sharing != 0)
            .max_by(|a, b| area(&a.bounds).total_cmp(&area(&b.bounds)))
            .map(|w| w.bounds.corners())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    pub fn physical<T>(f: impl FnOnce() -> T) -> T {
        f()
    }

    pub fn window(_: i64) -> Option<[i32; 4]> {
        None
    }

    pub fn main_window(_: u32) -> Option<[i32; 4]> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wipper_protocol::request::Layer;

    #[test]
    fn a_picture_has_even_sides_and_the_pointer_is_none() {
        let of = |targets: &[Target]| {
            measure(&Request {
                layers: targets
                    .iter()
                    .map(|t| Layer {
                        target: t.clone(),
                        ..Layer::default()
                    })
                    .collect(),
                ..Request::default()
            })
        };
        let k = if cfg!(target_os = "macos") { 2 } else { 1 };
        let region = Target::Region {
            rect: [10, 10, 111, 60],
        };
        let expected = if k == 2 { [202, 100] } else { [102, 50] };
        assert_eq!(of(&[Target::Cursor, region]), Some(expected));
        assert_eq!(of(&[Target::Cursor]), None);
        assert_eq!(of(&[Target::Window { hwnd: 0 }]), None);
    }
}
