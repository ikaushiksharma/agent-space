//! Silent Mac notifications for raised hands. Clicking one opens its session.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use agent_engine::protocol::Status;
use tauri::{AppHandle, Emitter, Manager};

/// One alert per request, however often its session changes.
#[derive(Default)]
pub struct Alerts {
    shown: Mutex<HashSet<(String, u64)>>,
    hides_text: AtomicBool,
}

impl Alerts {
    /// Alerts for new requests and takes back alerts for answered ones.
    /// `quiet` only remembers them, for requests that were already open when the app started.
    pub fn update(&self, session: &str, status: &Status, quiet: bool) {
        let mut shown = self.shown.lock().unwrap();
        let open: HashSet<u64> = status.requests.iter().map(|request| request.id).collect();
        let answered: Vec<_> = shown.extract_if(|(owner, id)| owner == session && !open.contains(id)).collect();
        if !answered.is_empty() {
            center::remove(answered.iter().map(|(session, id)| identifier(session, *id)));
        }
        for request in &status.requests {
            if shown.insert((session.to_owned(), request.id)) && !quiet {
                let anyone = "An agent needs you";
                let (title, subtitle, body) = match self.hides_text() {
                    true => (anyone, "", ""),
                    false => (status.name.as_deref().unwrap_or(anyone), &*request.summary, &*request.detail),
                };
                center::add(&identifier(session, request.id), title, subtitle, body);
            }
        }
    }

    pub fn hides_text(&self) -> bool {
        self.hides_text.load(Ordering::Relaxed)
    }

    pub fn hide_text(&self, hidden: bool) {
        self.hides_text.store(hidden, Ordering::Relaxed);
        if hidden {
            // Those in Notification Center still show what they were about.
            center::clear();
        }
    }

    pub fn ended(&self, session: &str) {
        self.update(session, &Status::default(), true);
    }
}

pub fn start(app: &AppHandle) {
    center::start(app.clone());
}

pub fn clear() {
    center::clear();
}

pub fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn identifier(session: &str, request: u64) -> String {
    format!("{session}/{request}")
}

fn clicked(app: &AppHandle, identifier: &str) {
    match identifier.split_once('/') {
        Some((session, _)) => open(app, session),
        None => show_window(app),
    }
}

/// Shows a session in the window.
pub fn open(app: &AppHandle, session: &str) {
    show_window(app);
    let _ = app.emit("open-session", session);
}

#[cfg(target_os = "macos")]
mod center {
    use block2::{DynBlock, RcBlock};
    use objc2::rc::Retained;
    use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{AnyThread, DefinedClass, define_class, msg_send};
    use objc2_foundation::{NSArray, NSBundle, NSError, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest, UNNotificationResponse,
        UNUserNotificationCenter, UNUserNotificationCenterDelegate,
    };
    use tauri::AppHandle;

    define_class!(
        #[unsafe(super(NSObject))]
        #[ivars = AppHandle]
        struct Clicks;

        unsafe impl NSObjectProtocol for Clicks {}

        unsafe impl UNUserNotificationCenterDelegate for Clicks {
            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn clicked(
                &self,
                _center: &UNUserNotificationCenter,
                response: &UNNotificationResponse,
                done: &DynBlock<dyn Fn()>,
            ) {
                super::clicked(self.ivars(), &response.notification().request().identifier().to_string());
                done.call(());
            }
        }
    );

    /// macOS only allows notifications from a real app bundle, so `npm run dev` goes without.
    fn center() -> Option<Retained<UNUserNotificationCenter>> {
        NSBundle::mainBundle().bundleIdentifier()?;
        Some(UNUserNotificationCenter::currentNotificationCenter())
    }

    pub fn start(app: AppHandle) {
        let Some(center) = center() else { return };
        let clicks: Retained<Clicks> = unsafe { msg_send![super(Clicks::alloc().set_ivars(app)), init] };
        center.setDelegate(Some(ProtocolObject::from_ref(&*clicks)));
        // The center only keeps a weak reference, and clicks can come for as long as the app runs.
        let _ = Retained::into_raw(clicks);

        // No sound is asked for, so no notification can make one.
        let answered = RcBlock::new(|allowed: Bool, error: *mut NSError| {
            if !allowed.as_bool() {
                let reason = unsafe { error.as_ref() }.map(|error| error.localizedDescription().to_string());
                eprintln!("notifications are off: {}", reason.unwrap_or_else(|| "not allowed".into()));
            }
        });
        center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &answered);
    }

    pub fn add(identifier: &str, title: &str, subtitle: &str, body: &str) {
        let Some(center) = center() else { return };
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setSubtitle(&NSString::from_str(subtitle));
        content.setBody(&NSString::from_str(body));
        let identifier = NSString::from_str(identifier);
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&identifier, &content, None);
        let sent = RcBlock::new(|error: *mut NSError| {
            if let Some(error) = unsafe { error.as_ref() } {
                eprintln!("a notification was not sent: {}", error.localizedDescription());
            }
        });
        center.addNotificationRequest_withCompletionHandler(&request, Some(&sent));
    }

    pub fn remove(identifiers: impl Iterator<Item = String>) {
        let Some(center) = center() else { return };
        let identifiers: Vec<_> = identifiers.map(|identifier| NSString::from_str(&identifier)).collect();
        center.removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(&identifiers));
    }

    pub fn clear() {
        if let Some(center) = center() {
            center.removeAllDeliveredNotifications();
        }
    }
}
