//! CarbitLink, QDLink, ADB-over-AOA, Mirror, PXC, SocketTransport, CarHello, NearbyDevices, and CarSession.

pub mod adb;
pub mod car_hello;
pub mod car_session;
pub mod mirror;
pub mod nearby;
pub mod pxc;
pub mod qd;
pub mod qd_wifi;
pub mod socket_transport;

pub use adb::{AdbHandshakeProbe, AdbTransport};
pub use car_hello::CarHello;
pub use car_session::{CarScreen, CarScreenInfo, CarSession, CarSessionCallbacks, DeviceInfo};
pub use mirror::{
    BytesLogger, CaptureConfig, HexPreviewFn, MirrorControlChannel, MirrorDataChannel, MirrorHost,
    MirrorStream, ReqFramer, StreamHandler, StreamRouter, ACTION_DOWN, ACTION_MOVE, ACTION_UP,
};
pub use nearby::{find_car, is_car_type, list_order, CarMatch, NearbyDevice, RememberedCar};
pub use pxc::PxcChannel;
pub use qd::{QdBin, QdFrames, QdReader, QdTransport};
pub use qd_wifi::QdWifiTransport;
pub use socket_transport::{accepts_interface, total_accepted, CarTransport, SocketTransport};
