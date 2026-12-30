//! Where things are kept.
use std::{env, path::PathBuf};

fn xdg(var: &str, fallback: &str) -> PathBuf {
    env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(fallback))
}
pub fn config_path() -> PathBuf { xdg("XDG_CONFIG_HOME", ".config").join("t5050/config.toml") }
pub fn presses_path() -> PathBuf { xdg("XDG_STATE_HOME", ".local/state").join("t5050/strokes") }
pub fn socket_path() -> PathBuf {
    env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(env::temp_dir).join("t5050.sock")
}
