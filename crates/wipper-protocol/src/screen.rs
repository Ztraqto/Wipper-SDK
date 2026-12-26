//! Where the monitors and the windows are on the screen, as the Engine captures them. Windows:
//! physical pixels, when the calling thread is aware of the monitors' scaling. macOS: points.

/// The monitors' rectangles, the main one first.
#[cfg(windows)]
pub fn monitors() -> Vec<[i32; 4]> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> i32 {
        // SAFETY: the list below, for the time of the enumeration.
        let list = unsafe { &mut *(data as *mut Vec<([i32; 4], bool)>) };
        list.extend(monitor_info(monitor));
        1
    }
    let mut list: Vec<([i32; 4], bool)> = Vec::new();
    // SAFETY: `each` runs only during the call, with the list.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(each),
            &raw mut list as LPARAM,
        )
    };
    list.sort_by_key(|(_, main)| !main);
    list.into_iter().map(|(rect, _)| rect).collect()
}

#[cfg(target_os = "macos")]
pub fn monitors() -> Vec<[i32; 4]> {
    crate::macos::displays()
        .into_iter()
        .map(|(_, r)| r.corners())
        .collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn monitors() -> Vec<[i32; 4]> {
    Vec::new()
}

/// A monitor's rectangle, and whether it is the main one.
#[cfg(windows)]
fn monitor_info(monitor: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> Option<([i32; 4], bool)> {
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO};
    use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: a structure that says its size.
    let known = unsafe { GetMonitorInfoW(monitor, &mut info) } != 0;
    known.then(|| {
        (
            corners(&info.rcMonitor),
            info.dwFlags & MONITORINFOF_PRIMARY != 0,
        )
    })
}

#[cfg(windows)]
fn corners(r: &windows_sys::Win32::Foundation::RECT) -> [i32; 4] {
    [r.left, r.top, r.right, r.bottom]
}

/// The part of the screen a window shows: without the borders that cannot be seen, and a maximized
/// window without what is off its monitor. None: it is minimized or gone.
#[cfg(windows)]
pub fn shown_rect(window: i64) -> Option<[i32; 4]> {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsZoomed};
    let window = window as HWND;
    let (mut whole, mut frame) = (RECT::default(), RECT::default());
    // SAFETY: questions about a window (one that is gone: refused) into rectangles of this size.
    let (framed, maximized) = unsafe {
        if IsIconic(window) != 0 || GetWindowRect(window, &mut whole) == 0 {
            return None;
        }
        let told = DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&raw mut frame).cast(),
            size_of::<RECT>() as u32,
        );
        (
            told == 0 && frame.right > frame.left && frame.bottom > frame.top,
            IsZoomed(window) != 0,
        )
    };
    let mut r = corners(if framed { &frame } else { &whole });
    // SAFETY: a question about a window.
    let monitor = maximized.then(|| unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) });
    if let Some((m, _)) = monitor.and_then(monitor_info) {
        r = [
            r[0].max(m[0]),
            r[1].max(m[1]),
            r[2].min(m[2]),
            r[3].min(m[3]),
        ];
    }
    (r[2] - r[0] >= 2 && r[3] - r[1] >= 2).then_some(r)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_window_that_is_none_shows_nothing() {
        #[cfg(windows)]
        assert_eq!(super::shown_rect(0), None);
        assert!(super::monitors().iter().all(|m| m[2] > m[0] && m[3] > m[1]));
    }
}
