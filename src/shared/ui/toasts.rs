//! Error notifications, shown with the component library's notification stack.
use crate::app::ViperApp;
use gpui::Window;
use gpui_component::{notification::Notification, WindowExt};

/// Keys notifications by their message, so an identical one replaces the one already shown.
struct ErrorNotification;

/// Notifications waiting for the next frame, when the window they are shown in is at hand.
#[derive(Default)]
pub(crate) struct Toasts {
    pending: Vec<String>,
}

impl Toasts {
    /// Queue a notification, replacing an identical one that is already visible.
    ///
    /// # Arguments
    /// * `message` - Text shown to the user.
    pub(crate) fn push(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.pending.retain(|pending| *pending != message);
        self.pending.push(message);
    }
}

/// Show the notifications queued since the last frame.
///
/// # Arguments
/// * `app` - Application holding the notifications.
/// * `window` - Window that shows them.
/// * `cx` - Application context.
pub(crate) fn show(app: &mut ViperApp, window: &mut Window, cx: &mut gpui::App) {
    for message in app.toasts.pending.drain(..) {
        window.push_notification(
            Notification::error(message.clone()).id1::<ErrorNotification>(message),
            cx,
        );
    }
}
