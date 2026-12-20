use super::*;
use block2::RcBlock;
use objc2::encode::{Encode, Encoding, RefEncode};
use objc2::{
    MainThreadMarker, class, msg_send,
    rc::{Allocated, Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_app_kit::{NSRunningApplication, NSScreen, NSWorkspace};
use objc2_foundation::NSSize;
use objc2_foundation::{NSString, NSURL};
use std::path::Path;
use std::{
    ffi::{c_char, c_void},
    ptr::null,
    sync::{Once, mpsc::sync_channel},
};

type Ref = *const c_void;
#[repr(C)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGDisplayIsAsleep(id: u32) -> u32;
    fn CGSessionCopyCurrentDictionary() -> Ref;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGDisplayCreateImage(id: u32) -> Ref;
    fn CGColorSpaceCreateDeviceRGB() -> Ref;
    fn CGBitmapContextCreate(
        data: *mut c_void,
        w: usize,
        h: usize,
        bits: usize,
        row: usize,
        space: Ref,
        info: u32,
    ) -> Ref;
    fn CGContextDrawImage(ctx: Ref, r: Rect, image: Ref);
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDictionaryGetValue(dict: Ref, key: Ref) -> Ref;
    fn CFRelease(v: Ref);
    static kCFBooleanTrue: Ref;
}
#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    fn CGImageSourceCreateWithURL(url: Ref, options: Ref) -> Ref;
    fn CGImageSourceCreateThumbnailAtIndex(source: Ref, index: usize, options: Ref) -> Ref;
    static kCGImageSourceCreateThumbnailFromImageAlways: Ref;
    static kCGImageSourceThumbnailMaxPixelSize: Ref;
    static kCGImageSourceCreateThumbnailWithTransform: Ref;
}
unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlopen(name: *const c_char, option: i32) -> *mut c_void;
}

pub(super) fn unlocked() -> bool {
    autoreleasepool(|_| unsafe {
        if CGDisplayIsAsleep(CGMainDisplayID()) != 0 {
            return false;
        }
        let dict = CGSessionCopyCurrentDictionary();
        if dict.is_null() {
            return false;
        }
        let flag = |key: &str| {
            let s = NSString::from_str(key);
            CFDictionaryGetValue(dict, Retained::as_ptr(&s).cast()) == kCFBooleanTrue
        };
        let ok = flag("kCGSSessionOnConsoleKey") && !flag("CGSSessionScreenIsLocked");
        CFRelease(dict);
        ok
    })
}

fn rgba(image: Ref) -> Option<Vec<u8>> {
    if image.is_null() {
        return None;
    }
    let mut buf = vec![0u8; 4 * W * H];
    unsafe {
        let space = CGColorSpaceCreateDeviceRGB();
        if space.is_null() {
            return None;
        }
        // Premultiplied RGBA in byte order, one device pixel per preview pixel.
        let ctx = CGBitmapContextCreate(buf.as_mut_ptr().cast(), W, H, 8, W * 4, space, 1);
        CFRelease(space);
        if ctx.is_null() {
            return None;
        }
        CGContextDrawImage(
            ctx,
            Rect {
                x: 0.,
                y: 0.,
                w: W as f64,
                h: H as f64,
            },
            image,
        );
        CFRelease(ctx);
    }
    Some(buf)
}

fn convert(image: Ref) -> Option<Frame> {
    let buf = rgba(image)?;
    Some(pack(|x, y| {
        let i = 4 * (y * W + x);
        [buf[i], buf[i + 1], buf[i + 2]]
    }))
}

// CoreMedia CMTime is passed by value on both supported Mac architectures.
#[derive(Clone, Copy)]
#[repr(C)]
struct MediaTime {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}
unsafe impl Encode for MediaTime {
    const ENCODING: Encoding = Encoding::Struct(
        "?",
        &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING],
    );
}
unsafe impl RefEncode for MediaTime {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

// AVAssetImageGenerator returns CGImageRef. A void pointer has the same
// ABI but a different Objective-C type encoding and fails objc2 validation.
#[repr(C)]
struct OpaqueCGImage {
    _private: [u8; 0],
}
// SAFETY: this type is only used behind an opaque CGImage pointer.
unsafe impl RefEncode for OpaqueCGImage {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGImage", &[]));
}

fn movie_poster(path: &Path) -> Option<Frame> {
    // Load only on demand. Reject external references, even from a local movie.
    static LOAD: Once = Once::new();
    LOAD.call_once(|| unsafe {
        dlopen(
            c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation".as_ptr(),
            1,
        );
    });
    let asset_class = AnyClass::get(c"AVURLAsset")?;
    let generator_class = AnyClass::get(c"AVAssetImageGenerator")?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
    unsafe {
        let key = dlsym(
            (-2isize) as *mut c_void,
            c"AVURLAssetReferenceRestrictionsKey".as_ptr(),
        )
        .cast::<*const NSString>();
        let key = (*key.as_ref()?).as_ref()?;
        let forbid_all: Retained<AnyObject> =
            msg_send![class!(NSNumber), numberWithUnsignedInteger:0xffffusize];
        let options: Retained<AnyObject> =
            msg_send![class!(NSDictionary), dictionaryWithObject:&*forbid_all, forKey:key];
        let asset: Option<Retained<AnyObject>> =
            msg_send![asset_class, URLAssetWithURL:&*url, options:&*options];
        let asset = asset?;
        let generator: Option<Retained<AnyObject>> =
            msg_send![generator_class, assetImageGeneratorWithAsset:&*asset];
        let generator = generator?;
        let _: () = msg_send![&*generator, setAppliesPreferredTrackTransform:Bool::YES];
        let _: () = msg_send![&*generator, setMaximumSize:NSSize::new(384.,216.)];
        // Skip a common black opening fade. Short movies may have no second frame.
        let tolerance = MediaTime {
            value: 1,
            timescale: 4,
            flags: 1,
            epoch: 0,
        };
        let _: () = msg_send![&*generator, setRequestedTimeToleranceBefore:tolerance];
        let _: () = msg_send![&*generator, setRequestedTimeToleranceAfter:tolerance];
        let mut best = None;
        for seconds in [3, 1, 0] {
            if seconds == 0 && best.is_some() {
                break;
            }
            let time = MediaTime {
                value: seconds,
                timescale: 1,
                flags: 1,
                epoch: 0,
            };
            let image: *mut OpaqueCGImage = msg_send![&*generator, copyCGImageAtTime:time, actualTime:std::ptr::null_mut::<MediaTime>(), error:std::ptr::null_mut::<*mut AnyObject>()];
            if image.is_null() {
                continue;
            }
            let candidate = rgba(image.cast()).and_then(dynamic_wallpaper::Poster::sample);
            CFRelease(image.cast());
            if let Some(candidate) = candidate {
                if candidate.clear_enough() {
                    return Some(candidate.into_frame());
                }
                if best.as_ref().is_none_or(|old| candidate.prefer(old)) {
                    best = Some(candidate);
                }
            }
        }
        best.map(dynamic_wallpaper::Poster::into_frame)
    }
}

fn desktop_path() -> Option<String> {
    let (tx, rx) = sync_channel(1);
    dispatch2::DispatchQueue::main().exec_async(move || {
        let path = MainThreadMarker::new()
            .and_then(NSScreen::mainScreen)
            .and_then(|screen| NSWorkspace::sharedWorkspace().desktopImageURLForScreen(&screen))
            .filter(|url| url.isFileURL())
            .and_then(|url| url.path())
            .map(|p| p.to_string());
        let _ = tx.send(path);
    });
    rx.recv_timeout(Duration::from_secs(2)).ok()?
}

static VIDEO_POSTER: AtomicBool = AtomicBool::new(false);
static ACCESS: Mutex<wall_access::Gate> = Mutex::new(wall_access::Gate::new());

pub(crate) fn wall_stage() -> Option<wall_access::Stage> {
    ACCESS.lock().stage()
}
pub(crate) fn wall_can_prompt() -> bool {
    // Other apps' containers can be denied without a system prompt.
    // Do not hide the normal request for Documents, Desktop or Downloads.
    !objc2::available!(macos = 27.0) || !ACCESS.lock().container
}

pub(crate) fn request_wallpaper() {
    ACCESS.lock().request();
}
pub(crate) fn cancel_wallpaper_request() {
    ACCESS.lock().cancel();
}
pub(super) fn using_cover() -> bool {
    VIDEO_POSTER.load(Ordering::Relaxed)
}

fn background() -> Option<Frame> {
    VIDEO_POSTER.store(false, Ordering::Relaxed);
    let path = desktop_path()?;
    let home = std::env::home_dir()?;
    let poster = Path::new(&path);
    let mut read = ACCESS.lock().begin(&home, poster)?;
    // macOS 27 can refuse container access without a prompt. The gate
    // runs before any metadata lookup and stops polling a denied source.
    let result = read_wallpaper(&home, poster, &path, &mut read.blocked);
    use wall_access::Stage;
    let status = match &result {
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Stage::Denied,
        Ok(Some(_)) => Stage::Allowed,
        _ => Stage::NoCover,
    };
    ACCESS.lock().finish(read, status);
    let frame = result.ok()??;
    (desktop_path()? == path).then_some(frame)
}

fn read_wallpaper(
    home: &Path,
    poster: &Path,
    path: &str,
    blocked: &mut dynamic_wallpaper::Blocked,
) -> std::io::Result<Option<Frame>> {
    if dynamic_wallpaper::managed(home, poster) {
        let bundle = NSString::from_str(dynamic_wallpaper::BUNDLE);
        let running =
            !NSRunningApplication::runningApplicationsWithBundleIdentifier(&bundle).is_empty();
        let (frame, from_movie) = dynamic_wallpaper::read_pair(
            home,
            poster,
            running,
            blocked,
            || still(path),
            movie_poster,
        )?;
        VIDEO_POSTER.store(from_movie, Ordering::Relaxed);
        return Ok(frame);
    }
    if !poster.metadata()?.is_file() {
        return Ok(None);
    }
    std::fs::File::open(poster)?;
    Ok(still(path))
}

// Selected through NSOpenPanel. Never infer a sibling from a manually
// chosen file. Only the downsampled result reaches the approval screen.
pub(crate) fn selected_cover(path: &Path) -> Option<Frame> {
    autoreleasepool(|_| {
        if !path.is_absolute() {
            return None;
        }
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() == 0 {
            return None;
        }
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "mp4" | "mov" | "m4v" if meta.len() <= 1024 * 1024 * 1024 => movie_poster(path),
            "jpg" | "jpeg" | "png" | "heic" | "heif" | "tiff" | "tif" | "bmp" => {
                still(path.to_str()?)
            }
            _ => None,
        }
    })
}

#[test]
fn selected_movie_decodes_an_actual_cgimage() {
    // Four synthetic 64x36 blue frames, no audio or user media. Exercise
    // objc2's runtime signature check as well as the AVFoundation call.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.MP4");
    std::fs::write(&file, include_bytes!("tests/blue.mp4")).unwrap();
    let thumb = selected_cover(&file).expect("synthetic MP4");
    let rgb = thumb.rgb();
    assert_eq!(rgb.len(), W * H * 3);
    let [r, g, b] = rgb.as_chunks::<3>().0[W * H / 2 + W / 2];
    assert!(b > 150 && g < 140 && r < 110);
    let link = dir.path().join("alias.mp4");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    assert!(selected_cover(&link).is_none());
    std::fs::write(&file, b"").unwrap();
    assert!(selected_cover(&file).is_none());
}

fn still(path: &str) -> Option<Frame> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 40 * 1024 * 1024 {
        return None;
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    unsafe {
        let source = CGImageSourceCreateWithURL(Retained::as_ptr(&url).cast(), null());
        if source.is_null() {
            return None;
        }
        // Downsample at the decoder, including EXIF orientation. Avoid a
        // full-resolution RGBA allocation for a 192 x 108 thumbnail.
        let options: Retained<AnyObject> = msg_send![class!(NSMutableDictionary), dictionary];
        let size: Retained<AnyObject> =
            msg_send![class!(NSNumber), numberWithUnsignedInteger:W * 2];
        // These ImageIO keys and the Core Foundation boolean are toll-free
        // bridged to immutable NSString and NSNumber objects.
        let yes = &*kCFBooleanTrue.cast::<AnyObject>();
        let _: () = msg_send![&*options, setObject:yes, forKey:&*kCGImageSourceCreateThumbnailFromImageAlways.cast::<NSString>()];
        let _: () = msg_send![&*options, setObject:yes, forKey:&*kCGImageSourceCreateThumbnailWithTransform.cast::<NSString>()];
        let _: () = msg_send![&*options, setObject:&*size, forKey:&*kCGImageSourceThumbnailMaxPixelSize.cast::<NSString>()];
        let image =
            CGImageSourceCreateThumbnailAtIndex(source, 0, Retained::as_ptr(&options).cast());
        CFRelease(source);
        let result = convert(image);
        if !image.is_null() {
            CFRelease(image)
        }
        result
    }
}

pub(super) fn recording_allowed() -> bool {
    // SAFETY: preflight only, no permission prompt or capture.
    unsafe { CGPreflightScreenCaptureAccess() }
}

fn screen() -> Option<Frame> {
    if !recording_allowed() {
        return None;
    }
    static LOAD: Once = Once::new();
    LOAD.call_once(|| unsafe {
        dlopen(
            c"/System/Library/Frameworks/ScreenCaptureKit.framework/ScreenCaptureKit".as_ptr(),
            1,
        );
    });
    let id = unsafe { CGMainDisplayID() };
    // Load dynamically to keep the app launchable on macOS 12 and 13.
    let Some(manager) = AnyClass::get(c"SCScreenshotManager") else {
        unsafe {
            let image = CGDisplayCreateImage(id);
            let result = convert(image);
            if !image.is_null() {
                CFRelease(image)
            }
            return result;
        }
    };
    let content = AnyClass::get(c"SCShareableContent")?;
    let filter = AnyClass::get(c"SCContentFilter")?;
    let settings = AnyClass::get(c"SCStreamConfiguration")?;
    let (tx, rx) = sync_channel(1);
    let done = RcBlock::new(move |image: Ref, error: *mut AnyObject| {
        let _ = tx.try_send(if error.is_null() {
            convert(image)
        } else {
            None
        });
    });
    let list = RcBlock::new(
        move |available: *mut AnyObject, error: *mut AnyObject| unsafe {
            if !error.is_null() || available.is_null() {
                return;
            }
            let displays: Retained<AnyObject> = msg_send![available, displays];
            let count: usize = msg_send![&*displays, count];
            for i in 0..count {
                let display: Retained<AnyObject> = msg_send![&*displays,objectAtIndex:i];
                let candidate: u32 = msg_send![&*display, displayID];
                if candidate != id {
                    continue;
                }
                let empty: Retained<AnyObject> = msg_send![class!(NSArray), array];
                let alloc: Allocated<AnyObject> = msg_send![filter, alloc];
                let scope: Retained<AnyObject> =
                    msg_send![alloc,initWithDisplay:&*display,excludingWindows:&*empty];
                let config: Retained<AnyObject> = msg_send![settings, new];
                let _: () = msg_send![&*config,setWidth:W];
                let _: () = msg_send![&*config,setHeight:H];
                let _: () = msg_send![&*config,setShowsCursor:Bool::NO];
                let _: () = msg_send![manager,captureImageWithFilter:&*scope,configuration:&*config,completionHandler:&*done];
                break;
            }
        },
    );
    unsafe {
        let _: () = msg_send![content,getShareableContentExcludingDesktopWindows:Bool::NO,onScreenWindowsOnly:Bool::YES,completionHandler:&*list];
    }
    rx.recv_timeout(Duration::from_secs(2)).ok()?
}

pub(super) fn capture(mode: Mode) -> Option<Frame> {
    autoreleasepool(|_| match mode {
        Mode::Wallpaper => background(),
        Mode::Live => screen(),
        Mode::Static => None,
    })
}
