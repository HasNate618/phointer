//! Minimal raw-uinput touchpad device.
//!
//! The `uinput` crate's legacy setup ioctl can't set ABS resolution, and
//! libinput derives a touchpad's physical size from that resolution — which
//! controls how far the pointer moves per millimetre of finger travel. So we
//! create the touchpad device ourselves with the modern UI_ABS_SETUP /
//! UI_DEV_SETUP ioctls.

use anyhow::{anyhow, Result};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

pub const TP_W: i32 = 4000;
pub const TP_H: i32 = 2800;
/// Physical size of the virtual touchpad's short side at 1.0x speed,
/// millimetres. The long side is derived from the phone's aspect ratio so
/// one normalised screen unit maps to the same physical distance on both
/// axes — otherwise libinput moves the pointer faster on the wider axis.
const BASE_MM_Y: f32 = 70.0;
pub const MAX_SLOTS: usize = 5;

// evdev event types / codes
const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const ABS_MT_SLOT: u16 = 0x2f;
const ABS_MT_POSITION_X: u16 = 0x35;
const ABS_MT_POSITION_Y: u16 = 0x36;
const ABS_MT_TRACKING_ID: u16 = 0x39;
const BTN_TOOL_FINGER: u16 = 0x145;
const BTN_TOUCH: u16 = 0x14a;
const BTN_TOOL_DOUBLETAP: u16 = 0x14d;
const BTN_TOOL_TRIPLETAP: u16 = 0x14e;
const BTN_TOOL_QUADTAP: u16 = 0x14f;
const BTN_TOOL_QUINTTAP: u16 = 0x150;

// ioctls: _IOC(dir, 'U', nr, size) with dir=1 (write)
const fn iow(nr: u32, size: u32) -> libc::c_ulong {
    ((1u32 << 30) | (size << 16) | ((b'U' as u32) << 8) | nr) as libc::c_ulong
}
/// _IO(UINPUT_IOCTL_BASE, nr): no direction/size bits
const fn io(nr: u32) -> libc::c_ulong {
    (((b'U' as u32) << 8) | nr) as libc::c_ulong
}
const UI_SET_EVBIT: libc::c_ulong = iow(100, 4);
const UI_SET_KEYBIT: libc::c_ulong = iow(101, 4);
const UI_SET_ABSBIT: libc::c_ulong = iow(103, 4);
const UI_DEV_SETUP: libc::c_ulong = iow(3, 92);
const UI_ABS_SETUP: libc::c_ulong = iow(4, 28);
const UI_DEV_CREATE: libc::c_ulong = io(1);
const UI_DEV_DESTROY: libc::c_ulong = io(2);

#[repr(C)]
struct InputId {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
}

#[repr(C)]
struct UinputSetup {
    id: InputId,
    name: [u8; 80],
    ff_effects_max: u32,
}

#[repr(C)]
struct InputAbsinfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

#[repr(C)]
struct UinputAbsSetup {
    code: u16,
    pad: u16,
    absinfo: InputAbsinfo,
}

#[repr(C)]
struct InputEvent {
    sec: i64,
    usec: i64,
    kind: u16,
    code: u16,
    value: i32,
}

pub struct Touchpad {
    f: File,
    tracking: [i32; MAX_SLOTS],
    next_tid: i32,
    /// current physical size in mm; kept so rotation can restate the aspect
    mm_x: i32,
    mm_y: i32,
    speed: f32,
}

impl Touchpad {
    /// Physical size of the virtual touchpad at `speed`, in millimetres.
    /// The physical width/height ratio equals the phone screen's aspect
    /// ratio, so equal finger travel gives equal pointer travel on X and Y.
    pub fn new(aspect_x: i32, aspect_y: i32, speed: f32) -> Result<Self> {
        let speed = speed.clamp(0.2, 4.0);
        let aspect = (aspect_x as f32 / aspect_y as f32).max(0.25);
        let mm_y = (BASE_MM_Y * speed).round().max(10.0) as i32;
        let mm_x = (mm_y as f32 * aspect).round().max(10.0) as i32;
        let f = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open("/dev/uinput")
            .map_err(|e| anyhow!("open /dev/uinput: {e}"))?;
        let fd = f.as_raw_fd();
        unsafe {
            ioc(fd, UI_SET_EVBIT, EV_KEY as u64)?;
            ioc(fd, UI_SET_EVBIT, EV_ABS as u64)?;
            for k in [
                BTN_TOUCH,
                BTN_TOOL_FINGER,
                BTN_TOOL_DOUBLETAP,
                BTN_TOOL_TRIPLETAP,
                BTN_TOOL_QUADTAP,
                BTN_TOOL_QUINTTAP,
            ] {
                ioc(fd, UI_SET_KEYBIT, k as u64)?;
            }
            for a in [
                ABS_MT_SLOT,
                ABS_MT_POSITION_X,
                ABS_MT_POSITION_Y,
                ABS_MT_TRACKING_ID,
            ] {
                ioc(fd, UI_SET_ABSBIT, a as u64)?;
            }
        }
        setup_abs(fd, ABS_MT_SLOT, 0, MAX_SLOTS as i32 - 1, 0)?;
        setup_abs(fd, ABS_MT_POSITION_X, 0, TP_W, (TP_W / mm_x).max(1))?;
        setup_abs(fd, ABS_MT_POSITION_Y, 0, TP_H, (TP_H / mm_y).max(1))?;
        setup_abs(fd, ABS_MT_TRACKING_ID, 0, 65535, 0)?;

        let mut setup = UinputSetup {
            id: InputId {
                // BUS_BLUETOOTH makes libinput tag it as an external touchpad:
                // no edge palm-detection dead strips.
                bustype: 0x05,
                vendor: 0x0001,
                product: 0x0001,
                version: 1,
            },
            name: [0; 80],
            ff_effects_max: 0,
        };
        let name = b"Phointer Touchpad";
        setup.name[..name.len()].copy_from_slice(name);
        let rc = unsafe { libc::ioctl(fd, UI_DEV_SETUP, &setup) };
        if rc < 0 {
            return Err(anyhow!("UI_DEV_SETUP: {}", std::io::Error::last_os_error()));
        }
        let rc = unsafe { libc::ioctl(fd, UI_DEV_CREATE) };
        if rc < 0 {
            return Err(anyhow!("UI_DEV_CREATE: {}", std::io::Error::last_os_error()));
        }
        log::info!("uinput touchpad device created");
        Ok(Self {
            f,
            tracking: [-1; MAX_SLOTS],
            next_tid: 0,
            mm_x,
            mm_y,
            speed,
        })
    }

    /// Phone rotated: restate the pad's physical aspect. The short side keeps
    /// its size, so sensitivity is unchanged on both axes.
    pub fn set_aspect(&mut self, aspect: f32) {
        let aspect = aspect.clamp(0.25, 4.0);
        let mm_y = (BASE_MM_Y * self.speed).round().max(10.0) as i32;
        let mm_x = (mm_y as f32 * aspect).round().max(10.0) as i32;
        self.mm_x = mm_x;
        self.mm_y = mm_y;
        // absolute axes are restated before the next SYN; libinput re-reads
        // the device's ABS info when the device emits events
        let _ = setup_abs(self.f.as_raw_fd(), ABS_MT_POSITION_X, 0, TP_W, (TP_W / mm_x).max(1));
        let _ = setup_abs(self.f.as_raw_fd(), ABS_MT_POSITION_Y, 0, TP_H, (TP_H / mm_y).max(1));
    }

    fn emit(&mut self, kind: u16, code: u16, value: i32) -> Result<()> {
        let ev = InputEvent {
            sec: 0,
            usec: 0,
            kind,
            code,
            value,
        };
        let bytes = unsafe {
            std::slice::from_raw_parts(&ev as *const InputEvent as *const u8, std::mem::size_of::<InputEvent>())
        };
        self.f.write_all(bytes)?;
        Ok(())
    }

    fn sync(&mut self) -> Result<()> {
        self.emit(EV_SYN, 0, 0)
    }

    /// Forward raw contacts as (slot, x, y) with normalised 0..1 coordinates.
    /// `slot` comes from the phone's pointer id so it stays stable for the
    /// lifetime of a finger, even when other fingers lift.
    pub fn send_contacts(&mut self, contacts: &[(u32, f32, f32)]) -> Result<()> {
        let mut active = [false; MAX_SLOTS];

        for &(slot, nx, ny) in contacts {
            let s = slot as usize;
            if s >= MAX_SLOTS {
                continue;
            }
            active[s] = true;
            let x = (nx * TP_W as f32).round() as i32;
            let y = (ny * TP_H as f32).round() as i32;
            self.emit(EV_ABS, ABS_MT_SLOT, s as i32)?;
            if self.tracking[s] == -1 {
                self.next_tid = (self.next_tid % 60000) + 1;
                self.tracking[s] = self.next_tid;
                self.emit(EV_ABS, ABS_MT_TRACKING_ID, self.next_tid)?;
            }
            self.emit(EV_ABS, ABS_MT_POSITION_X, x.clamp(0, TP_W))?;
            self.emit(EV_ABS, ABS_MT_POSITION_Y, y.clamp(0, TP_H))?;
        }

        for s in 0..MAX_SLOTS {
            if !active[s] && self.tracking[s] != -1 {
                self.emit(EV_ABS, ABS_MT_SLOT, s as i32)?;
                self.tracking[s] = -1;
                self.emit(EV_ABS, ABS_MT_TRACKING_ID, -1)?;
            }
        }

        // BTN_TOOL_* states are exclusive: only one may be pressed at a time.
        let n = active.iter().filter(|a| **a).count();
        self.emit(EV_KEY, BTN_TOUCH, if n > 0 { 1 } else { 0 })?;
        self.emit(EV_KEY, BTN_TOOL_FINGER, if n == 1 { 1 } else { 0 })?;
        self.emit(EV_KEY, BTN_TOOL_DOUBLETAP, if n == 2 { 1 } else { 0 })?;
        self.emit(EV_KEY, BTN_TOOL_TRIPLETAP, if n == 3 { 1 } else { 0 })?;
        self.emit(EV_KEY, BTN_TOOL_QUADTAP, if n == 4 { 1 } else { 0 })?;
        self.emit(EV_KEY, BTN_TOOL_QUINTTAP, if n >= 5 { 1 } else { 0 })?;
        self.sync()?;
        Ok(())
    }
}

impl Drop for Touchpad {
    fn drop(&mut self) {
        unsafe {
            let _ = libc::ioctl(self.f.as_raw_fd(), UI_DEV_DESTROY);
        }
    }
}

unsafe fn ioc(fd: i32, req: libc::c_ulong, arg: u64) -> Result<()> {
    let rc = libc::ioctl(fd, req, arg);
    if rc < 0 {
        return Err(anyhow!("ioctl {req:#x}: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

fn setup_abs(fd: i32, code: u16, min: i32, max: i32, resolution: i32) -> Result<()> {
    let setup = UinputAbsSetup {
        code,
        pad: 0,
        absinfo: InputAbsinfo {
            value: 0,
            minimum: min,
            maximum: max,
            fuzz: 0,
            flat: 0,
            resolution,
        },
    };
    let rc = unsafe { libc::ioctl(fd, UI_ABS_SETUP, &setup) };
    if rc < 0 {
        return Err(anyhow!("UI_ABS_SETUP {code:#x}: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}