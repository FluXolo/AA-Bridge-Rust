//! UI state machine and setup progress (`AppState.kt` + `AndroidAutoServer.shouldAutoOpen`).

use carlink_proto::car_session::CarScreen;
use carlink_proto::nearby::RememberedCar;

use crate::connection_state::{CarLink, ConnectionSnapshot, WirelessPhase};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum HomeState {
    Ready = 0,
    NeedsTap = 1,
    Connected = 2,
    Searching = 3,
    Connecting = 4,
    NotFound = 5,
    WifiOff = 6,
}

pub fn home_state(server_running: bool, car_connected: bool, wireless: WirelessPhase) -> HomeState {
    if !server_running {
        HomeState::NeedsTap
    } else if car_connected {
        HomeState::Connected
    } else {
        match wireless {
            WirelessPhase::Searching | WirelessPhase::Reconnecting => HomeState::Searching,
            WirelessPhase::Connecting => HomeState::Connecting,
            WirelessPhase::NotFound | WirelessPhase::Failed => HomeState::NotFound,
            WirelessPhase::WifiOff => HomeState::WifiOff,
            WirelessPhase::Idle => HomeState::Ready,
        }
    }
}

pub fn car_to_retry(
    snapshot: &ConnectionSnapshot,
    remembered: Option<&RememberedCar>,
) -> Option<RememberedCar> {
    snapshot.target.clone().or_else(|| remembered.cloned())
}

pub fn should_auto_connect(snapshot: &ConnectionSnapshot, has_remembered_car: bool) -> bool {
    has_remembered_car
        && snapshot.link == CarLink::None
        && !snapshot.phase.is_car_connected()
        && matches!(
            snapshot.wireless,
            WirelessPhase::Idle
                | WirelessPhase::NotFound
                | WirelessPhase::Failed
                | WirelessPhase::WifiOff
        )
}

pub fn is_repeated_attach(redelivered: bool, snapshot: &ConnectionSnapshot) -> bool {
    redelivered && snapshot.link == CarLink::Cable
}

pub fn should_auto_open_aa_server(screen: CarScreen, server_running: bool) -> bool {
    server_running && matches!(screen, CarScreen::Waiting | CarScreen::NotResponding)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetupProgress {
    pub permissions_granted: bool,
    pub dev_mode_confirmed: bool,
    pub server_running: bool,
    pub car_connected_once: bool,
}

impl SetupProgress {
    pub fn current_step(&self) -> i32 {
        if !self.permissions_granted {
            1
        } else if !(self.dev_mode_confirmed || self.server_running) {
            2
        } else if !self.server_running {
            3
        } else if !self.car_connected_once {
            4
        } else {
            5
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection_state::ConnectionPhase;

    #[test]
    fn home_states() {
        assert_eq!(
            HomeState::NeedsTap,
            home_state(false, false, WirelessPhase::Idle)
        );
        assert_eq!(
            HomeState::NeedsTap,
            home_state(false, true, WirelessPhase::Idle)
        );
        assert_eq!(
            HomeState::Ready,
            home_state(true, false, WirelessPhase::Idle)
        );
        assert_eq!(
            HomeState::Connected,
            home_state(true, true, WirelessPhase::Idle)
        );
    }

    #[test]
    fn setup_steps() {
        assert_eq!(
            1,
            SetupProgress {
                permissions_granted: false,
                dev_mode_confirmed: false,
                server_running: false,
                car_connected_once: false
            }
            .current_step()
        );
        assert_eq!(
            2,
            SetupProgress {
                permissions_granted: true,
                dev_mode_confirmed: false,
                server_running: false,
                car_connected_once: false
            }
            .current_step()
        );
        assert_eq!(
            3,
            SetupProgress {
                permissions_granted: true,
                dev_mode_confirmed: true,
                server_running: false,
                car_connected_once: false
            }
            .current_step()
        );
        assert_eq!(
            4,
            SetupProgress {
                permissions_granted: true,
                dev_mode_confirmed: false,
                server_running: true,
                car_connected_once: false
            }
            .current_step()
        );
        assert_eq!(
            5,
            SetupProgress {
                permissions_granted: true,
                dev_mode_confirmed: false,
                server_running: true,
                car_connected_once: true
            }
            .current_step()
        );
    }

    #[test]
    fn wireless_home_states() {
        assert_eq!(
            HomeState::NeedsTap,
            home_state(false, false, WirelessPhase::Searching)
        );
        assert_eq!(
            HomeState::Searching,
            home_state(true, false, WirelessPhase::Searching)
        );
        assert_eq!(
            HomeState::Searching,
            home_state(true, false, WirelessPhase::Reconnecting)
        );
        assert_eq!(
            HomeState::Connecting,
            home_state(true, false, WirelessPhase::Connecting)
        );
        assert_eq!(
            HomeState::NotFound,
            home_state(true, false, WirelessPhase::NotFound)
        );
        assert_eq!(
            HomeState::NotFound,
            home_state(true, false, WirelessPhase::Failed)
        );
        assert_eq!(
            HomeState::WifiOff,
            home_state(true, false, WirelessPhase::WifiOff)
        );
        assert_eq!(
            HomeState::Connected,
            home_state(true, true, WirelessPhase::Idle)
        );
    }

    #[test]
    fn auto_connect_only_when_idle() {
        let idle = ConnectionSnapshot::default();
        assert!(should_auto_connect(&idle, true));
        assert!(should_auto_connect(
            &ConnectionSnapshot {
                wireless: WirelessPhase::NotFound,
                ..idle.clone()
            },
            true
        ));
        assert!(!should_auto_connect(&idle, false));
        assert!(!should_auto_connect(
            &ConnectionSnapshot {
                link: CarLink::Cable,
                ..idle.clone()
            },
            true
        ));
        assert!(!should_auto_connect(
            &ConnectionSnapshot {
                link: CarLink::Wireless,
                wireless: WirelessPhase::Searching,
                ..idle.clone()
            },
            true
        ));
        assert!(!should_auto_connect(
            &ConnectionSnapshot {
                wireless: WirelessPhase::Connecting,
                ..idle
            },
            true
        ));
    }

    #[test]
    fn repeated_plug_in_event_leaves_running_cable_session_alone() {
        let cable = ConnectionSnapshot {
            link: CarLink::Cable,
            ..Default::default()
        };
        assert!(is_repeated_attach(true, &cable));
        assert!(!is_repeated_attach(false, &cable));
        assert!(!is_repeated_attach(true, &ConnectionSnapshot::default()));
    }

    #[test]
    fn auto_connect_never_beside_a_cable_session() {
        let cable_after_retry = ConnectionSnapshot {
            phase: ConnectionPhase::Streaming,
            ..Default::default()
        };
        assert!(!should_auto_connect(&cable_after_retry, true));
    }

    #[test]
    fn retries_the_car_the_service_was_looking_for() {
        let picked = RememberedCar {
            name: "Car B".into(),
            address: "02:bb:bb:bb:bb:bb".into(),
        };
        let remembered = RememberedCar {
            name: "Car A".into(),
            address: "02:aa:aa:aa:aa:aa".into(),
        };
        let snap = ConnectionSnapshot {
            target: Some(picked.clone()),
            ..Default::default()
        };
        assert_eq!(Some(picked), car_to_retry(&snap, Some(&remembered)));
        assert_eq!(
            Some(remembered.clone()),
            car_to_retry(&ConnectionSnapshot::default(), Some(&remembered))
        );
    }

    #[test]
    fn android_auto_server_should_auto_open() {
        assert!(!should_auto_open_aa_server(CarScreen::Closed, true));
        assert!(should_auto_open_aa_server(CarScreen::Waiting, true));
        assert!(!should_auto_open_aa_server(CarScreen::Waiting, false));
        assert!(should_auto_open_aa_server(CarScreen::NotResponding, true));
    }
}
