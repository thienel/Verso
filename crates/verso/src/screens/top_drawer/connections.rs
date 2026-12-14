//! One truthful presentation/action projection for Connections and individual
//! network widgets and Settings. Actual hardware confirmation is separate
//! from radio intent, policy, network association and request identity.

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
                detail: {
                    let detail = if self.wifi_recovery == Some(false) {
                        "Stopping affected services…"
                    } else if self.wifi_recovery == Some(true) {
                        "Recovering Wi-Fi… Tap to stop."
                    } else if self.wifi_pending == Some(true) {
                        "Turning on…"
                    } else if self.wifi_pending == Some(false) {
                        "Turning off…"
                    } else if self.wifi.is_none() {
                        if self.probing {
                            "Unknown · checking…"
                        } else {
                            self.wifi_failure.unwrap_or("Unknown · radio reading failed")
                        }
                    } else {
                        self.wifi_failure.unwrap_or_default()
                    };
                    if self.wifi_pending.is_none() && self.wifi.is_none() && !detail.starts_with("Unknown") {
                        format!("Unknown · {detail}")
                    } else {
                        detail.into()
                    }
                },
                enabled: self.wifi_recovery == Some(true)
                    || (self.wifi_recovery.is_none() && self.wifi_pending.is_none() && self.wifi.is_some()),
                unavailable: false,
            },
            Connection::Bluetooth => {
                let detail = match self.bluetooth_pending {
                    Some(false) if self.bluetooth_reversible => "Turning off… Tap to keep on.",
                    Some(false) => "Turning off…",
                    Some(true) if self.bluetooth_restoring => "Restoring Bluetooth…",
                    Some(true) => "Turning on…",
                    None if self.bluetooth.is_none() && self.probing => "Unknown · checking…",
                    None if self.bluetooth.is_none() => "Unknown",
                    None => "",
                };
                ConnectionView {
                    confirmed: self.bluetooth,
                    pending: self.bluetooth_pending,
                    detail: detail.into(),
                    enabled: (self.bluetooth_pending == Some(false) && self.bluetooth_reversible)
                        || (self.bluetooth_pending.is_none() && self.bluetooth.is_some()),
                    unavailable: false,
                }
            }
            Connection::Ssh => {
                let detail = match self.ssh_pending {
                    Some(true) => "Starting…".into(),
                    Some(false) => "Stopping…".into(),
                    None if !self.ssh.known => "Unknown · SSH process ownership".into(),
                    None if self.ssh.running => self
                        .ssh
                        .hostname
                        .as_ref()
                        .map(|name| format!("{name}.local:{}", ssh::PORT))
                        .or_else(|| self.ssh.address.as_ref().map(|address| format!("{address}:{}", ssh::PORT)))
                        .unwrap_or_default(),
                    None if self.ssh.unavailable.is_some() => self.ssh.unavailable.unwrap_or_default().into(),
                    None if self.wifi != Some(true) && !self.wifi_auto => "Requires joined Wi-Fi".into(),
                    None => String::new(),
                };
                let unavailable = self.ssh.known
                    && !self.ssh.running
                    && (self.ssh.unavailable.is_some() || (self.wifi != Some(true) && !self.wifi_auto));
                ConnectionView {
                    confirmed: self.ssh.known.then_some(self.ssh.running),
                    pending: self.ssh_pending,
                    detail,
                    enabled: self.ssh_pending.is_none()
                        && self.ssh.known
                        && (self.ssh.running || (!unavailable && self.wifi_pending.is_none())),
                    unavailable,
                }
            }
        }
    }

    /// Owner-approved compact Drawer diagnostics keep the complete actionable
    /// reason in Settings and incumbent contextual feedback, without ellipsis.
    pub fn connection_panel_detail(&self, connection: Connection) -> String {
        let view = self.connection(connection);
        if connection != Connection::Wifi || view.pending.is_some() {
            return view.detail;
        }
        for summary in [
            "File transfer cleanup failed.",
            "SSH didn't stop.",
            "Requests still active.",
            "Wi-Fi Off not confirmed.",
            "Wi-Fi recovery failed.",
            "Wi-Fi did not join.",
            "Wi-Fi lost again.",
        ] {
            if view.detail.contains(summary) {
                return if view.confirmed.is_none() { format!("Unknown · {summary}") } else { summary.into() };
            }
        }
        view.detail
    }

    /// Both grouped and individual controls call this guard against the same
    /// snapshot. Worker guards check again before accepting actual work.
    pub fn connection_action(&self, connection: Connection) -> Option<DrawerEvent> {
        let view = self.connection(connection);
        if !view.enabled {
            return None;
        }
        match connection {
            Connection::Wifi => {
                Some(DrawerEvent::Wifi(if self.wifi_recovery == Some(true) { false } else { !self.wifi? }))
            }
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
            wifi_operation: 0,
            wifi_failure: None,
            wifi_joined: None,
            wifi_recovery: None,
            bluetooth_reversible: true,
            bluetooth_restoring: false,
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
        assert_eq!(state.connection_action(Connection::Wifi), Some(DrawerEvent::Wifi(false)));
        assert!(!state.connection(Connection::Wifi).unavailable);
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
        state.bluetooth_reversible = false;
        assert_eq!(state.connection_action(Connection::Bluetooth), None);
        assert_eq!(state.connection(Connection::Bluetooth).detail, "Turning off…");
        state.bluetooth_reversible = true;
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
        assert_eq!(
            state.connection_action(Connection::Ssh),
            Some(DrawerEvent::Ssh(true)),
            "Automatic may establish joined Wi-Fi for a new request"
        );
        state.wifi_auto = false;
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
