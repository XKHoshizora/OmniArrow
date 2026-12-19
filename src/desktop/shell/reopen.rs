//! Finder sends an Apple event to the running app. There is no second
//! process to create the normal single-instance marker in this case.
use super::Event;
use eframe::egui::Context;
use objc2::{
    DeclaredClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, sel,
};
use objc2_app_kit::{NSApplication, NSWindowCollectionBehavior as Behavior};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSObject};
use std::sync::mpsc::Sender;

const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const REOPEN_APPLICATION: u32 = u32::from_be_bytes(*b"rapp");

struct State {
    sender: Sender<Event>,
    ctx: Context,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OmniArrowReopenHandler"]
    #[ivars = State]
    struct Handler;

    impl Handler {
        #[unsafe(method(omniReopen:withReplyEvent:))]
        fn reopen(&self, _event:Option<&NSAppleEventDescriptor>, _reply:Option<&NSAppleEventDescriptor>) {
            if self.ivars().sender.send(Event::Show).is_ok() {
                super::restore();
                self.ivars().ctx.request_repaint();
            }
        }
    }
);

pub(super) struct Registration {
    _handler: Retained<Handler>,
}
impl Registration {
    pub(super) fn install(sender: Sender<Event>, ctx: Context) -> Self {
        let mtm = MainThreadMarker::new().expect("AppKit main thread");
        // Restrict this to the dashboard. A menu bar item can create its
        // own auxiliary window, which must never own a full-screen Space.
        let windows = NSApplication::sharedApplication(mtm).windows();
        for index in 0..windows.count() {
            let window = windows.objectAtIndex(index);
            if window.title().to_string() == "Omni Arrow" {
                let mut flags = window.collectionBehavior();
                flags.remove(Behavior::FullScreenAuxiliary | Behavior::FullScreenNone);
                flags.insert(Behavior::FullScreenPrimary);
                window.setCollectionBehavior(flags);
                break;
            }
        }
        let handler = mtm.alloc::<Handler>().set_ivars(State { sender, ctx });
        // SAFETY: NSObject's designated initializer and the two-argument
        // selector declared above. Registration owns the target until removal.
        let handler: Retained<Handler> = unsafe { msg_send![super(handler), init] };
        unsafe {
            NSAppleEventManager::sharedAppleEventManager()
                .setEventHandler_andSelector_forEventClass_andEventID(
                    &handler,
                    sel!(omniReopen:withReplyEvent:),
                    CORE_EVENT_CLASS,
                    REOPEN_APPLICATION,
                );
        }
        Self { _handler: handler }
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        NSAppleEventManager::sharedAppleEventManager()
            .removeEventHandlerForEventClass_andEventID(CORE_EVENT_CLASS, REOPEN_APPLICATION);
    }
}
