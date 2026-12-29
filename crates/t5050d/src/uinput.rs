//! Virtual input devices, created through /dev/uinput.
use t5050_core::{FINGER_NAME, PEN_NAME, action, engine::*, protocol::*};
use std::{fs::{File, OpenOptions}, io::{self, Write}, os::{fd::AsRawFd, unix::fs::OpenOptionsExt}};

const fn ioc(dir: libc::c_ulong, nr: libc::c_ulong, size: usize) -> libc::c_ulong {
    dir << 30 | (size as libc::c_ulong) << 16 | (b'U' as libc::c_ulong) << 8 | nr
}
const UI_DEV_CREATE: libc::c_ulong = ioc(0, 1, 0);
const UI_DEV_SETUP: libc::c_ulong = ioc(1, 3, size_of::<libc::uinput_setup>());
const UI_ABS_SETUP: libc::c_ulong = ioc(1, 4, size_of::<libc::uinput_abs_setup>());
const UI_SET_EVBIT: libc::c_ulong = ioc(1, 100, 4);
const UI_SET_KEYBIT: libc::c_ulong = ioc(1, 101, 4);
const UI_SET_RELBIT: libc::c_ulong = ioc(1, 102, 4);
const UI_SET_PROPBIT: libc::c_ulong = ioc(1, 110, 4);

pub struct Device(File);

fn check(r: libc::c_int) -> io::Result<()> { if r < 0 { Err(io::Error::last_os_error()) } else { Ok(()) } }

impl Device {
    fn open() -> io::Result<Device> {
        OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open("/dev/uinput").map(Device)
    }
    fn bit(&self, request: libc::c_ulong, value: u16) -> io::Result<()> {
        // SAFETY: these requests take a plain integer argument.
        check(unsafe { libc::ioctl(self.0.as_raw_fd(), request, libc::c_int::from(value)) })
    }
    fn axis(&self, code: u16, maximum: i32, resolution: i32) -> io::Result<()> {
        let setup = libc::uinput_abs_setup {
            code,
            absinfo: libc::input_absinfo { value: 0, minimum: 0, maximum, fuzz: 0, flat: 0, resolution },
        };
        // SAFETY: `setup` outlives the call and matches the size in the request.
        check(unsafe { libc::ioctl(self.0.as_raw_fd(), UI_ABS_SETUP, &setup) })
    }
    fn create(self, name: &str, product: u16) -> io::Result<Device> {
        // SAFETY: all-zero is valid for this plain C struct.
        let mut setup: libc::uinput_setup = unsafe { std::mem::zeroed() };
        // A virtual bus on purpose: systemd's hardware database lists the wrong
        // size for USB 0ed1:7821, which belongs to a different tablet.
        setup.id = libc::input_id { bustype: 6, vendor: VENDOR, product, version: 1 };
        for (to, from) in setup.name.iter_mut().zip(name.bytes()) { *to = from as libc::c_char; }
        // SAFETY: as above; UI_DEV_CREATE takes no argument.
        unsafe {
            check(libc::ioctl(self.0.as_raw_fd(), UI_DEV_SETUP, &setup))?;
            check(libc::ioctl(self.0.as_raw_fd(), UI_DEV_CREATE))?;
        }
        Ok(self)
    }

    pub fn pen() -> io::Result<Device> {
        let d = Device::open()?;
        d.bit(UI_SET_EVBIT, EV_KEY)?;
        d.bit(UI_SET_EVBIT, EV_ABS)?;
        d.bit(UI_SET_PROPBIT, 0)?; // INPUT_PROP_POINTER: not built into a screen
        for k in [BTN_TOOL_PEN, BTN_TOOL_RUBBER, BTN_TOUCH, BTN_STYLUS, BTN_STYLUS2] { d.bit(UI_SET_KEYBIT, k)?; }
        d.axis(ABS_X, MAX_X, (f64::from(MAX_X) / WIDTH_MM).round() as i32)?;
        d.axis(ABS_Y, MAX_Y, (f64::from(MAX_Y) / HEIGHT_MM).round() as i32)?;
        d.axis(ABS_PRESSURE, MAX_PRESSURE, 0)?;
        d.create(PEN_NAME, 0x5050)
    }
    pub fn keyboard() -> io::Result<Device> {
        let d = Device::open()?;
        d.bit(UI_SET_EVBIT, EV_KEY)?;
        for k in action::all_key_codes() { d.bit(UI_SET_KEYBIT, k)?; }
        d.create("T5050 Buttons", 0x5051)
    }
    pub fn mouse() -> io::Result<Device> {
        let d = Device::open()?;
        d.bit(UI_SET_EVBIT, EV_KEY)?;
        d.bit(UI_SET_EVBIT, EV_REL)?;
        for k in BTN_LEFT..BTN_LEFT + 5 { d.bit(UI_SET_KEYBIT, k)?; }
        for r in [REL_X, REL_Y, REL_WHEEL, REL_HWHEEL, REL_WHEEL_HI_RES, REL_HWHEEL_HI_RES] { d.bit(UI_SET_RELBIT, r)?; }
        d.create("T5050 Dial", 0x5052)
    }

    /// Moves the desktop's own cursor to a position, and clicks.
    pub fn pointer() -> io::Result<Device> {
        let d = Device::open()?;
        d.bit(UI_SET_EVBIT, EV_KEY)?;
        d.bit(UI_SET_EVBIT, EV_ABS)?;
        for k in BTN_LEFT..BTN_LEFT + 3 { d.bit(UI_SET_KEYBIT, k)?; }
        for a in [ABS_X, ABS_Y] { d.axis(a, FINE, 0)?; }
        d.create("T5050 Pointer", 0x5053)
    }
    pub fn finger() -> io::Result<Device> {
        let d = Device::open()?;
        d.bit(UI_SET_EVBIT, EV_KEY)?;
        d.bit(UI_SET_EVBIT, EV_ABS)?;
        d.bit(UI_SET_PROPBIT, 1)?; // INPUT_PROP_DIRECT: a touchscreen, not a touchpad
        d.bit(UI_SET_KEYBIT, BTN_TOUCH)?;
        for a in [ABS_X, ABS_Y, ABS_MT_X, ABS_MT_Y] { d.axis(a, FINE, 0)?; }
        d.axis(ABS_MT_SLOT, 1, 0)?;
        d.axis(ABS_MT_ID, 65535, 0)?;
        d.create(FINGER_NAME, 0x5054)
    }

    pub fn send(&mut self, events: &[Event]) -> io::Result<()> {
        let mut buf = Vec::with_capacity((events.len() + 1) * size_of::<libc::input_event>());
        for (kind, code, value) in events.iter().chain(&[(0, 0, 0)]) {
            buf.extend([0u8; size_of::<libc::timeval>()]);
            buf.extend(kind.to_ne_bytes());
            buf.extend(code.to_ne_bytes());
            buf.extend(value.to_ne_bytes());
        }
        self.0.write_all(&buf)
    }
}
