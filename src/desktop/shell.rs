//! Native menu and single-instance wakeups keep working when a hidden
//! window no longer receives paint events.
use super::{App, Instance};
#[cfg(windows)]
mod popup;
#[cfg(target_os = "macos")]
mod reopen;
use std::{
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};
#[cfg(any(windows, target_os = "macos"))]
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
};

pub(super) enum Event {
    Show,
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    Quit,
}
pub(super) struct Shell {
    stop: mpsc::Sender<()>,
    #[cfg(windows)]
    popup: Arc<popup::Popup>,
    worker: Option<thread::JoinHandle<()>>,
    #[cfg(target_os = "macos")]
    _reopen: reopen::Registration,
    #[cfg(any(windows, target_os = "macos"))]
    tray: Option<TrayIcon>,
    #[cfg(any(windows, target_os = "macos"))]
    items: Option<[MenuItem; 5]>,
}
impl Drop for Shell {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        #[cfg(windows)]
        self.popup.close();
        if let Some(join) = self.worker.take() {
            let _ = join.join();
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn tray() -> anyhow::Result<(TrayIcon, [MenuItem; 5])> {
    let show = MenuItem::new(tr!(show_app), true, None);
    let home = MenuItem::new(tr!(return_home), true, None);
    let revoke = MenuItem::new(tr!(end_preview), true, None);
    let stop = MenuItem::new(tr!(end_session), true, None);
    let quit = MenuItem::new(tr!(quit_app), true, None);
    let menu = Menu::with_items(&[
        &show,
        &home,
        &revoke,
        &stop,
        &PredefinedMenuItem::separator(),
        &quit,
    ])?;
    let builder = TrayIconBuilder::new()
        .with_tooltip("Omni Arrow")
        .with_menu(Box::new(menu));
    #[cfg(windows)]
    let builder = builder
        .with_menu_on_left_click(false)
        .with_menu_on_right_click(false)
        .with_icon(Icon::from_rgba(
            include_bytes!("../../web/dist-native/tray.rgba").to_vec(),
            32,
            32,
        )?);
    #[cfg(target_os = "macos")]
    let builder = builder
        .with_menu_on_left_click(true)
        .with_icon_templated(Icon::from_rgba(
            include_bytes!("../../web/dist-native/status.rgba").to_vec(),
            36,
            36,
        )?);
    Ok((builder.build()?, [show, home, revoke, stop, quit]))
}

#[cfg(windows)]
fn restore(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    // SAFETY: handle for our eframe window. Never wait here for its UI thread.
    unsafe {
        let h = hwnd as windows_sys::Win32::Foundation::HWND;
        if IsWindow(h) != 0 {
            if IsIconic(h) != 0 {
                ShowWindowAsync(h, SW_RESTORE);
            } else {
                ShowWindowAsync(h, SW_SHOW);
            }
            SetForegroundWindow(h);
        }
    }
}
#[cfg(target_os = "macos")]
pub(super) fn terminate(app: Arc<App>) {
    dispatch2::DispatchQueue::main().exec_async(move || {
        app.stop();
        let mtm = objc2::MainThreadMarker::new().expect("AppKit main queue");
        objc2_app_kit::NSApplication::sharedApplication(mtm).terminate(None);
    });
}

#[cfg(target_os = "macos")]
fn restore() {
    use objc2::{MainThreadMarker, rc::autoreleasepool};
    use objc2_app_kit::NSApplication;
    dispatch2::DispatchQueue::main().exec_async(|| {
        autoreleasepool(|_| {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let app = NSApplication::sharedApplication(mtm);
            let regular = objc2_app_kit::NSApplicationActivationPolicy::Regular;
            if app.activationPolicy() != regular {
                // Finder, the status item and a second launch all use this
                // path. Restore the Dock before making the window key.
                let _ = app.setActivationPolicy(regular);
            }
            let windows = app.windows();
            for i in 0..windows.count() {
                let w = windows.objectAtIndex(i);
                if w.title().to_string() == "Omni Arrow" {
                    if app.isHidden() {
                        app.unhide(None);
                    }
                    if w.isMiniaturized() {
                        w.deminiaturize(None);
                    }
                    w.makeKeyAndOrderFront(None);
                    #[allow(deprecated)]
                    app.activateIgnoringOtherApps(true);
                    break;
                }
            }
        })
    });
}

impl Shell {
    #[cfg(all(target_os = "macos", not(test)))]
    pub(super) fn enter_background(&self) -> bool {
        use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return false;
        };
        if !self
            .tray
            .as_ref()
            .and_then(TrayIcon::ns_status_item)
            .is_some_and(|item| item.isVisible())
        {
            return false;
        }
        let app = NSApplication::sharedApplication(mtm);
        let policy = NSApplicationActivationPolicy::Accessory;
        app.activationPolicy() == policy || app.setActivationPolicy(policy)
    }

    pub(super) fn refresh_language(&self) {
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(items) = &self.items {
            for (item, label) in items.iter().zip([
                tr!(show_app),
                tr!(return_home),
                tr!(end_preview),
                tr!(end_session),
                tr!(quit_app),
            ]) {
                item.set_text(label);
            }
        }
    }
    pub(super) fn has_tray(&self) -> bool {
        #[cfg(any(windows, target_os = "macos"))]
        return self.tray.is_some();
        #[cfg(target_os = "linux")]
        false
    }
    pub(super) fn start(
        cc: &eframe::CreationContext<'_>,
        owner: Instance,
        tx: mpsc::Sender<Event>,
        _app: Arc<App>,
    ) -> Self {
        #[cfg(windows)]
        let hwnd = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            cc.window_handle()
                .ok()
                .and_then(|h| match h.as_raw() {
                    RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
                    _ => None,
                })
                .unwrap_or(0)
        };
        #[cfg(windows)]
        if hwnd != 0 {
            super::chrome::install(hwnd, cc.egui_ctx.clone());
        }
        #[cfg(any(windows, target_os = "macos"))]
        let (tray, items) = match tray() {
            Ok((t, ids)) => (Some(t), Some(ids)),
            Err(_) => (None, None),
        };
        #[cfg(any(windows, target_os = "macos"))]
        let ids: Option<[MenuId; 5]> = items
            .as_ref()
            .map(|list| std::array::from_fn(|i| list[i].id().clone()));
        let (stop, rx) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        #[cfg(target_os = "macos")]
        let registration = reopen::Registration::install(tx.clone(), ctx.clone());
        #[cfg(windows)]
        let popup = Arc::new(popup::Popup::default());
        #[cfg(windows)]
        let menu = popup.clone();
        let worker = thread::spawn(move || {
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                rx.recv_timeout(Duration::from_millis(160))
            {
                let post = |event| {
                    #[cfg(target_os = "macos")]
                    if matches!(event, Event::Quit) {
                        // A hidden window may no longer receive frames.
                        // Quit directly, without showing it or the Dock.
                        terminate(_app.clone());
                        return;
                    }
                    let _ = tx.send(event);
                    #[cfg(windows)]
                    restore(hwnd);
                    #[cfg(target_os = "macos")]
                    restore();
                    ctx.request_repaint();
                };
                if owner.take_request() {
                    post(Event::Show)
                }
                #[cfg(any(windows, target_os = "macos"))]
                if let Some([show, home, revoke, stop, quit]) = &ids {
                    let perform = |index: usize| {
                        match index {
                            0 => post(Event::Show),
                            1 => {
                                let _ = _app.command(crate::app::Command {
                                    action: "home".into(),
                                    ..Default::default()
                                });
                            }
                            2 => _app.revoke_views(),
                            3 => {
                                let _ = _app.stop_by_user();
                            }
                            4 => post(Event::Quit),
                            _ => return,
                        }
                        ctx.request_repaint();
                    };
                    while let Ok(event) = TrayIconEvent::receiver().try_recv() {
                        #[cfg(windows)]
                        if let TrayIconEvent::Click {
                            position,
                            button,
                            button_state: tray_icon::MouseButtonState::Up,
                            ..
                        } = event
                        {
                            match button {
                                tray_icon::MouseButton::Left => perform(0),
                                tray_icon::MouseButton::Right => {
                                    let dark = ctx.style().visuals.dark_mode;
                                    if let Some(index) =
                                        menu.show(position.x as i32, position.y as i32, dark)
                                    {
                                        perform(index);
                                    }
                                }
                                _ => {}
                            }
                        }
                        #[cfg(target_os = "macos")]
                        let _ = event;
                    }
                    while let Ok(event) = MenuEvent::receiver().try_recv() {
                        if let Some(index) = [show, home, revoke, stop, quit]
                            .iter()
                            .position(|id| event.id == **id)
                        {
                            perform(index);
                        }
                    }
                }
            }
        });
        Self {
            stop,
            worker: Some(worker),
            #[cfg(windows)]
            popup,
            #[cfg(target_os = "macos")]
            _reopen: registration,
            #[cfg(any(windows, target_os = "macos"))]
            tray,
            #[cfg(any(windows, target_os = "macos"))]
            items,
        }
    }
}

#[cfg(windows)]
pub fn alert(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    // SAFETY: both strings remain valid for the call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            windows_sys::core::w!("Omni Arrow"),
            MB_OK | MB_ICONERROR,
        );
    }
}
#[cfg(target_os = "macos")]
pub fn alert(text: &str) {
    use objc2_app_kit::{NSAlert, NSApplication};
    use objc2_foundation::NSString;
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        let _app = NSApplication::sharedApplication(mtm);
        let dialog = NSAlert::new(mtm);
        dialog.setMessageText(&NSString::from_str("Omni Arrow"));
        dialog.setInformativeText(&NSString::from_str(text));
        dialog.runModal();
    }
}
