//! eframe requests Poll until the following redraw. Win32 does not deliver
//! WM_PAINT for a window hidden in the tray. Return to an event-driven wait
//! in that case. The tray and instance worker can still wake the main thread.
use eframe::{AppCreator, EframeWinitApplication, NativeOptions, UserEvent};
use std::{cell::Cell, rc::Rc};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::WindowId,
};

pub(super) fn run(
    options: NativeOptions,
    create: AppCreator<'_>,
    hidden: Rc<Cell<bool>>,
) -> eframe::Result<()> {
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let inner = eframe::create_native("Omni Arrow", options, create, &event_loop);
    event_loop.run_app(&mut DesktopLoop { inner, hidden })?;
    Ok(())
}

struct DesktopLoop<'a> {
    inner: EframeWinitApplication<'a>,
    hidden: Rc<Cell<bool>>,
}

impl ApplicationHandler<UserEvent> for DesktopLoop<'_> {
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.inner.about_to_wait(el);
        if self.hidden.get() && el.control_flow() == ControlFlow::Poll {
            el.set_control_flow(ControlFlow::Wait);
        }
    }
    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.inner.resumed(el);
    }
    fn suspended(&mut self, el: &ActiveEventLoop) {
        self.inner.suspended(el);
    }
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        self.inner.window_event(el, id, event);
    }
    fn user_event(&mut self, el: &ActiveEventLoop, event: UserEvent) {
        self.inner.user_event(el, event);
    }
    fn new_events(&mut self, el: &ActiveEventLoop, cause: StartCause) {
        self.inner.new_events(el, cause);
    }
    fn device_event(&mut self, el: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.inner.device_event(el, id, event);
    }
    fn exiting(&mut self, el: &ActiveEventLoop) {
        self.inner.exiting(el);
    }
    fn memory_warning(&mut self, el: &ActiveEventLoop) {
        self.inner.memory_warning(el);
    }
}
