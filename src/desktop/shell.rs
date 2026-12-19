//! Native menu and single-instance wakeups keep working when a hidden
//! window no longer receives paint events.
use super::{App, Instance};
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
    worker: Option<thread::JoinHandle<()>>,
    #[cfg(target_os = "macos")]
    _reopen: reopen::Registration,
    #[cfg(any(windows, target_os = "macos"))]
    tray: Option<TrayIcon>,
}
impl Drop for Shell {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(join) = self.worker.take() {
            let _ = join.join();
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn tray() -> anyhow::Result<(TrayIcon, [MenuId; 5])> {
    let show = MenuItem::new("打开 Omni Arrow", true, None);
    let home = MenuItem::new("收回键鼠", true, None);
    let revoke = MenuItem::new("停止发送画面", true, None);
    let stop = MenuItem::new("停止共享或断开连接", true, None);
    let quit = MenuItem::new("退出 Omni Arrow", true, None);
    let ids = [
        show.id().clone(),
        home.id().clone(),
        revoke.id().clone(),
        stop.id().clone(),
        quit.id().clone(),
    ];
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
    Ok((builder.build()?, ids))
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
fn restore() {
    use objc2::{MainThreadMarker, rc::autoreleasepool};
    use objc2_app_kit::NSApplication;
    dispatch2::DispatchQueue::main().exec_async(|| {
        autoreleasepool(|_| {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let app = NSApplication::sharedApplication(mtm);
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
        let (tray, ids) = match tray() {
            Ok((t, ids)) => (Some(t), Some(ids)),
            Err(_) => (None, None),
        };
        let (stop, rx) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        #[cfg(target_os = "macos")]
        let registration = reopen::Registration::install(tx.clone(), ctx.clone());
        let worker = thread::spawn(move || {
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                rx.recv_timeout(Duration::from_millis(160))
            {
                let post = |event| {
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
                    while let Ok(event) = TrayIconEvent::receiver().try_recv() {
                        if cfg!(windows)
                            && matches!(
                                event,
                                TrayIconEvent::Click {
                                    button: tray_icon::MouseButton::Left,
                                    button_state: tray_icon::MouseButtonState::Up,
                                    ..
                                }
                            )
                        {
                            post(Event::Show)
                        }
                    }
                    while let Ok(event) = MenuEvent::receiver().try_recv() {
                        if event.id == show {
                            post(Event::Show)
                        } else if event.id == home {
                            let _ = _app.command(crate::app::Command {
                                action: "home".into(),
                                ..Default::default()
                            });
                        } else if event.id == revoke {
                            for peer in _app.previews.all().into_iter().filter(|p| p.session != 0) {
                                peer.allow(crate::preview::Mode::Static)
                            }
                        } else if event.id == stop {
                            _app.stop()
                        } else if event.id == quit {
                            post(Event::Quit)
                        }
                        ctx.request_repaint();
                    }
                }
            }
        });
        Self {
            stop,
            worker: Some(worker),
            #[cfg(target_os = "macos")]
            _reopen: registration,
            #[cfg(any(windows, target_os = "macos"))]
            tray,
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
