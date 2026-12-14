//! Volume stepping and the global hotkey table.

const MOD_CONTROL: u32 = 0x2;
const MOD_NOREPEAT: u32 = 0x4000;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;

/// Applies a delta, snaps to 1% and clamps to 0..=1.
pub fn next_volume_level(current: f32, delta: f32) -> f32 {
    let next = (f64::from(current + delta) * 100.0).round() / 100.0;
    next.clamp(0.0, 1.0) as f32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyCommand {
    Previous = 1,
    Next = 2,
    VolumeUp = 3,
    VolumeDown = 4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub virtual_key: u32,
}

pub fn hotkey_for(command: HotkeyCommand) -> Hotkey {
    match command {
        HotkeyCommand::Previous => Hotkey { modifiers: MOD_CONTROL | MOD_NOREPEAT, virtual_key: VK_LEFT },
        HotkeyCommand::Next => Hotkey { modifiers: MOD_CONTROL | MOD_NOREPEAT, virtual_key: VK_RIGHT },
        HotkeyCommand::VolumeUp => Hotkey { modifiers: MOD_CONTROL, virtual_key: VK_UP },
        HotkeyCommand::VolumeDown => Hotkey { modifiers: MOD_CONTROL, virtual_key: VK_DOWN },
    }
}

pub fn hotkey_volume_notches(command: HotkeyCommand) -> i32 {
    match command {
        HotkeyCommand::VolumeUp => 1,
        HotkeyCommand::VolumeDown => -1,
        HotkeyCommand::Previous | HotkeyCommand::Next => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_volume_level_snaps_and_clamps() {
        assert_eq!(next_volume_level(0.5, 0.02), 0.52);
        assert_eq!(next_volume_level(0.123, 0.0), 0.12);
        assert_eq!(next_volume_level(0.99, 0.02), 1.0);
        assert_eq!(next_volume_level(0.01, -0.02), 0.0);
    }

    #[test]
    fn hotkey_for_skip_has_norepeat() {
        let prev = hotkey_for(HotkeyCommand::Previous);
        assert_eq!(prev, Hotkey { modifiers: 0x4002, virtual_key: 0x25 });
        assert_eq!(hotkey_for(HotkeyCommand::Next).modifiers & 0x4000, 0x4000);
        assert_eq!(hotkey_for(HotkeyCommand::VolumeUp), Hotkey { modifiers: 0x2, virtual_key: 0x26 });
        assert_eq!(hotkey_for(HotkeyCommand::VolumeDown).virtual_key, 0x28);
    }

    #[test]
    fn hotkey_volume_notches_directions() {
        assert_eq!(hotkey_volume_notches(HotkeyCommand::VolumeUp), 1);
        assert_eq!(hotkey_volume_notches(HotkeyCommand::VolumeDown), -1);
        assert_eq!(hotkey_volume_notches(HotkeyCommand::Next), 0);
    }
}
