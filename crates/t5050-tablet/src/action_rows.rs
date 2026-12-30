//! Rows for choosing what one control does.
use crate::state::App;
use adw::prelude::*;
use gtk::{gdk, glib};
use std::{cell::RefCell, rc::Rc};
use t5050_core::{action::{Action, Click, Direction, MODIFIERS, key_name}, config::Control};

#[derive(Clone, Copy, PartialEq)]
enum Kind { Same, Keys, Click, Scroll, Eraser, Monitor, Cover, Precise, Straight, SwitchDial, SwitchPen, Run, Nothing }
impl Kind {
    fn title(self) -> &'static str {
        match self {
            Kind::Keys => "Keyboard shortcut", Kind::Click => "Mouse click", Kind::Scroll => "Scroll",
            Kind::Eraser => "Eraser while held", Kind::Monitor => "Switch monitor", Kind::Cover => "Switch between window and all monitors", Kind::Precise => "Slow the pen for detail while held", Kind::Straight => "Straight line while held",
            Kind::SwitchDial => "Switch the dial", Kind::SwitchPen => "Switch between drawing and scrolling", Kind::Same => "Same as everywhere",
            Kind::Run => "Run a command", Kind::Nothing => "Nothing",
        }
    }
    fn of(a: &Action) -> Kind {
        match a {
            Action::Keys(_) => Kind::Keys, Action::Mouse(_) => Kind::Click, Action::Scroll(_) => Kind::Scroll,
            Action::Eraser => Kind::Eraser, Action::NextMonitor => Kind::Monitor, Action::SwitchCover => Kind::Cover, Action::Precise => Kind::Precise, Action::Straight => Kind::Straight, Action::SwitchDial => Kind::SwitchDial, Action::SwitchPen => Kind::SwitchPen,
            Action::Run(_) => Kind::Run, Action::Nothing => Kind::Nothing,
        }
    }
}
const CLICKS: [(Click, &str); 5] = [(Click::Left, "Left"), (Click::Right, "Right"), (Click::Middle, "Middle"), (Click::Back, "Back"), (Click::Forward, "Forward")];
const SCROLLS: [(Direction, &str); 4] = [(Direction::Up, "Up"), (Direction::Down, "Down"), (Direction::Left, "Left"), (Direction::Right, "Right")];

fn combo(title: &str, options: &[&str], chosen: usize) -> adw::ComboRow {
    adw::ComboRow::builder().title(title).model(&gtk::StringList::new(options)).selected(chosen as u32).build()
}

/// `held` is for what happens when the control is held down instead of pressed.
pub fn build(app: &Rc<App>, control: Control, held: bool, title: &str, description: &str) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title(title).description(description).build();
    let on_pen = matches!(control, Control::PenNearTip | Control::PenFar);
    let turns = matches!(control, Control::DialClockwise | Control::DialCounter | Control::Dial2Clockwise | Control::Dial2Counter);
    let (now, own) = if held { app.hold(control) } else { app.action(control) };
    let put = move |app: &Rc<App>, action| if held { app.set_hold(control, action) } else { app.set_action(control, action) };
    let mut kinds = if on_pen { vec![Kind::Click, Kind::Eraser, Kind::Monitor, Kind::Cover, Kind::Precise, Kind::Straight, Kind::SwitchPen, Kind::Keys, Kind::Scroll, Kind::SwitchDial, Kind::Run, Kind::Nothing] }
        else if turns { vec![Kind::Keys, Kind::Scroll, Kind::Click, Kind::Run, Kind::Nothing] }
        else { vec![Kind::Keys, Kind::Scroll, Kind::Click, Kind::Monitor, Kind::Cover, Kind::Precise, Kind::Straight, Kind::SwitchDial, Kind::SwitchPen, Kind::Run, Kind::Nothing] };
    if app.editing().is_some() { kinds.insert(0, Kind::Same); }
    let kinds: Rc<[Kind]> = kinds.into();
    let first = if app.editing().is_some() && !own { Kind::Same } else { Kind::of(&now) };
    // What each kind goes back to when it is picked again.
    let last = Rc::new(RefCell::new((
        if let Action::Keys(k) = &now { k.clone() } else { vec![] },
        if let Action::Mouse(c) = now { c } else { Click::Right },
        if let Action::Scroll(d) = now { d } else { Direction::Up },
        if let Action::Run(c) = &now { c.clone() } else { String::new() },
    )));

    let kind = combo("Does", &kinds.iter().map(|k| k.title()).collect::<Vec<_>>(), kinds.iter().position(|k| *k == first).unwrap_or(0));
    let shortcut = adw::ActionRow::builder().title("Shortcut").build();
    let shown = gtk::Label::builder().css_classes(["heading"]).build();
    let record = gtk::Button::builder().label("Record").valign(gtk::Align::Center).build();
    shortcut.add_suffix(&shown);
    shortcut.add_suffix(&record);
    let typed = adw::EntryRow::builder().title("Or type it, like super+alt+t").show_apply_button(true).build();
    let click = combo("Button", &CLICKS.map(|c| c.1), CLICKS.iter().position(|c| c.0 == last.borrow().1).unwrap_or(0));
    let scroll = combo("Direction", &SCROLLS.map(|c| c.1), SCROLLS.iter().position(|c| c.0 == last.borrow().2).unwrap_or(0));
    let run = adw::EntryRow::builder().title("Command").show_apply_button(true).text(&last.borrow().3).build();
    group.add(&kind);
    for row in [shortcut.upcast_ref::<gtk::Widget>(), typed.upcast_ref(), click.upcast_ref(), scroll.upcast_ref(), run.upcast_ref()] { group.add(row); }

    let refresh = Rc::new(glib::clone!(#[weak] kind, #[weak] shortcut, #[weak] typed, #[weak] click, #[weak] scroll, #[weak] run, #[weak] shown, #[strong] last, #[strong] kinds, move || {
        let k = kinds[kind.selected() as usize];
        shortcut.set_visible(k == Kind::Keys);
        typed.set_visible(k == Kind::Keys);
        click.set_visible(k == Kind::Click);
        scroll.set_visible(k == Kind::Scroll);
        run.set_visible(k == Kind::Run);
        kind.set_subtitle(match k {
            Kind::Monitor | Kind::Cover if !crate::apps::on_hyprland() => "This needs Hyprland",
            Kind::Cover => "The whole tablet covers the focused window, then everything. Switching monitor ends it.",
            Kind::Monitor => "The focus and the pen move to the next screen",
            Kind::SwitchDial => "Between its two sets of actions, such as zooming and scrolling",
            Kind::SwitchPen => "Until you press it again",
            Kind::Straight => "Across, up and down, or at 45 degrees, whichever is closest to how you start",
            _ => "",
        });
        let keys = Action::Keys(last.borrow().0.clone());
        shown.set_label(&if last.borrow().0.is_empty() { "None yet".into() } else { keys.label() });
    }));
    refresh();

    let store = Rc::new(glib::clone!(#[strong] app, #[weak] kind, #[strong] last, #[strong] refresh, #[strong] kinds, move || {
        let (keys, c, d, cmd) = last.borrow().clone();
        let action = match kinds[kind.selected() as usize] {
            Kind::Keys if keys.is_empty() => Action::Nothing,
            Kind::Keys => Action::Keys(keys),
            Kind::Click => Action::Mouse(c),
            Kind::Scroll => Action::Scroll(d),
            Kind::Eraser => Action::Eraser,
            Kind::Same => { refresh(); return put(&app, None); }
            Kind::Monitor => Action::NextMonitor,
            Kind::Cover => Action::SwitchCover,
            Kind::Precise => Action::Precise,
            Kind::Straight => Action::Straight,
            Kind::SwitchDial => Action::SwitchDial,
            Kind::SwitchPen => Action::SwitchPen,
            Kind::Run if cmd.is_empty() => Action::Nothing,
            Kind::Run => Action::Run(cmd),
            Kind::Nothing => Action::Nothing,
        };
        refresh();
        put(&app, Some(action));
    }));
    kind.connect_selected_notify(glib::clone!(#[strong] store, move |_| store()));
    click.connect_selected_notify(glib::clone!(#[strong] store, #[strong] last, move |r| { last.borrow_mut().1 = CLICKS[r.selected() as usize].0; store(); }));
    scroll.connect_selected_notify(glib::clone!(#[strong] store, #[strong] last, move |r| { last.borrow_mut().2 = SCROLLS[r.selected() as usize].0; store(); }));
    run.connect_apply(glib::clone!(#[strong] store, #[strong] last, move |r| { last.borrow_mut().3 = r.text().trim().into(); store(); }));
    typed.connect_changed(|r| r.remove_css_class("error"));
    typed.connect_apply(glib::clone!(#[strong] app, #[strong] store, #[strong] last, move |r| match Action::parse(&r.text()) {
        Ok(Action::Keys(k)) => { last.borrow_mut().0 = k; r.set_text(""); store(); }
        Ok(_) => r.add_css_class("error"),
        Err(e) => { r.add_css_class("error"); app.toast(&format!("Shortcut not changed: {e}")); }
    }));
    record.connect_clicked(glib::clone!(#[strong] store, #[strong] last, move |b| {
        record_shortcut(b, glib::clone!(#[strong] store, #[strong] last, move |k| { last.borrow_mut().0 = k; store(); }));
    }));
    group
}

/// Asks for a key press and hands over its Linux key codes.
fn record_shortcut(parent: &impl IsA<gtk::Widget>, done: impl Fn(Vec<u16>) + 'static) {
    let label = gtk::Label::builder().label("Press the keys").css_classes(["keycaps"]).build();
    let hint = gtk::Label::builder().label("Shortcuts that your desktop uses itself, often ones with Super, have to be typed instead. Esc cancels.")
        .wrap(true).max_width_chars(38).justify(gtk::Justification::Center).css_classes(["dim-label"]).build();
    let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).margin_top(12).margin_bottom(36).margin_start(36).margin_end(36).build();
    body.append(&label);
    body.append(&hint);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&body));
    let dialog = adw::Dialog::builder().title("Record shortcut").child(&view).content_width(400).build();

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let modifiers = |state: gdk::ModifierType| {
        [(gdk::ModifierType::CONTROL_MASK, 29), (gdk::ModifierType::SHIFT_MASK, 42), (gdk::ModifierType::ALT_MASK, 56), (gdk::ModifierType::SUPER_MASK, 125)]
            .into_iter().filter(|(m, _)| state.contains(*m)).map(|(_, c)| c).collect::<Vec<u16>>()
    };
    // XKB key codes are Linux ones plus 8. The name lookup folds right-hand modifiers into left-hand ones.
    let linux = |code: u32| u16::try_from(code.checked_sub(8)?).ok().and_then(key_name).and_then(|n| t5050_core::action::key_code(&n));
    let done = Rc::new(done);
    keys.connect_key_pressed(glib::clone!(#[weak] dialog, #[weak] label, #[strong] done, #[upgrade_or] glib::Propagation::Stop, move |_, value, code, state| {
        if value == gdk::Key::Escape { dialog.close(); return glib::Propagation::Stop; }
        let mut combo = modifiers(state);
        if let Some(k) = linux(code) {
            if !combo.contains(&k) { combo.push(k); }
            if MODIFIERS.contains(&k) { label.set_label(&format!("{}+…", Action::Keys(combo).label())); }
            else { done(combo); dialog.close(); }
        }
        glib::Propagation::Stop
    }));
    // Letting go of a modifier on its own picks just the modifiers.
    keys.connect_key_released(glib::clone!(#[weak] dialog, move |_, _, code, state| {
        if let Some(k) = linux(code) && MODIFIERS.contains(&k) {
            let mut combo = modifiers(state);
            if !combo.contains(&k) { combo.push(k); }
            done(combo);
            dialog.close();
        }
    }));
    dialog.add_controller(keys);
    dialog.present(Some(parent));
}
