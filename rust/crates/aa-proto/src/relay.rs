//! Spare-phone wireless relay protocol & discovery for USB-only head units.
//!
//! When the car head unit has no Wi-Fi (e.g., Egypt 12.3" Geely Emgrand Luxury 2027),
//! an old spare Android phone stays plugged into the car's USB port (`Car Dongle` mode),
//! discovers the main phone over the mobile hotspot / Wi-Fi LAN (UDP `18528`),
//! authenticates with a 4-digit pairing PIN (`SHA-256` constant-time digest check over
//! TCP `18527`), and tunnels Android Auto's TLSv1.2 TCP session directly from the main
//! phone (`Pocket Relay` mode) straight into the car.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

pub const RELAY_TCP_PORT: u16 = 18527;
pub const RELAY_UDP_PORT: u16 = 18528;
pub const RELAY_MAGIC: &[u8; 8] = b"RAA_RLY1";
pub const DISCOVER_REQ: &[u8] = b"RAA_DISCOVER_V1";
pub const HOST_PREFIX: &str = "RAA_HOST_V1";

const RESP_OK: &[u8; 4] = b"OK\0\0";
const RESP_BAD_PIN: &[u8; 4] = b"BADP";
const RESP_NO_AA: &[u8; 4] = b"NOAA";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayHostInfo {
    pub ip: String,
    pub port: u16,
    pub aa_ready: bool,
    pub name: String,
}

#[derive(Debug, thiserror::Error)]
pub enum RelayError {
    #[error("relay pairing PIN rejected")]
    BadPin,
    #[error("main phone Android Auto server is not running")]
    NoAaServer,
    #[error("relay protocol error: {0}")]
    Protocol(String),
    #[error("relay I/O error: {0}")]
    Io(#[from] io::Error),
}

pub fn pin_digest(pin: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"rustAAbridge-relay-v1:");
    hasher.update(pin.trim().as_bytes());
    let out = hasher.finalize();
    let mut bytes = [0u8; 32];
    bytes.copy_from_slice(&out);
    bytes
}

fn ct_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for i in 0..32 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

pub fn format_host_reply(tcp_port: u16, aa_ready: bool, device_name: &str) -> Vec<u8> {
    let safe_name: String = device_name
        .chars()
        .map(|c| match c {
            '|' | '\r' | '\n' => ' ',
            _ => c,
        })
        .take(48)
        .collect();
    let ready_flag = if aa_ready { 1 } else { 0 };
    format!("{HOST_PREFIX}|{tcp_port}|{ready_flag}|{}", safe_name.trim()).into_bytes()
}

pub fn parse_host_reply(data: &[u8], sender_ip: IpAddr) -> Option<RelayHostInfo> {
    let text = std::str::from_utf8(data).ok()?.trim();
    let mut parts = text.splitn(4, '|');
    let magic = parts.next()?;
    if magic != HOST_PREFIX {
        return None;
    }
    let port = parts.next()?.parse::<u16>().ok().filter(|&p| p > 0)?;
    let ready_raw = parts.next()?;
    let aa_ready = ready_raw == "1";
    let name = parts.next().unwrap_or("Main Phone").trim();
    Some(RelayHostInfo {
        ip: sender_ip.to_string(),
        port,
        aa_ready,
        name: if name.is_empty() {
            "Main Phone".to_string()
        } else {
            name.to_string()
        },
    })
}

pub fn client_handshake(stream: &mut TcpStream, pin: &str) -> Result<(), RelayError> {
    let digest = pin_digest(pin);
    let mut req = [0u8; 40];
    req[..8].copy_from_slice(RELAY_MAGIC);
    req[8..40].copy_from_slice(&digest);
    stream.write_all(&req)?;
    stream.flush()?;

    let mut resp = [0u8; 4];
    stream.read_exact(&mut resp)?;
    if &resp == RESP_OK {
        Ok(())
    } else if &resp == RESP_BAD_PIN {
        Err(RelayError::BadPin)
    } else if &resp == RESP_NO_AA {
        Err(RelayError::NoAaServer)
    } else {
        Err(RelayError::Protocol(format!("unexpected reply {:?}", resp)))
    }
}

pub trait RelayHostCallbacks: Send + Sync + 'static {
    fn log(&self, line: &str);
    fn is_aa_server_running(&self) -> bool;
    fn on_needs_aa_server(&self);
    fn on_client_connected(&self, peer: &str);
    fn on_client_disconnected(&self, peer: &str);
    fn on_bad_pin(&self, peer: &str);
}

pub struct RelayHost {
    running: AtomicBool,
    expected_digest: [u8; 32],
    aa_target_port: u16,
    device_name: String,
    bound_tcp_port: AtomicU16,
    bound_udp_port: AtomicU16,
    active_clients: AtomicUsize,
    callbacks: Arc<dyn RelayHostCallbacks>,
}

impl RelayHost {
    pub fn start(
        pin: &str,
        device_name: impl Into<String>,
        tcp_port: u16,
        udp_port: u16,
        aa_target_port: u16,
        callbacks: Arc<dyn RelayHostCallbacks>,
    ) -> io::Result<Arc<Self>> {
        let tcp_listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, tcp_port)))?;
        tcp_listener.set_nonblocking(true)?;
        let actual_tcp = tcp_listener.local_addr()?.port();

        let udp_socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, udp_port)))?;
        udp_socket.set_read_timeout(Some(Duration::from_millis(250)))?;
        let actual_udp = udp_socket.local_addr()?.port();

        let host = Arc::new(Self {
            running: AtomicBool::new(true),
            expected_digest: pin_digest(pin),
            aa_target_port,
            device_name: device_name.into(),
            bound_tcp_port: AtomicU16::new(actual_tcp),
            bound_udp_port: AtomicU16::new(actual_udp),
            active_clients: AtomicUsize::new(0),
            callbacks,
        });

        host.callbacks.log(&format!(
            "Pocket relay listening tcp=0.0.0.0:{actual_tcp} udp=0.0.0.0:{actual_udp}"
        ));

        let udp_host = Arc::clone(&host);
        let _ = std::thread::Builder::new()
            .name("RelayHost-udp".to_string())
            .spawn(move || udp_host.udp_loop(udp_socket));

        let tcp_host = Arc::clone(&host);
        let _ = std::thread::Builder::new()
            .name("RelayHost-tcp".to_string())
            .spawn(move || tcp_host.accept_loop(tcp_listener));

        Ok(host)
    }

    pub fn stop(&self) {
        if self.running.swap(false, Ordering::SeqCst) {
            self.callbacks.log("Pocket relay stopped");
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn is_client_connected(&self) -> bool {
        self.active_clients.load(Ordering::SeqCst) > 0
    }

    pub fn bound_tcp_port(&self) -> u16 {
        self.bound_tcp_port.load(Ordering::SeqCst)
    }

    pub fn bound_udp_port(&self) -> u16 {
        self.bound_udp_port.load(Ordering::SeqCst)
    }

    fn udp_loop(&self, socket: UdpSocket) {
        let mut buf = [0u8; 256];
        while self.running.load(Ordering::SeqCst) {
            match socket.recv_from(&mut buf) {
                Ok((n, src)) => {
                    if buf[..n].starts_with(DISCOVER_REQ) {
                        let reply = format_host_reply(
                            self.bound_tcp_port(),
                            self.callbacks.is_aa_server_running(),
                            &self.device_name,
                        );
                        let _ = socket.send_to(&reply, src);
                    }
                }
                Err(ref e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) => {}
                Err(e) => {
                    if self.running.load(Ordering::SeqCst) {
                        self.callbacks.log(&format!("Relay UDP error: {e}"));
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }

    fn accept_loop(self: &Arc<Self>, listener: TcpListener) {
        while self.running.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, addr)) => {
                    let me = Arc::clone(self);
                    let peer = addr.ip().to_string();
                    let _ = std::thread::Builder::new()
                        .name("RelayHost-client".to_string())
                        .spawn(move || me.handle_client(stream, &peer));
                }
                Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => {
                    if self.running.load(Ordering::SeqCst) {
                        self.callbacks.log(&format!("Relay TCP accept error: {e}"));
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }

    fn connect_local_aa(&self) -> Option<TcpStream> {
        let aa_addr = SocketAddr::from((Ipv4Addr::LOCALHOST, self.aa_target_port));
        let mut notified = false;
        for attempt in 0..7 {
            if !self.running.load(Ordering::SeqCst) {
                return None;
            }
            if let Ok(s) = TcpStream::connect_timeout(&aa_addr, Duration::from_millis(800)) {
                let _ = s.set_nodelay(true);
                return Some(s);
            }
            if !notified {
                notified = true;
                self.callbacks.on_needs_aa_server();
            }
            if attempt < 6 {
                std::thread::sleep(Duration::from_millis(400));
            }
        }
        None
    }

    fn handle_client(self: &Arc<Self>, mut client: TcpStream, peer: &str) {
        let _ = client.set_nodelay(true);
        let _ = client.set_read_timeout(Some(Duration::from_secs(4)));

        let mut req = [0u8; 40];
        if let Err(e) = client.read_exact(&mut req) {
            self.callbacks
                .log(&format!("Relay handshake read failed from {peer}: {e}"));
            return;
        }
        if &req[..8] != RELAY_MAGIC {
            self.callbacks.log(&format!("Relay bad magic from {peer}"));
            let _ = client.write_all(RESP_BAD_PIN);
            return;
        }
        let mut got = [0u8; 32];
        got.copy_from_slice(&req[8..40]);
        if !ct_eq(&self.expected_digest, &got) {
            self.callbacks
                .log(&format!("Relay rejected wrong PIN from {peer}"));
            self.callbacks.on_bad_pin(peer);
            let _ = client.write_all(RESP_BAD_PIN);
            let _ = client.flush();
            return;
        }

        let Some(mut aa) = self.connect_local_aa() else {
            self.callbacks.log(&format!(
                "Relay authenticated {peer}, but 127.0.0.1:{} is not listening",
                self.aa_target_port
            ));
            let _ = client.write_all(RESP_NO_AA);
            let _ = client.flush();
            return;
        };

        if client
            .write_all(RESP_OK)
            .and_then(|_| client.flush())
            .is_err()
        {
            return;
        }
        let _ = client.set_read_timeout(Some(Duration::from_millis(500)));
        let _ = aa.set_read_timeout(Some(Duration::from_millis(500)));

        self.active_clients.fetch_add(1, Ordering::SeqCst);
        self.callbacks.on_client_connected(peer);
        self.callbacks
            .log(&format!("Relay tunnel active for {peer}"));

        let done = Arc::new(AtomicBool::new(false));
        let Ok(mut client_w) = client.try_clone() else {
            self.active_clients.fetch_sub(1, Ordering::SeqCst);
            self.callbacks.on_client_disconnected(peer);
            return;
        };
        let Ok(mut aa_r) = aa.try_clone() else {
            self.active_clients.fetch_sub(1, Ordering::SeqCst);
            self.callbacks.on_client_disconnected(peer);
            return;
        };

        let me_down = Arc::clone(self);
        let done_down = Arc::clone(&done);
        let down = std::thread::Builder::new()
            .name("Relay-aa-to-car".to_string())
            .spawn(move || {
                pump_stream(&mut aa_r, &mut client_w, &me_down.running, &done_down);
                done_down.store(true, Ordering::SeqCst);
                let _ = client_w.shutdown(Shutdown::Both);
                let _ = aa_r.shutdown(Shutdown::Both);
            });

        pump_stream(&mut client, &mut aa, &self.running, &done);
        done.store(true, Ordering::SeqCst);
        let _ = client.shutdown(Shutdown::Both);
        let _ = aa.shutdown(Shutdown::Both);
        if let Ok(h) = down {
            let _ = h.join();
        }

        self.active_clients.fetch_sub(1, Ordering::SeqCst);
        self.callbacks.on_client_disconnected(peer);
        self.callbacks
            .log(&format!("Relay tunnel closed for {peer}"));
    }
}

fn pump_stream(
    src: &mut TcpStream,
    dst: &mut TcpStream,
    host_running: &AtomicBool,
    tunnel_done: &AtomicBool,
) {
    let mut buf = [0u8; 32 * 1024];
    while host_running.load(Ordering::SeqCst) && !tunnel_done.load(Ordering::SeqCst) {
        match src.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if dst.write_all(&buf[..n]).is_err() {
                    break;
                }
            }
            Err(ref e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) => {}
            Err(_) => break,
        }
    }
}

pub fn discover_relay_host(
    gateway_hint: Option<&str>,
    saved_ip: Option<&str>,
    udp_port: u16,
    timeout_ms: u64,
) -> Option<RelayHostInfo> {
    let sock = UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))).ok()?;
    let _ = sock.set_broadcast(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));

    let mut targets: Vec<SocketAddr> = Vec::new();
    let mut push_ip = |ip: Ipv4Addr| {
        let addr = SocketAddr::from((ip, udp_port));
        if !targets.contains(&addr) {
            targets.push(addr);
        }
    };

    if let Some(gw) = gateway_hint.and_then(|s| s.trim().parse::<Ipv4Addr>().ok()) {
        push_ip(gw);
        let oct = gw.octets();
        push_ip(Ipv4Addr::new(oct[0], oct[1], oct[2], 255));
    }
    if let Some(saved) = saved_ip.and_then(|s| s.trim().parse::<Ipv4Addr>().ok()) {
        push_ip(saved);
    }
    push_ip(Ipv4Addr::BROADCAST);

    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(200));
    let mut next_probe = Instant::now();
    let mut buf = [0u8; 256];

    while Instant::now() < deadline {
        if Instant::now() >= next_probe {
            for target in &targets {
                let _ = sock.send_to(DISCOVER_REQ, *target);
            }
            next_probe = Instant::now() + Duration::from_millis(400);
        }
        if let Ok((n, src)) = sock.recv_from(&mut buf) {
            if let Some(info) = parse_host_reply(&buf[..n], src.ip()) {
                return Some(info);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeRelayCallbacks {
        aa_running: AtomicBool,
        needs_aa: AtomicUsize,
        connected: Mutex<Vec<String>>,
        disconnected: Mutex<Vec<String>>,
        bad_pins: Mutex<Vec<String>>,
    }

    impl RelayHostCallbacks for FakeRelayCallbacks {
        fn log(&self, _line: &str) {}
        fn is_aa_server_running(&self) -> bool {
            self.aa_running.load(Ordering::SeqCst)
        }
        fn on_needs_aa_server(&self) {
            self.needs_aa.fetch_add(1, Ordering::SeqCst);
        }
        fn on_client_connected(&self, peer: &str) {
            self.connected.lock().unwrap().push(peer.to_string());
        }
        fn on_client_disconnected(&self, peer: &str) {
            self.disconnected.lock().unwrap().push(peer.to_string());
        }
        fn on_bad_pin(&self, peer: &str) {
            self.bad_pins.lock().unwrap().push(peer.to_string());
        }
    }

    #[test]
    fn pin_digest_and_ct_eq() {
        let a = pin_digest("1234");
        let b = pin_digest(" 1234 ");
        let c = pin_digest("9999");
        assert!(ct_eq(&a, &b));
        assert!(!ct_eq(&a, &c));
    }

    #[test]
    fn host_reply_format_and_parse() {
        let raw = format_host_reply(18527, true, "Pixel|Main\nPhone");
        let parsed = parse_host_reply(&raw, IpAddr::V4(Ipv4Addr::new(192, 168, 43, 1))).unwrap();
        assert_eq!(parsed.ip, "192.168.43.1");
        assert_eq!(parsed.port, 18527);
        assert!(parsed.aa_ready);
        assert_eq!(parsed.name, "Pixel Main Phone");
        assert!(parse_host_reply(b"BAD", IpAddr::V4(Ipv4Addr::LOCALHOST)).is_none());
    }

    #[test]
    fn relay_host_valid_pin_tunnels_bytes() {
        let echo_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let aa_port = echo_listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = echo_listener.accept() {
                let mut buf = [0u8; 64];
                if let Ok(n) = s.read(&mut buf) {
                    let _ = s.write_all(&buf[..n]);
                    let _ = s.flush();
                }
            }
        });

        let cb = Arc::new(FakeRelayCallbacks::default());
        cb.aa_running.store(true, Ordering::SeqCst);
        let host =
            RelayHost::start("4821", "Main Phone", 0, 0, aa_port, Arc::clone(&cb) as _).unwrap();

        let mut client = TcpStream::connect(SocketAddr::from((
            Ipv4Addr::LOCALHOST,
            host.bound_tcp_port(),
        )))
        .unwrap();
        client_handshake(&mut client, "4821").unwrap();
        client.write_all(b"ping-aa-tunnel").unwrap();
        client.flush().unwrap();

        let mut reply = [0u8; 14];
        client.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"ping-aa-tunnel");

        drop(client);
        std::thread::sleep(Duration::from_millis(80));
        host.stop();
        assert_eq!(cb.connected.lock().unwrap().len(), 1);
    }

    #[test]
    fn relay_host_rejects_bad_pin() {
        let cb = Arc::new(FakeRelayCallbacks::default());
        let host = RelayHost::start("4821", "Main", 0, 0, 1, Arc::clone(&cb) as _).unwrap();
        let mut client = TcpStream::connect(SocketAddr::from((
            Ipv4Addr::LOCALHOST,
            host.bound_tcp_port(),
        )))
        .unwrap();
        let err = client_handshake(&mut client, "0000").unwrap_err();
        assert!(matches!(err, RelayError::BadPin));
        host.stop();
        assert_eq!(cb.bad_pins.lock().unwrap().len(), 1);
    }

    #[test]
    fn relay_host_reports_no_aa_server() {
        let tmp = TcpListener::bind("127.0.0.1:0").unwrap();
        let unused_port = tmp.local_addr().unwrap().port();
        drop(tmp);

        let cb = Arc::new(FakeRelayCallbacks::default());
        let host =
            RelayHost::start("4821", "Main", 0, 0, unused_port, Arc::clone(&cb) as _).unwrap();
        let mut client = TcpStream::connect(SocketAddr::from((
            Ipv4Addr::LOCALHOST,
            host.bound_tcp_port(),
        )))
        .unwrap();
        let err = client_handshake(&mut client, "4821").unwrap_err();
        assert!(matches!(err, RelayError::NoAaServer));
        assert!(cb.needs_aa.load(Ordering::SeqCst) >= 1);
        host.stop();
    }

    #[test]
    fn relay_udp_discovery_finds_host_on_loopback() {
        let cb = Arc::new(FakeRelayCallbacks::default());
        cb.aa_running.store(true, Ordering::SeqCst);
        let host = RelayHost::start("7777", "PocketPixel", 0, 0, 5277, cb).unwrap();
        let info =
            discover_relay_host(Some("127.0.0.1"), None, host.bound_udp_port(), 1_500).unwrap();
        assert_eq!(info.port, host.bound_tcp_port());
        assert!(info.aa_ready);
        assert_eq!(info.name, "PocketPixel");
        host.stop();
    }
}
