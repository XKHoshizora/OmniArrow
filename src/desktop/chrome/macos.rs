//! Keep AppKit's actual three buttons together, including their hit targets.
//! AppKit lays out the title strip again on resize and on return from a Space.
use super::header_height;
use eframe::egui::Context;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSView, NSWindowButton, NSWindowStyleMask};
use objc2_foundation::NSPoint;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(in crate::desktop) fn align_buttons(ctx: &Context, frame: &eframe::Frame) {
    if MainThreadMarker::new().is_none() || ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
    {
        return;
    }
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    // SAFETY: the borrowed eframe handle supplies its live content view, and
    // this call runs on the AppKit thread. No pointer escapes the frame.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let Some(window) = view.window() else { return };
    if window.styleMask().contains(NSWindowStyleMask::FullScreen) || window.isMiniaturized() {
        return;
    }
    let Some(close) = window.standardWindowButton(NSWindowButton::CloseButton) else {
        return;
    };
    let size = close.bounds().size;
    let center = close.convertPoint_toView(NSPoint::new(size.width * 0.5, size.height * 0.5), None);
    let desired = header_height(ctx.content_rect().height()) * ctx.zoom_factor() * 0.5;
    let dy = window.frame().size.height - f64::from(desired) - center.y;
    if !(0.25..=40.).contains(&dy.abs()) {
        return;
    }
    // SAFETY: the window owns these attached ancestors throughout this
    // synchronous main-thread call. Leave an unfamiliar view hierarchy alone.
    let Some(strip) = (unsafe { close.superview() }) else {
        return;
    };
    let Some(group) = (unsafe { strip.superview() }) else {
        return;
    };
    let Some(parent) = (unsafe { group.superview() }) else {
        return;
    };
    let mut bounds = group.frame();
    if !(size.height..=48.).contains(&bounds.size.height)
        || view.isDescendantOf(&group)
        || ![
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ]
        .iter()
        .all(|&kind| {
            window
                .standardWindowButton(kind)
                .is_some_and(|b| b.isDescendantOf(&group))
        })
    {
        return;
    }
    // Translate the existing strip without enlarging its hit area over the
    // app's header controls. Window coordinates point up, flipped views down.
    bounds.origin.y += if parent.isFlipped() { -dy } else { dy };
    group.setFrameOrigin(bounds.origin);
}
