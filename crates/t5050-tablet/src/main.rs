//! Settings app for the Cyberwolf T5050.
mod action_rows;
mod apps;
mod art;
mod callouts;
mod curve_editor;
mod pages;
mod setup;
mod state;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use state::App;
use std::rc::Rc;

pub const APP_ID: &str = "io.github.shuvam_banerji_seal.T5050Tablet";

fn main() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("style.css"));
        if let Some(d) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&d, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
    });
    app.connect_activate(|app| match app.active_window() {
        Some(w) => w.present(),
        None => build(app),
    });
    app.run()
}

fn build(gtk_app: &adw::Application) {
    let toasts = adw::ToastOverlay::new();
    let app = App::new(toasts.clone());

    let stack = adw::ViewStack::new();
    for (name, title, icon, page) in [
        ("buttons", "Buttons", "input-tablet-symbolic", pages::home::build(&app)),
        ("pen", "Pen", "document-edit-symbolic", pages::pen::build(&app)),
        ("area", "Area", "view-fullscreen-symbolic", pages::area::build(&app)),
        ("draw", "Try it", "applications-graphics-symbolic", pages::draw::build(&app)),
        ("driver", "Driver", "emblem-system-symbolic", pages::driver::build(&app)),
    ] {
        stack.add_titled_with_icon(&page, Some(name), title, icon);
    }

    let menu = gio::Menu::new();
    menu.append(Some("Reset all settings…"), Some("win.reset"));
    menu.append(Some("About T5050 Tablet"), Some("win.about"));
    let header = adw::HeaderBar::builder()
        .title_widget(&adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).build())
        .build();
    header.pack_end(&gtk::MenuButton::builder().icon_name("open-menu-symbolic").tooltip_text("Main menu").menu_model(&menu).primary(true).build());

    let banner = adw::Banner::new("");
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&banner);
    stack.set_vexpand(true);
    content.append(&stack);
    toasts.set_child(Some(&content));
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&toasts));

    let window = adw::ApplicationWindow::builder()
        .application(gtk_app).title("T5050 Tablet").default_width(1040).default_height(860).width_request(820).height_request(560).content(&view).build();

    setup::watch(&app, &banner);
    setup::actions(&app, &window);

    // On the Buttons page, pressing a tablet button picks it instead of firing
    // its shortcut into this window.
    let hush = glib::clone!(#[strong] app, #[weak] window, #[weak] stack, move || {
        app.set_paused(window.is_active() && stack.visible_child_name().as_deref() == Some("buttons"));
    });
    window.connect_is_active_notify(glib::clone!(#[strong] hush, move |_| hush()));
    stack.connect_visible_child_notify(move |_| hush());

    if let Ok(page) = std::env::var("T5050_PAGE") { stack.set_visible_child_name(&page); }
    App::start(&app);
    window.present();
    // The window owns the state from here on.
    let keep: Rc<App> = app;
    window.connect_destroy(move |_| keep.flush());
}
