//! Virtual input devices: a touchpad (raw uinput, see tpdev.rs) plus a
//! keyboard (uinput crate), so libinput/hyprland treat them independently.

use crate::tpdev::Touchpad;
use uinput::event::keyboard::Key;
use uinput::Device;

/// Physical size of the virtual touchpad's short side at 1.0x speed,
/// millimetres (phone aspect applied in tpdev::Touchpad::new).
const BASE_MM_Y: f32 = 70.0;

pub struct InputDevice {
    tp: Touchpad,
    kb: Device,
    pub sens: f32,
    pub aspect: f32,
}

impl InputDevice {
    /// `aspect` is the phone screen's width/height ratio; the virtual pad keeps
    /// it so the horizontal and vertical axes have equal sensitivity.
    pub fn new(aspect_x: i32, aspect_y: i32, sens: f32) -> anyhow::Result<Self> {
        let aspect = (aspect_x as f32 / aspect_y as f32).clamp(0.25, 4.0);
        let sens = sens.clamp(0.2, 4.0);
        let tp = Touchpad::new(aspect_x, aspect_y, sens)?;

        let mut kb = uinput::default()?.name("Phointer Keyboard")?;
        for k in crate::keys::all_keys() {
            kb = kb.event(k)?;
        }
        let kb = kb.create()?;

        log::info!("uinput touchpad (aspect {aspect:.2}, speed {sens:.2}x) + keyboard devices created");
        Ok(Self { tp, kb, sens, aspect })
    }

    pub fn send_contacts(&mut self, contacts: &[(u32, f32, f32)]) -> anyhow::Result<()> {
        self.tp.send_contacts(contacts)
    }

    /// Phone rotated: the pad keeps its physical size, only its aspect changes.
    pub fn set_aspect(&mut self, aspect: f32) -> anyhow::Result<()> {
        let aspect = aspect.clamp(0.25, 4.0);
        // libinput reads the physical size only when the device appears, so
        // restate it by recreating the touchpad instead of patching ABS info
        self.tp = Touchpad::new((aspect * 1000.0) as i32, 1000, self.sens)?;
        self.aspect = aspect;
        log::info!("uinput touchpad aspect -> {aspect:.2} (device recreated)");
        Ok(())
    }

    pub fn key(&mut self, k: Key, press: bool) -> anyhow::Result<()> {
        if press {
            self.kb.press(&k)?;
        } else {
            self.kb.release(&k)?;
        }
        self.kb.synchronize()?;
        Ok(())
    }
}