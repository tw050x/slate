//! "Check for Updates…" in the slate menu. winit makes the rest of that menu.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSAlert, NSApplication, NSMenuItem};
use objc2_foundation::{NSString, ns_string};

use crate::update::{self, Outcome};

/// Whether a check that was asked for is still going.
static BUSY: AtomicBool = AtomicBool::new(false);

define_class!(
    // SAFETY: NSObject has no requirements for subclasses, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct Target;

    impl Target {
        #[unsafe(method(checkForUpdates:))]
        fn check_for_updates(&self, _sender: Option<&AnyObject>) {
            check();
        }
    }
);

/// Put it below "About slate", once winit has made the menu.
pub fn add_update_check() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let bar = NSApplication::sharedApplication(mtm).mainMenu();
    let Some(menu) = bar.and_then(|bar| bar.itemAtIndex(0)?.submenu()) else {
        return;
    };
    // SAFETY: NSObject's `init` takes nothing and returns the object.
    let target: Retained<Target> = unsafe { msg_send![Target::alloc(mtm), init] };
    // SAFETY: the target has this method, which takes the sender. Items don't keep their target
    // alive, but they do keep what they represent.
    let item = unsafe {
        let item = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            ns_string!("Check for Updates…"),
            Some(sel!(checkForUpdates:)),
            ns_string!(""),
        );
        item.setTarget(Some(&target));
        item.setRepresentedObject(Some(&target));
        item
    };
    menu.insertItem_atIndex(&item, 1);
}

fn check() {
    if BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    thread::spawn(|| {
        let outcome = update::check();
        DispatchQueue::main().exec_async(move || {
            BUSY.store(false, Ordering::Relaxed);
            show(&outcome);
        });
    });
}

/// Say what came of it on the window, without holding up what is running there.
fn show(outcome: &Outcome) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let (title, text) = message(outcome);
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(&title));
    alert.setInformativeText(&NSString::from_str(&text));
    let app = NSApplication::sharedApplication(mtm);
    if let Some(window) = app.mainWindow().or_else(|| app.windows().firstObject())
        // Not when there is an answer there already.
        && window.attachedSheet().is_none()
    {
        alert.beginSheetModalForWindow_completionHandler(&window, None);
    }
}

fn message(outcome: &Outcome) -> (String, String) {
    let this = env!("CARGO_PKG_VERSION");
    match outcome {
        Outcome::Latest => (
            "slate is up to date".into(),
            format!("{this} is the newest version."),
        ),
        Outcome::Ready(new) => (
            format!("slate {new} is ready"),
            format!("You have {this} open. The new one is there the next time you open slate."),
        ),
        Outcome::NotReleased => (
            "This slate doesn’t update itself".into(),
            "Only the released one does.".into(),
        ),
        Outcome::Failed(error) => ("slate could not update".into(), error.clone()),
    }
}
