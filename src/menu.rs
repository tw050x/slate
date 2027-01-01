//! "Check for Updates…" in the slate menu, and what it has to say. winit makes the rest of that
//! menu.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSApplication, NSMenuItem,
    NSModalResponse,
};
use objc2_foundation::{NSString, ns_string};
use winit::event_loop::EventLoopProxy;

use crate::pane::{Happened, PaneEvent};
use crate::update::{Outcome, Step};

define_class!(
    // SAFETY: NSObject has no requirements for subclasses, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = EventLoopProxy<PaneEvent>]
    struct Target;

    impl Target {
        #[unsafe(method(checkForUpdates:))]
        fn check_for_updates(&self, _sender: Option<&AnyObject>) {
            send(self.ivars(), Step::Asked);
        }
    }
);

fn send(proxy: &EventLoopProxy<PaneEvent>, step: Step) {
    // Only fails once the app is exiting.
    let _ = proxy.send_event(PaneEvent {
        pane: 0,
        event: Happened::Updating(step),
    });
}

/// Put it below "About slate", once winit has made the menu.
pub fn add_update_check(proxy: EventLoopProxy<PaneEvent>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let bar = NSApplication::sharedApplication(mtm).mainMenu();
    let Some(menu) = bar.and_then(|bar| bar.itemAtIndex(0)?.submenu()) else {
        return;
    };
    let target = Target::alloc(mtm).set_ivars(proxy);
    // SAFETY: NSObject's `init` takes nothing and returns the object.
    let target: Retained<Target> = unsafe { msg_send![super(target), init] };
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

/// Say what came of a check on the window, without holding up what is running there. `running` is
/// how many panes a restart would stop something in.
pub fn show(outcome: &Outcome, running: usize, proxy: EventLoopProxy<PaneEvent>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let window = app.mainWindow().or_else(|| app.windows().firstObject());
    // Not when there is an answer there already.
    let Some(window) = window.filter(|window| window.attachedSheet().is_none()) else {
        return;
    };
    let (title, text) = message(outcome, running);
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(&title));
    alert.setInformativeText(&NSString::from_str(&text));
    if !matches!(outcome, Outcome::Ready(_)) {
        alert.beginSheetModalForWindow_completionHandler(&window, None);
        return;
    }
    // Return presses the first, which shouldn't stop anything.
    let (buttons, restart) = if running == 0 {
        (["Restart", "Later"], NSAlertFirstButtonReturn)
    } else {
        (["Later", "Restart"], NSAlertSecondButtonReturn)
    };
    for button in buttons {
        alert.addButtonWithTitle(&NSString::from_str(button));
    }
    let answered = RcBlock::new(move |answer: NSModalResponse| {
        if answer == restart {
            send(&proxy, Step::Restart);
        }
    });
    alert.beginSheetModalForWindow_completionHandler(&window, Some(&answered));
}

/// Quit as cmd+Q does. Closing the window instead crashes macOS when a sheet was only just on it.
/// Not at once, as winit can't have that while it handles an event.
pub fn quit() {
    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        let nothing: Option<&AnyObject> = None;
        // SAFETY: the app has this method, which takes the sender, and that can be nothing.
        let () = unsafe {
            msg_send![&app, performSelector: sel!(terminate:), withObject: nothing, afterDelay: 0.0f64]
        };
    }
}

fn message(outcome: &Outcome, running: usize) -> (String, String) {
    let this = env!("CARGO_PKG_VERSION");
    match outcome {
        Outcome::Latest => (
            "slate is up to date".into(),
            format!("{this} is the newest version."),
        ),
        Outcome::Ready(new) => (
            format!("slate {new} is ready"),
            match running {
                0 => format!("You have {this} open. Restarting closes every column."),
                1 => "Restarting stops what is running in 1 column.".into(),
                _ => format!("Restarting stops what is running in {running} columns."),
            },
        ),
        Outcome::NotReleased => (
            "This slate doesn’t update itself".into(),
            "Only the released one does.".into(),
        ),
        Outcome::Failed(error) => ("slate could not update".into(), error.clone()),
    }
}
