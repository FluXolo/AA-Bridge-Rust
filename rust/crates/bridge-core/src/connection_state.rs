//! Process-wide connection state (`ConnectionState.kt`).

use std::sync::{Arc, Mutex};

use carlink_proto::nearby::{NearbyDevice, RememberedCar};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(i32)]
pub enum ConnectionPhase {
    Disconnected = 0,
    Attached = 1,
    Sniffing = 2,
    Streaming = 3,
    Reconnecting = 4,
    Error = 5,
}

impl ConnectionPhase {
    pub fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::Disconnected),
            1 => Some(Self::Attached),
            2 => Some(Self::Sniffing),
            3 => Some(Self::Streaming),
            4 => Some(Self::Reconnecting),
            5 => Some(Self::Error),
            _ => None,
        }
    }

    pub fn is_car_connected(self) -> bool {
        matches!(self, Self::Attached | Self::Streaming | Self::Reconnecting)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(i32)]
pub enum CarLink {
    None = 0,
    Cable = 1,
    Wireless = 2,
}

impl CarLink {
    pub fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::None),
            1 => Some(Self::Cable),
            2 => Some(Self::Wireless),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(i32)]
pub enum WirelessPhase {
    Idle = 0,
    Searching = 1,
    Connecting = 2,
    NotFound = 3,
    Failed = 4,
    Reconnecting = 5,
    WifiOff = 6,
}

impl WirelessPhase {
    pub fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::Idle),
            1 => Some(Self::Searching),
            2 => Some(Self::Connecting),
            3 => Some(Self::NotFound),
            4 => Some(Self::Failed),
            5 => Some(Self::Reconnecting),
            6 => Some(Self::WifiOff),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionSnapshot {
    pub phase: ConnectionPhase,
    pub accessory_manufacturer: Option<String>,
    pub accessory_model: Option<String>,
    pub bytes_read: i64,
    pub bytes_written: i64,
    pub last_error: Option<String>,
    pub reconnect_attempts: i32,
    pub car_name: Option<String>,
    pub link: CarLink,
    pub wireless: WirelessPhase,
    pub suggestion: Option<NearbyDevice>,
    pub target: Option<RememberedCar>,
}

impl Default for ConnectionSnapshot {
    fn default() -> Self {
        Self {
            phase: ConnectionPhase::Disconnected,
            accessory_manufacturer: None,
            accessory_model: None,
            bytes_read: 0,
            bytes_written: 0,
            last_error: None,
            reconnect_attempts: 0,
            car_name: None,
            link: CarLink::None,
            wireless: WirelessPhase::Idle,
            suggestion: None,
            target: None,
        }
    }
}

type Listener = Arc<dyn Fn(&ConnectionSnapshot) + Send + Sync>;
type HolderState = (ConnectionSnapshot, Vec<(u64, Listener)>, u64);

pub struct ConnectionStateHolder {
    inner: Mutex<HolderState>,
}

impl Default for ConnectionStateHolder {
    fn default() -> Self {
        Self::new()
    }
}

impl ConnectionStateHolder {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new((ConnectionSnapshot::default(), Vec::new(), 1)),
        }
    }

    pub fn snapshot(&self) -> ConnectionSnapshot {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .0
            .clone()
    }

    pub fn update<F: FnOnce(ConnectionSnapshot) -> ConnectionSnapshot>(
        &self,
        transform: F,
    ) -> ConnectionSnapshot {
        let (snap, listeners) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.0 = transform(g.0.clone());
            (
                g.0.clone(),
                g.1.iter().map(|(_, l)| Arc::clone(l)).collect::<Vec<_>>(),
            )
        };
        for l in listeners {
            l(&snap);
        }
        snap
    }

    pub fn add_listener(&self, listener: Listener) -> u64 {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let id = g.2;
        g.2 += 1;
        g.1.push((id, listener));
        id
    }

    pub fn remove_listener(&self, id: u64) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.1.retain(|(lid, _)| *lid != id);
    }
}
