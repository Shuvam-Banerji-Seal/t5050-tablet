use super::*;
use std::{env, path::PathBuf};
fn tmp(name: &str) -> PathBuf { env::temp_dir().join(format!("t5050-test-{}-{name}.toml", std::process::id())) }

#[test]
fn saves_and_loads() {
    let p = tmp("round");
    let mut c = Config::default();
    c.set(Control::Button(7), &Action::parse("super+alt+t").unwrap());
    c.area.rotation = 180;
    c.save(&p).unwrap();
    assert_eq!(Config::load(&p).unwrap(), c);
    fs::remove_file(p).unwrap();
}
#[test]
fn drawing_apps_match_by_class_or_title() {
    let t = Touch::default();
    for (class, title) in [("krita", ""), ("org.kde.krita", "x"), ("gimp-3.0", ""), ("Blender", ""), ("zen", "Whiteboard | Excalidraw"), ("io.github.shuvam_banerji_seal.T5050Tablet", "")] { assert!(t.draws_in(class, title), "{class}"); }
    for (class, title) in [("zen", "Wikipedia"), ("", ""), ("kritaish", ""), ("kitty", "krita")] { assert!(!t.draws_in(class, title), "{class}"); }
    assert!(!Touch { drawing_apps: vec!["title:".into(), " ".into()], ..t }.draws_in("a", "b"));
}
#[test]
fn apps_can_have_their_own_shortcuts() {
    let p = tmp("apps");
    fs::write(&p, "[[apps]]\napp = \"krita\"\nshortcuts = { dial_clockwise = \"rightbrace\", button2 = \"\" }\n").unwrap();
    let c = Config::load(&p).unwrap();
    assert_eq!((c.app_for("Krita", ""), c.app_for("zen", "krita")), (Some(0), None));
    assert_eq!(c.action_in(Some(0), Control::DialClockwise), (Action::parse("rightbrace").unwrap(), true));
    assert_eq!(c.action_in(Some(0), Control::Button(1)), (Action::Nothing, true));
    assert_eq!(c.action_in(Some(0), Control::Button(0)), (Action::parse("ctrl+z").unwrap(), false));
    c.save(&p).unwrap();
    assert_eq!(Config::load(&p).unwrap(), c);
    fs::write(&p, "[hold]\nbutton1 = \"ctrl+z\"\n[[apps]]\napp = \"krita\"\nshortcuts = { hold_button1 = \"f5\" }\n").unwrap();
    let h = Config::load(&p).unwrap();
    assert_eq!(h.hold_in(None, Control::Button(0)), (Action::parse("ctrl+z").unwrap(), false));
    assert_eq!(h.hold_in(Some(0), Control::Button(0)), (Action::parse("f5").unwrap(), true));
    assert_eq!(h.hold_in(None, Control::PenFar), (Action::Nothing, false));
    fs::write(&p, "[hold]\npen_far = \"a\"\n").unwrap();
    assert!(Config::load(&p).is_err());
    for bad in ["{ button9 = \"a\" }", "{ button1 = \"wat\" }"] {
        fs::write(&p, format!("[[apps]]\napp = \"x\"\nshortcuts = {bad}\n")).unwrap();
        assert!(Config::load(&p).is_err());
    }
    fs::remove_file(p).unwrap();
}
#[test]
fn missing_file_and_partial_file() {
    assert_eq!(Config::load(&tmp("none")).unwrap(), Config::default());
    let p = tmp("partial");
    fs::write(&p, "[pen]\nnear_tip = \"eraser\"\n").unwrap();
    let c = Config::load(&p).unwrap();
    assert_eq!((c.action(Control::PenNearTip), c.action(Control::PenFar)), (Action::Eraser, Config::default().action(Control::PenFar)));
    fs::remove_file(p).unwrap();
}
#[test]
fn a_version_1_0_file_keeps_its_softness() {
    let p = tmp("old");
    fs::write(&p, "[pressure]\nauto = true\nlightest = 0\nhardest = 8191\nsoftness = 0.5\n").unwrap();
    let c = Config::load(&p).unwrap();
    assert_eq!(c.pressure.curve, curve::from_softness(0.5));
    c.save(&p).unwrap();
    assert!(!fs::read_to_string(&p).unwrap().contains("softness"));
    assert_eq!(Config::load(&p).unwrap(), c);
    fs::remove_file(p).unwrap();
}
#[test]
fn bad_input_is_reported_or_clamped() {
    let p = tmp("bad");
    fs::write(&p, "[dial]\npress = \"ctrl+wat\"\n").unwrap();
    assert!(Config::load(&p).unwrap_err().contains("wat"));
    fs::write(&p, "[screen]\noutput = \"DP-1\\\" })\"\n").unwrap();
    assert!(Config::load(&p).unwrap_err().contains("monitor"));
    fs::write(&p, "[area]\nwidth = 9000\nx = 50\nrotation = 45\n[pressure]\nlightest = -5\nhardest = 0\ncurve = [[0.2, 0.5], [0.6, nan]]\nsoftness = nan\n").unwrap();
    let c = Config::load(&p).unwrap();
    assert_eq!((c.area.width, c.area.x, c.area.rotation), (WIDTH_MM, 0.0, 0));
    assert_eq!((c.pressure.lightest, c.pressure.hardest, c.pressure.curve), (0, 50, curve::straight()));
    fs::remove_file(p).unwrap();
}
