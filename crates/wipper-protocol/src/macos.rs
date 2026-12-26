//! macOS: the few CoreFoundation and CoreGraphics calls Wipper uses (the Engine's capture, the
//! plugin's list of windows and monitors), declared by hand (C ABI), and small safe helpers.

#![allow(non_upper_case_globals, non_snake_case, dead_code)]

use std::ffi::c_void;

pub type CFTypeRef = *const c_void;
pub type CFArrayRef = *const c_void;
pub type CFDictionaryRef = *const c_void;
pub type CFStringRef = *const c_void;
pub type CFNumberRef = *const c_void;
pub type CFDataRef = *const c_void;
pub type CFAllocatorRef = *const c_void;
pub type CFIndex = isize;
pub type Boolean = u8;
pub type OSStatus = i32;
pub type CGImageRef = *const c_void;
pub type CGDataProviderRef = *const c_void;
pub type CGColorSpaceRef = *const c_void;
pub type CGContextRef = *const c_void;
pub type CGDirectDisplayID = u32;
pub type CGWindowID = u32;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGSize {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}

impl CGRect {
    /// Left, top, right, bottom, in whole points.
    pub fn corners(&self) -> [i32; 4] {
        [
            self.origin.x.round() as i32,
            self.origin.y.round() as i32,
            (self.origin.x + self.size.width).round() as i32,
            (self.origin.y + self.size.height).round() as i32,
        ]
    }
}

#[repr(C)]
pub struct CFArrayCallBacks {
    _private: [u8; 0],
}

#[repr(C)]
pub struct CFDictionaryKeyCallBacks {
    _private: [u8; 0],
}

#[repr(C)]
pub struct CFDictionaryValueCallBacks {
    _private: [u8; 0],
}

pub const kCFNumberSInt32Type: CFIndex = 3;
pub const kCFNumberSInt64Type: CFIndex = 4;
pub const kCFNumberFloat64Type: CFIndex = 6;
pub const kCFStringEncodingUTF8: u32 = 0x0800_0100;

pub const kCGWindowListOptionAll: u32 = 0;
pub const kCGWindowListOptionOnScreenOnly: u32 = 1 << 0;
pub const kCGWindowListOptionOnScreenAboveWindow: u32 = 1 << 1;
pub const kCGWindowListOptionOnScreenBelowWindow: u32 = 1 << 2;
pub const kCGWindowListOptionIncludingWindow: u32 = 1 << 3;
pub const kCGWindowListExcludeDesktopElements: u32 = 1 << 4;
pub const kCGNullWindowID: CGWindowID = 0;
pub const kCGWindowImageDefault: u32 = 0;
pub const kCGWindowImageBoundsIgnoreFraming: u32 = 1 << 0;
pub const kCGWindowImageShouldBeOpaque: u32 = 1 << 1;
pub const kCGWindowImageBestResolution: u32 = 1 << 3;
pub const kCGWindowImageNominalResolution: u32 = 1 << 4;

pub const kCGBitmapByteOrderMask: u32 = 0x7000;
pub const kCGBitmapByteOrder32Little: u32 = 2 << 12;
pub const kCGBitmapAlphaInfoMask: u32 = 0x1f;
pub const kCGImageAlphaPremultipliedFirst: u32 = 2;
/// kCGImageAlphaPremultipliedLast, kCGImageAlphaLast, kCGImageAlphaNoneSkipLast.
pub const ALPHA_LAST: [u32; 3] = [1, 3, 5];

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub static kCFAllocatorDefault: CFAllocatorRef;
    pub static kCFTypeDictionaryKeyCallBacks: CFDictionaryKeyCallBacks;
    pub static kCFTypeDictionaryValueCallBacks: CFDictionaryValueCallBacks;
    pub static kCFTypeArrayCallBacks: CFArrayCallBacks;
    pub static kCFBooleanTrue: CFTypeRef;
    pub static kCFBooleanFalse: CFTypeRef;

    pub fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    pub fn CFRelease(cf: CFTypeRef);
    pub fn CFGetTypeID(cf: CFTypeRef) -> usize;
    pub fn CFStringGetTypeID() -> usize;
    pub fn CFNumberGetTypeID() -> usize;
    pub fn CFArrayGetCount(a: CFArrayRef) -> CFIndex;
    pub fn CFArrayGetValueAtIndex(a: CFArrayRef, i: CFIndex) -> *const c_void;
    pub fn CFArrayCreate(alloc: CFAllocatorRef, values: *const *const c_void, n: CFIndex, callbacks: *const CFArrayCallBacks) -> CFArrayRef;
    pub fn CFDictionaryGetValue(d: CFDictionaryRef, key: *const c_void) -> *const c_void;
    pub fn CFDictionaryCreate(
        alloc: CFAllocatorRef,
        keys: *const *const c_void,
        values: *const *const c_void,
        n: CFIndex,
        kc: *const CFDictionaryKeyCallBacks,
        vc: *const CFDictionaryValueCallBacks,
    ) -> CFDictionaryRef;
    pub fn CFNumberGetValue(n: CFNumberRef, kind: CFIndex, out: *mut c_void) -> Boolean;
    pub fn CFNumberCreate(alloc: CFAllocatorRef, kind: CFIndex, value: *const c_void) -> CFNumberRef;
    pub fn CFStringGetLength(s: CFStringRef) -> CFIndex;
    pub fn CFStringGetCString(s: CFStringRef, buf: *mut u8, size: CFIndex, encoding: u32) -> Boolean;
    pub fn CFStringCreateWithBytes(alloc: CFAllocatorRef, bytes: *const u8, n: CFIndex, encoding: u32, external: Boolean) -> CFStringRef;
    pub fn CFDataGetBytePtr(d: CFDataRef) -> *const u8;
    pub fn CFDataGetLength(d: CFDataRef) -> CFIndex;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub static kCGWindowNumber: CFStringRef;
    pub static kCGWindowOwnerPID: CFStringRef;
    pub static kCGWindowOwnerName: CFStringRef;
    pub static kCGWindowName: CFStringRef;
    pub static kCGWindowBounds: CFStringRef;
    pub static kCGWindowLayer: CFStringRef;
    pub static kCGWindowAlpha: CFStringRef;
    pub static kCGWindowIsOnscreen: CFStringRef;
    pub static kCGWindowSharingState: CFStringRef;
    pub static CGRectNull: CGRect;
    pub static kCGColorSpaceSRGB: CFStringRef;

    pub fn CGWindowListCopyWindowInfo(option: u32, relative_to: CGWindowID) -> CFArrayRef;
    pub fn CGWindowListCreateImage(bounds: CGRect, option: u32, window: CGWindowID, image_option: u32) -> CGImageRef;
    pub fn CGWindowListCreateImageFromArray(bounds: CGRect, windows: CFArrayRef, image_option: u32) -> CGImageRef;
    pub fn CGRectMakeWithDictionaryRepresentation(dict: CFDictionaryRef, rect: *mut CGRect) -> bool;
    pub fn CGGetActiveDisplayList(max: u32, displays: *mut CGDirectDisplayID, count: *mut u32) -> i32;
    pub fn CGMainDisplayID() -> CGDirectDisplayID;
    pub fn CGDisplayBounds(display: CGDirectDisplayID) -> CGRect;
    pub fn CGDisplayPixelsWide(display: CGDirectDisplayID) -> usize;
    pub fn CGDisplayCreateImage(display: CGDirectDisplayID) -> CGImageRef;
    pub fn CGDisplayCreateImageForRect(display: CGDirectDisplayID, rect: CGRect) -> CGImageRef;
    pub fn CGImageGetWidth(image: CGImageRef) -> usize;
    pub fn CGImageGetHeight(image: CGImageRef) -> usize;
    pub fn CGImageGetBitsPerComponent(image: CGImageRef) -> usize;
    pub fn CGImageGetBitsPerPixel(image: CGImageRef) -> usize;
    pub fn CGImageGetBytesPerRow(image: CGImageRef) -> usize;
    pub fn CGImageGetBitmapInfo(image: CGImageRef) -> u32;
    pub fn CGImageGetDataProvider(image: CGImageRef) -> CGDataProviderRef;
    pub fn CGDataProviderCopyData(provider: CGDataProviderRef) -> CFDataRef;
    pub fn CGColorSpaceCreateWithName(name: CFStringRef) -> CGColorSpaceRef;
    pub fn CGBitmapContextCreate(data: *mut c_void, width: usize, height: usize, bits_per_component: usize, bytes_per_row: usize, space: CGColorSpaceRef, info: u32) -> CGContextRef;
    pub fn CGContextDrawImage(context: CGContextRef, rect: CGRect, image: CGImageRef);
    pub fn CGPreflightScreenCaptureAccess() -> bool;
    pub fn CGRequestScreenCaptureAccess() -> bool;
}

/// An owned CoreFoundation object (released when dropped).
pub struct Owned(pub CFTypeRef);

impl Owned {
    /// Takes a reference from a "Create" or "Copy" call; None for null.
    pub fn new(p: CFTypeRef) -> Option<Owned> {
        (!p.is_null()).then_some(Owned(p))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

// SAFETY: CoreFoundation objects are reference counted atomically; the ones kept here are
// immutable.
unsafe impl Send for Owned {}

/// A CFString as a Rust string.
pub fn string(s: CFStringRef) -> Option<String> {
    if s.is_null() || unsafe { CFGetTypeID(s) != CFStringGetTypeID() } {
        return None;
    }
    let len = unsafe { CFStringGetLength(s) };
    let mut buf = vec![0u8; len as usize * 4 + 1];
    if unsafe { CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as CFIndex, kCFStringEncodingUTF8) } == 0 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    buf.truncate(end);
    String::from_utf8(buf).ok()
}

/// A new CFString (owned).
pub fn cfstring(s: &str) -> Owned {
    Owned(unsafe { CFStringCreateWithBytes(kCFAllocatorDefault, s.as_ptr(), s.len() as CFIndex, kCFStringEncodingUTF8, 0) })
}

/// A new CFNumber holding an i32 (owned).
pub fn cfnumber_i32(v: i32) -> Owned {
    Owned(unsafe { CFNumberCreate(kCFAllocatorDefault, kCFNumberSInt32Type, &v as *const i32 as *const c_void) })
}

/// A new CFNumber holding an f64 (owned).
pub fn cfnumber_f64(v: f64) -> Owned {
    Owned(unsafe { CFNumberCreate(kCFAllocatorDefault, kCFNumberFloat64Type, &v as *const f64 as *const c_void) })
}

/// A CFNumber's value as i64.
pub fn number(n: CFNumberRef) -> Option<i64> {
    if n.is_null() || unsafe { CFGetTypeID(n) != CFNumberGetTypeID() } {
        return None;
    }
    let mut v = 0i64;
    (unsafe { CFNumberGetValue(n, kCFNumberSInt64Type, &mut v as *mut i64 as *mut c_void) } != 0).then_some(v)
}

/// A dictionary of CF objects (owned); the keys and values are retained by it.
pub fn dictionary(pairs: &[(CFTypeRef, CFTypeRef)]) -> Owned {
    let keys: Vec<*const c_void> = pairs.iter().map(|p| p.0).collect();
    let values: Vec<*const c_void> = pairs.iter().map(|p| p.1).collect();
    Owned(unsafe {
        CFDictionaryCreate(
            kCFAllocatorDefault,
            keys.as_ptr(),
            values.as_ptr(),
            pairs.len() as CFIndex,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        )
    })
}

/// A window as CoreGraphics lists it.
#[derive(Clone, Debug)]
pub struct WindowInfo {
    pub id: CGWindowID,
    pub pid: u32,
    pub owner: String,
    pub title: String,
    /// In points, global display coordinates (top left of the main display at 0, 0; y down).
    pub bounds: CGRect,
    pub layer: i64,
    pub alpha: f64,
    /// 0 = not shared (`NSWindowSharingNone`: left out of captures).
    pub sharing: i64,
}

/// The windows on the screen, front first.
pub fn on_screen_windows() -> Vec<WindowInfo> {
    windows_with(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID)
}

/// As [`on_screen_windows`], without the names (`owner`, `title` empty): for what runs many times
/// a second (the capture), where making strings of every window's names is wasted.
pub fn on_screen_windows_bare() -> Vec<WindowInfo> {
    list_windows(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID, false)
}

pub fn windows_with(option: u32, relative_to: CGWindowID) -> Vec<WindowInfo> {
    list_windows(option, relative_to, true)
}

fn list_windows(option: u32, relative_to: CGWindowID, names: bool) -> Vec<WindowInfo> {
    let Some(list) = Owned::new(unsafe { CGWindowListCopyWindowInfo(option, relative_to) }) else { return Vec::new() };
    let n = unsafe { CFArrayGetCount(list.0) };
    let mut out = Vec::with_capacity(n.max(0) as usize);
    for i in 0..n {
        let d = unsafe { CFArrayGetValueAtIndex(list.0, i) };
        let get = |k: CFStringRef| unsafe { CFDictionaryGetValue(d, k) };
        let mut bounds = CGRect::default();
        let b = get(unsafe { kCGWindowBounds });
        if b.is_null() || !unsafe { CGRectMakeWithDictionaryRepresentation(b, &mut bounds) } {
            continue;
        }
        let alpha = {
            let a = get(unsafe { kCGWindowAlpha });
            let mut v = 1.0f64;
            if !a.is_null() {
                unsafe { CFNumberGetValue(a, kCFNumberFloat64Type, &mut v as *mut f64 as *mut c_void) };
            }
            v
        };
        out.push(WindowInfo {
            id: number(get(unsafe { kCGWindowNumber })).unwrap_or(0) as CGWindowID,
            pid: number(get(unsafe { kCGWindowOwnerPID })).unwrap_or(0) as u32,
            owner: if names { string(get(unsafe { kCGWindowOwnerName })).unwrap_or_default() } else { String::new() },
            title: if names { string(get(unsafe { kCGWindowName })).unwrap_or_default() } else { String::new() },
            bounds,
            layer: number(get(unsafe { kCGWindowLayer })).unwrap_or(0),
            alpha,
            sharing: number(get(unsafe { kCGWindowSharingState })).unwrap_or(1),
        });
    }
    out
}

/// The active displays and their bounds (points, global coordinates), the main one first.
pub fn displays() -> Vec<(CGDirectDisplayID, CGRect)> {
    let mut ids = [0u32; 16];
    let mut n = 0u32;
    if unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut n) } != 0 {
        return Vec::new();
    }
    let main = unsafe { CGMainDisplayID() };
    let mut list: Vec<_> = ids[..n as usize].iter().map(|&d| (d, unsafe { CGDisplayBounds(d) })).collect();
    list.sort_by_key(|(d, _)| *d != main);
    list
}
