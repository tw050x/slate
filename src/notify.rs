//! Tells a user who is in another app that a pane needs them or is done: a notification, and how
//! many need them on the Dock icon.

use std::cell::RefCell;
use std::sync::Mutex;

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, define_class, msg_send};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSArray, NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest,
    UNNotificationResponse, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use winit::event_loop::EventLoopProxy;

use crate::layout::PaneId;
use crate::pane::{Happened, PaneEvent};

thread_local! {
    /// The notification centre doesn't keep its delegate alive.
    static DELEGATE: RefCell<Option<Retained<Delegate>>> = const { RefCell::new(None) };
}

struct Ivars {
    proxy: Mutex<EventLoopProxy<PaneEvent>>,
}

define_class!(
    // SAFETY: NSObject has no requirements for subclasses, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn clicked(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            let pane = response.notification().request().identifier().to_string();
            if let (Ok(pane), Ok(proxy)) = (pane.parse(), self.ivars().proxy.lock()) {
                let event = Happened::Called;
                // Only fails once the app is exiting.
                let _ = proxy.send_event(PaneEvent { pane, event });
            }
            done.call(());
        }
    }
);

/// `None` when slate isn't running as an app, such as with `cargo run`. macOS has no notifications
/// for those, and asking for them ends the program.
fn center() -> Option<Retained<UNUserNotificationCenter>> {
    NSBundle::mainBundle().bundleIdentifier()?;
    Some(UNUserNotificationCenter::currentNotificationCenter())
}

/// Listen for clicks on notifications.
pub fn start(proxy: EventLoopProxy<PaneEvent>) {
    let Some(center) = center() else {
        return;
    };
    let proxy = Mutex::new(proxy);
    let delegate = Delegate::alloc().set_ivars(Ivars { proxy });
    // SAFETY: NSObject's `init` takes nothing and returns the object.
    let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
    center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    DELEGATE.set(Some(delegate));
    // Those from before are about panes that are gone.
    center.removeAllDeliveredNotifications();
}

/// Show a notification for a pane, in place of any it already has. macOS asks the user whether
/// slate may, the first time.
pub fn tell(pane: PaneId, title: String, folder: String, text: Option<String>) {
    let Some(center) = center() else {
        return;
    };
    let show = RcBlock::new(move |allowed: Bool, _: *mut NSError| {
        if !allowed.as_bool() {
            return;
        }
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&title));
        // A notification without a body isn't shown.
        match &text {
            Some(text) => {
                content.setSubtitle(&NSString::from_str(&folder));
                content.setBody(&NSString::from_str(text));
            }
            None => content.setBody(&NSString::from_str(&folder)),
        }
        let id = NSString::from_str(&pane.to_string());
        let request =
            UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None);
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, None);
    });
    center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &show);
}

/// Take back the notification of a pane, if it has one.
pub fn forget(pane: PaneId) {
    if let Some(center) = center() {
        let id = NSString::from_str(&pane.to_string());
        center.removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(&[id]));
    }
}

/// How many panes need the user, on the Dock icon.
pub fn badge(count: usize) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let label = (count > 0).then(|| NSString::from_str(&count.to_string()));
    let tile = NSApplication::sharedApplication(mtm).dockTile();
    tile.setBadgeLabel(label.as_deref());
}
