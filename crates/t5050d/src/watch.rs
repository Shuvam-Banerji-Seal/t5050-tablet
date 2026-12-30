//! Noticing that devices appear and that the computer slept.
use std::{fs::File, io::Read, os::fd::{AsRawFd, FromRawFd, RawFd}, time::Duration};

/// Watches /dev, where a tablet shows up first as a new file and then becomes readable.
pub struct Devices(File);
impl Devices {
    pub fn watch() -> Option<Devices> {
        // SAFETY: a new descriptor that nothing else owns, checked before use.
        let file = unsafe {
            let fd = libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC);
            if fd < 0 { return None; }
            File::from_raw_fd(fd)
        };
        // SAFETY: the path is a C string that outlives the call.
        let ok = unsafe { libc::inotify_add_watch(file.as_raw_fd(), c"/dev".as_ptr(), libc::IN_CREATE | libc::IN_ATTRIB) } >= 0;
        ok.then_some(Devices(file))
    }
    pub fn as_raw_fd(&self) -> RawFd { self.0.as_raw_fd() }
    /// Throws away what happened so far.
    pub fn clear(&self) {
        let mut buf = [0; 4096];
        while (&self.0).read(&mut buf).is_ok_and(|n| n > 0) {}
    }
}

/// How long the computer has slept since it was started.
pub fn slept() -> Duration {
    let read = |clock| {
        let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: `t` is valid for writing.
        unsafe { libc::clock_gettime(clock, &mut t) };
        Duration::new(t.tv_sec.try_into().unwrap_or(0), t.tv_nsec.try_into().unwrap_or(0))
    };
    // Only one of these clocks runs during sleep.
    let awake = read(libc::CLOCK_MONOTONIC);
    read(libc::CLOCK_BOOTTIME).saturating_sub(awake)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sleep_does_not_grow_while_awake() {
        let before = slept();
        std::thread::sleep(Duration::from_millis(30));
        assert!(slept().abs_diff(before) < Duration::from_millis(5));
    }
    #[test]
    fn can_watch_devices() {
        let w = Devices::watch().unwrap();
        w.clear();
    }
}
