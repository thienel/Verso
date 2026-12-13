//! One truthful presentation/action projection for Connections and individual
//! network widgets. Direct Wi-Fi is deliberately unavailable until I4.9 owns
//! dependency cancellation and the confirmed radio lifecycle; the historical
//! manual hold must never be dispatched under the redesigned On/Off control.

use super::{DrawerEvent, Icon, NetState, ssh};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    Wifi,
    Bluetooth,
    Ssh,
}

impl Connection {
    pub const ALL: [Self; 3] = [Self::Wifi, Self::Bluetooth, Self::Ssh];

    pub fn name(self) -> &'static str {
        match self {
            Self::Wifi => "Wi-Fi",
            Self::Bluetooth => "Bluetooth",
            Self::Ssh => "SSH",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Wifi => Icon::Wifi,
            Self::Bluetooth => Icon::Bluetooth,
            Self::Ssh => Icon::Terminal,
        }
    }
}

/// Confirmed state is independent from pending intent and action availability.
/// Pending Bluetooth Off is reversible without claiming either request succeeded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionView {
    pub confirmed: Option<bool>,
    pub pending: Option<bool>,
    pub detail: String,
    pub enabled: bool,
    pub unavailable: bool,
}

impl NetState {
    pub fn connection(&self, connection: Connection) -> ConnectionView {
        match connection {
            Connection::Wifi => ConnectionView {
                confirmed: self.wifi,
                pending: self.wifi_pending,
                detail: if self.wifi_pending == Some(true) {
                    "Turning on…"
                } else if self.wifi_pending == Some(false) {
                    "Turning off…"
                } else if self.wifi.is_none() {
                    if self.probing { "Unknown · checking…" } else { "Unknown · direct control deferred to I4.9" }
                } else {
                    "Direct Wi-Fi control deferred to I4.9"
                }
                .into(),
                enabled: false,
                unavailable: self.wifi_pending.is_none() && self.wifi.is_some(),
            },
            Connection::Bluetooth => {
                let detail = match self.bluetooth_pending {
                    Some(false) => "Turning off… Tap to keep on.",
                    Some(true) => "Turning on…",
                    None if self.bluetooth.is_none() && self.probing => "Unknown · checking…",
                    None if self.bluetooth.is_none() => "Unknown",
                    None => "",
                };
                ConnectionView {
                    confirmed: self.bluetooth,
                    pending: self.bluetooth_pending,
                    detail: detail.into(),
                    enabled: self.bluetooth_pending == Some(false)
                        || (self.bluetooth_pending.is_none() && self.bluetooth.is_some()),
                    unavailable: false,
                }
            }
            Connection::Ssh => {
                let detail = match self.ssh_pending {
                    Some(true) => "Starting…".into(),
                    Some(false) => "Stopping…".into(),
                    None if self.ssh.running => self
                        .ssh
                        .hostname
                        .as_ref()
                        .map(|name| format!("{name}.local:{}", ssh::PORT))
                        .or_else(|| self.ssh.address.as_ref().map(|address| format!("{address}:{}", ssh::PORT)))
                        .unwrap_or_default(),
                    None if self.ssh.unavailable.is_some() => self.ssh.unavailable.unwrap_or_default().into(),
                    None if self.wifi != Some(true) => {
                        "Requires confirmed Wi-Fi · direct control deferred to I4.9".into()
                    }
                    None => String::new(),
                };
                let unavailable = !self.ssh.running && (self.ssh.unavailable.is_some() || self.wifi != Some(true));
                ConnectionView {
                    confirmed: Some(self.ssh.running),
                    pending: self.ssh_pending,
                    detail,
                    enabled: self.ssh_pending.is_none()
                        && (self.ssh.running || (!unavailable && self.wifi_pending.is_none())),
                    unavailable,
                }
            }
        }
    }

    /// Both grouped and individual controls call this guard against the same
    /// snapshot. Worker guards check again before accepting actual work.
    pub fn connection_action(&self, connection: Connection) -> Option<DrawerEvent> {
        let view = self.connection(connection);
        if !view.enabled {
            return None;
        }
        match connection {
            Connection::Wifi => None,
            Connection::Bluetooth => {
                Some(DrawerEvent::Bluetooth(self.bluetooth_pending == Some(false) || !self.bluetooth?))
            }
            Connection::Ssh => Some(DrawerEvent::Ssh(!self.ssh.running)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::top_drawer::tests::status;

    fn state() -> NetState {
        NetState {
            wifi: Some(true),
            probing: false,
            wifi_pending: None,
            wifi_auto: true,
            wifi_manual: false,
            bluetooth: Some(true),
            bluetooth_pending: None,
            ssh: status(false, true),
            ssh_pending: None,
            finished: 0,
        }
    }

    #[test]
    fn direct_wifi_never_dispatches_historical_manual_hold_or_invents_unknown_off() {
        let mut state = state();
        assert_eq!(state.connection_action(Connection::Wifi), None);
        assert!(state.connection(Connection::Wifi).unavailable);
        state.wifi = None;
        state.probing = true;
        let view = state.connection(Connection::Wifi);
        assert_eq!(view.confirmed, None);
        assert!(view.detail.starts_with("Unknown"));
        assert!(!view.enabled);
    }

    #[test]
    fn bluetooth_shutdown_keeps_confirmed_state_and_allows_only_supported_reversal() {
        let mut state = state();
        state.bluetooth_pending = Some(false);
        let view = state.connection(Connection::Bluetooth);
        assert_eq!((view.confirmed, view.pending, view.enabled), (Some(true), Some(false), true));
        assert_eq!(state.connection_action(Connection::Bluetooth), Some(DrawerEvent::Bluetooth(true)));
        state.bluetooth_pending = Some(true);
        assert_eq!(state.connection_action(Connection::Bluetooth), None);
        state.bluetooth_pending = None;
        state.bluetooth = None;
        assert_eq!(state.connection(Connection::Bluetooth).confirmed, None);
        assert_eq!(state.connection_action(Connection::Bluetooth), None);
    }

    #[test]
    fn ssh_stop_survives_missing_prerequisites_and_start_requires_confirmed_radio() {
        let mut state = state();
        assert_eq!(state.connection_action(Connection::Ssh), Some(DrawerEvent::Ssh(true)));
        state.wifi = None;
        assert_eq!(state.connection_action(Connection::Ssh), None);
        state.ssh.running = true;
        state.ssh.unavailable = Some("SSH binary unavailable");
        assert_eq!(state.connection_action(Connection::Ssh), Some(DrawerEvent::Ssh(false)));
        state.ssh.hostname = Some("reader".into());
        assert_eq!(state.connection(Connection::Ssh).detail, "reader.local:2222");
        state.ssh_pending = Some(false);
        assert_eq!(state.connection_action(Connection::Ssh), None);
        assert_eq!(state.connection(Connection::Ssh).confirmed, Some(true));
    }
}
