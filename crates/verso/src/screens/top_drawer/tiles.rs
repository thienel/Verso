//! The tiles: their names, pictures, and which of the saved ones a device
//! shows.

use super::*;

impl TileSupport {
    /// Whether this device shows `tile`.
    pub fn has(self, tile: Tile) -> bool {
        match tile {
            Tile::Bluetooth => self.bluetooth,
            Tile::PageAnimation => self.page_animation,
            Tile::SwapPageButtons => self.page_buttons,
            Tile::Sync => self.sync,
            _ => true,
        }
    }
}

/// The saved tiles (`Settings::drawer_tiles`) the drawer shows, in order:
/// those the device can't show left out. This projection never caps or mutates
/// the saved choices. The host explicitly selects the incumbent compatibility
/// projection for incompatible legacy records.
/// Fixed Settings is removed from the grid without consuming a slot.
pub fn shown_tiles(saved: &[Tile], support: TileSupport) -> Vec<Tile> {
    saved.iter().copied().filter(|&k| k != Tile::Settings && support.has(k)).collect()
}

impl Tile {
    /// Every tile, in the order the Top Drawer editor lists those not shown.
    /// About remains readable in legacy configurations, but is not a candidate
    /// in the approved 14-entry inventory. Settings is a fixed header action.
    pub const ALL: [Tile; 14] = [
        Tile::Wifi,
        Tile::Bluetooth,
        Tile::Ssh,
        Tile::DarkMode,
        Tile::Orientation,
        Tile::Refresh,
        Tile::Connections,
        Tile::PageAnimation,
        Tile::SwapPageButtons,
        Tile::Sync,
        Tile::Transfer,
        Tile::Sleep,
        Tile::Exit,
        Tile::Report,
    ];

    /// Its name in the Top Drawer editor.
    pub fn name(self) -> &'static str {
        match self {
            Tile::Wifi => "Wi-Fi",
            Tile::Bluetooth => "Bluetooth",
            Tile::Ssh => "SSH",
            Tile::DarkMode => "Dark mode",
            Tile::Orientation => "Orientation",
            Tile::Refresh => "Refresh",
            Tile::Connections => "Connections",
            Tile::Transfer => crate::transfer::LABEL,
            Tile::Settings => "Settings",
            Tile::Sleep => "Sleep",
            Tile::Exit => "Exit",
            Tile::Report => "Report",
            Tile::PageAnimation => "Page turn animation",
            Tile::SwapPageButtons => "Swap page buttons",
            Tile::Sync => "Sync",
            Tile::About => "About",
        }
    }

    /// Its picture (Orientation's turns with the screen in the drawer).
    pub fn icon(self) -> Icon {
        match self {
            Tile::Wifi => Icon::Wifi,
            Tile::Bluetooth => Icon::Bluetooth,
            Tile::Ssh => Icon::Terminal,
            Tile::DarkMode => Icon::Moon,
            Tile::Orientation => Icon::Rotate,
            Tile::Refresh => Icon::Refresh,
            Tile::Connections => Icon::SettingsConnections,
            Tile::Transfer => Icon::Transfer,
            Tile::Settings => Icon::Settings,
            Tile::Sleep => Icon::Power,
            Tile::Exit => Icon::Exit,
            Tile::Report => Icon::Report,
            Tile::PageAnimation => Icon::BookOpen,
            Tile::SwapPageButtons => Icon::Sort,
            Tile::Sync => Icon::Sync,
            Tile::About => Icon::Info,
        }
    }
}
