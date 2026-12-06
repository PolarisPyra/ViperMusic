use crate::{
    app::ViperApp,
    platform::{app_icon, instance, persistence::settings::Settings, session::DisplaySocket, tray},
    shared::{repaint::Repaint, ui::icons::Assets},
};
use gpui::{App, AppContext, Entity, KeyBinding, Menu, MenuItem, QuitMode};
use std::{borrow::Cow, sync::mpsc};

/// Interface font, also used by the component library.
const INTER: &[u8] = include_bytes!("../../assets/fonts/InterVariable.ttf");

/// Launch the native Viper Music application window.
///
/// Closing the window hides Viper Music to the system tray when one is available; playback keeps
/// running and the tray menu reopens the window or quits.
pub fn run() {
    let display = DisplaySocket::current();
    let settings = Settings::load();
    let colorway = settings
        .as_ref()
        .ok()
        .map(|settings| settings.logo)
        .unwrap_or_default();
    let (repaint, wakes) = Repaint::new();
    let (tray_sender, tray_receiver) = mpsc::channel();
    // Launching Viper Music again, such as from the app menu, shows the running window.
    instance::listen({
        let repaint = repaint.clone();
        let tray_sender = tray_sender.clone();
        move || {
            let _ = tray_sender.send(tray::TrayEvent::Show);
            repaint.request_repaint();
        }
    });
    let application = gpui_platform::application().with_assets(Assets);
    // Opening Viper Music from the Dock or Finder while it runs shows its window.
    application.on_reopen({
        let tray_sender = tray_sender.clone();
        let repaint = repaint.clone();
        move |_| {
            let _ = tray_sender.send(tray::TrayEvent::Show);
            repaint.request_repaint();
        }
    });
    application.run(move |cx| {
        // The app icon and tray need the running application on macOS, so both start here.
        // A Linux window manager reads the launcher icon when the window opens, so this comes
        // before the window.
        match app_icon::show(colorway) {
            Ok(true) => crate::shared::logo::refresh_launcher_cache(),
            Ok(false) => {}
            Err(error) => eprintln!("Launcher icon could not change: {error}"),
        }
        let tray = tray::create(&colorway.decode(), tray_sender.clone(), {
            let repaint = repaint.clone();
            move || repaint.request_repaint()
        })
        .inspect_err(|error| eprintln!("System tray unavailable: {error}"))
        .ok();
        gpui_component::init(cx);
        if let Err(error) = cx.text_system().add_fonts(vec![Cow::Borrowed(INTER)]) {
            eprintln!("Interface font could not load: {error}");
        }
        // Without a tray, closing the window is the only way to quit.
        cx.set_quit_mode(if tray.is_some() {
            QuitMode::Explicit
        } else {
            QuitMode::LastWindowClosed
        });
        let app = cx.new(|cx| {
            let mut app =
                ViperApp::with_settings_result(settings, repaint, tray_receiver, display, cx);
            app.tray = tray;
            app
        });
        app.update(cx, |app, cx| app.start_polling(wakes, cx));
        // macOS gives every app a menu in the menu bar, where Quit and Hide are expected.
        if cfg!(target_os = "macos") {
            install_app_menu(&app, cx);
        }
        ViperApp::open_window(&app, cx);
    });
}

gpui::actions!(viper, [Hide, Quit]);
/// Fill the macOS application menu and bind its standard shortcuts.
///
/// Quitting goes through [`ViperApp::request_quit`], so a rip in progress still asks first.
fn install_app_menu(app: &Entity<ViperApp>, cx: &mut App) {
    let weak = app.downgrade();
    cx.on_action(move |_: &Quit, cx| {
        let _ = weak.update(cx, |app, cx| app.request_quit(true, cx));
    });
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
    ]);
    cx.set_menus([Menu::new("Viper Music").items([
        MenuItem::action("Hide Viper Music", Hide),
        MenuItem::separator(),
        MenuItem::action("Quit Viper Music", Quit),
    ])]);
}
