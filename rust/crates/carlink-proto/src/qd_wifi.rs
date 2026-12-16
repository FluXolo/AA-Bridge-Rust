//! Native wireless QDLink (Neusoft / SSPLink) discovery & TCP session transport.
//!
//! Works over 2.4 GHz Wi-Fi Hotspot, Car Wi-Fi, or Wi-Fi Direct without any modification
//! to the car's head unit:
//! 1. Listens on UDP `0.0.0.0:18463` for the car's `QDrive_SSPLink_UDP_MSG...Connect_Broadcast`.
//! 2. Binds a TCP server on a 5-digit port `P` (`10001..=65535`).
//! 3. Sends the exact 174-byte `Broadcast_ACK` from `:18463` back to `car_ip:18464` with `MirrorPort = P`.
//! 4. Accepts the car's TCP connection, enables `TCP_NODELAY`, and hands it to `QdTransport::new_wifi`
//!    with unpadded `5A5A` framing (`pad_512 = false`).

use std::io;
use std::net::{SocketAddr, TcpListener, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::mirror::{BytesLogger, MirrorHost};
use crate::qd::{PhoneDisplayInfo, QdTransport};
use crate::socket_transport::CarTransport;

pub const QDLINK_UDP_LISTEN_PORT: u16 = 18463;
pub const QDLINK_UDP_REPLY_PORT: u16 = 18464;
pub const QDLINK_UDP_MAGIC: &str = "QDrive_SSPLink_UDP_MSG";
pub const QDLINK_TCP_PORT_MIN: u16 = 10001;
pub const QDLINK_TCP_PORT_MAX: u16 = 65535;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QdBroadcastInfo {
    pub device_uuid: String,
    pub device_name: String,
}

/// Parses a Neusoft `QDrive_SSPLink_UDP_MSG...Connect_Broadcast...{...}` datagram tolerantly.
pub fn parse_connect_broadcast(data: &[u8]) -> Option<QdBroadcastInfo> {
    let text = std::str::from_utf8(data).ok()?;
    if !text.contains(QDLINK_UDP_MAGIC) || !text.contains("Connect_Broadcast") {
        return None;
    }

    let json_slice = text
        .get(49..)
        .and_then(extract_json_object)
        .or_else(|| extract_json_object(text))?;
    let val: Value = serde_json::from_str(json_slice).ok()?;

    let device_uuid = value_as_string(val.get("DeviceUUID"))?;
    let device_name = value_as_string(val.get("DeviceName")).unwrap_or_default();
    Some(QdBroadcastInfo {
        device_uuid,
        device_name,
    })
}

fn extract_json_object(s: &str) -> Option<&str> {
    let start = s.find('{')?;
    let end = s.rfind('}')?;
    (start <= end).then(|| &s[start..=end])
}

fn value_as_string(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Builds the exact Neusoft `Broadcast_ACK` packet (174 bytes when `mirror_port` is 5 digits).
pub fn build_broadcast_ack(mirror_port: u16) -> Vec<u8> {
    let json = format!(
        r#"{{"ControlPort":0,"MirrorPort":{mirror_port},"AudioPort":0,"OS":0,"DeviceName":"","DeviceUUID":"","DeviceFeature":{{"PassistMobileNum":""}}}}"#
    );
    let total = 45 + json.len();
    format!(
        "{QDLINK_UDP_MAGIC}{total:04X}0DBroadcast_ACK{:04X}{json}",
        json.len()
    )
    .into_bytes()
}

pub struct QdWifiTransport {
    udp_port: u16,
    reply_port: u16,
    bound_udp_port: AtomicU16,
    running: AtomicBool,
    display: PhoneDisplayInfo,
    host: Arc<dyn MirrorHost>,
    log: Arc<dyn Fn(&str) + Send + Sync>,
    log_bytes: BytesLogger,
    on_closed: Arc<dyn Fn(&str) + Send + Sync>,
    active_qd: Mutex<Option<Arc<QdTransport>>>,
}

impl QdWifiTransport {
    pub fn new(
        display: PhoneDisplayInfo,
        host: Arc<dyn MirrorHost>,
        log: Arc<dyn Fn(&str) + Send + Sync>,
        log_bytes: BytesLogger,
        on_closed: Box<dyn Fn(&str) + Send + Sync>,
    ) -> Arc<Self> {
        Self::with_ports(
            QDLINK_UDP_LISTEN_PORT,
            QDLINK_UDP_REPLY_PORT,
            display,
            host,
            log,
            log_bytes,
            on_closed,
        )
    }

    pub fn with_ports(
        udp_port: u16,
        reply_port: u16,
        display: PhoneDisplayInfo,
        host: Arc<dyn MirrorHost>,
        log: Arc<dyn Fn(&str) + Send + Sync>,
        log_bytes: BytesLogger,
        on_closed: Box<dyn Fn(&str) + Send + Sync>,
    ) -> Arc<Self> {
        Arc::new(Self {
            udp_port,
            reply_port,
            bound_udp_port: AtomicU16::new(0),
            running: AtomicBool::new(false),
            display,
            host,
            log,
            log_bytes,
            on_closed: Arc::from(on_closed),
            active_qd: Mutex::new(None),
        })
    }

    pub fn bound_udp_port(&self) -> u16 {
        self.bound_udp_port.load(Ordering::SeqCst)
    }

    pub fn start(self: &Arc<Self>) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("QdWifiTransport".to_string())
            .spawn(move || me.run());
    }

    fn run(self: &Arc<Self>) {
        let udp = match bind_reusable_udp(self.udp_port) {
            Ok(sock) => sock,
            Err(e) => {
                let msg = if e.kind() == io::ErrorKind::AddrInUse {
                    format!(
                        "QDLink Wi-Fi: UDP port {} is busy (force-stop stock QDLink app): {e}",
                        self.udp_port
                    )
                } else {
                    format!("QDLink Wi-Fi: failed to bind UDP {}: {e}", self.udp_port)
                };
                (self.log)(&msg);
                self.running.store(false, Ordering::SeqCst);
                (self.on_closed)(&msg);
                return;
            }
        };

        let local_udp = udp.local_addr().map_or(self.udp_port, |a| a.port());
        self.bound_udp_port.store(local_udp, Ordering::SeqCst);
        let _ = udp.set_read_timeout(Some(Duration::from_millis(500)));
        (self.log)(&format!(
            "QDLink Wi-Fi: listening on UDP 0.0.0.0:{local_udp} for car broadcast (2.4 GHz hotspot / Wi-Fi)"
        ));

        let mut buf = [0u8; 1024];
        while self.running.load(Ordering::SeqCst) {
            let (n, peer) = match udp.recv_from(&mut buf) {
                Ok(pair) => pair,
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(e) => {
                    let msg = format!("QDLink Wi-Fi UDP read error: {e}");
                    (self.log)(&msg);
                    if self.running.swap(false, Ordering::SeqCst) {
                        (self.on_closed)(&msg);
                    }
                    return;
                }
            };

            let Some(info) = parse_connect_broadcast(&buf[..n]) else {
                let preview_len = n.min(64);
                (self.log_bytes)("QDLink Wi-Fi: ignored UDP datagram", &buf[..preview_len]);
                continue;
            };

            (self.log)(&format!(
                "QDLink Wi-Fi: car '{name}' ({uuid}) discovered at {peer}",
                name = info.device_name,
                uuid = info.device_uuid
            ));
            let model = (!info.device_name.trim().is_empty()).then(|| info.device_name.clone());
            let id = (!info.device_uuid.trim().is_empty()).then(|| info.device_uuid.clone());
            self.host.on_car_info(None, model, id);

            if let Some(qd) = self.accept_car_tcp(&udp, peer) {
                *self.active_qd.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(&qd));
                qd.start();
                return;
            }
        }
    }

    fn accept_car_tcp(
        self: &Arc<Self>,
        udp: &UdpSocket,
        peer: SocketAddr,
    ) -> Option<Arc<QdTransport>> {
        let listener = match bind_mirror_tcp_listener() {
            Ok(l) => l,
            Err(e) => {
                (self.log)(&format!("QDLink Wi-Fi: failed to bind TCP listener: {e}"));
                return None;
            }
        };
        let tcp_port = match listener.local_addr() {
            Ok(addr) => addr.port(),
            Err(e) => {
                (self.log)(&format!("QDLink Wi-Fi: local_addr failed: {e}"));
                return None;
            }
        };
        let _ = listener.set_nonblocking(true);

        let ack = build_broadcast_ack(tcp_port);
        let target = SocketAddr::new(peer.ip(), self.reply_port);
        (self.log)(&format!(
            "QDLink Wi-Fi: sending Broadcast_ACK ({}B, MirrorPort={tcp_port}) -> {target}",
            ack.len()
        ));
        if let Err(e) = udp.send_to(&ack, target) {
            (self.log)(&format!("QDLink Wi-Fi: UDP ACK send failed: {e}"));
        }

        let accept_deadline = Instant::now() + Duration::from_secs(20);
        let mut last_ack = Instant::now();
        while self.running.load(Ordering::SeqCst) && Instant::now() < accept_deadline {
            match listener.accept() {
                Ok((stream, car_addr)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_nodelay(true);
                    (self.log)(&format!(
                        "QDLink Wi-Fi: car connected to TCP port {tcp_port} from {car_addr}"
                    ));
                    let Ok(reader_stream) = stream.try_clone() else {
                        return None;
                    };
                    let on_closed_cb = Arc::clone(&self.on_closed);
                    let qd = QdTransport::new_wifi(
                        Some(Box::new(reader_stream)),
                        Some(Box::new(stream)),
                        self.display.clone(),
                        Arc::clone(&self.host),
                        Arc::clone(&self.log),
                        Arc::clone(&self.log_bytes),
                        Box::new(move |reason| on_closed_cb(reason)),
                    );
                    return Some(qd);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if last_ack.elapsed() >= Duration::from_secs(2) {
                        let _ = udp.send_to(&ack, target);
                        last_ack = Instant::now();
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
                Err(e) => {
                    (self.log)(&format!("QDLink Wi-Fi: TCP accept error: {e}"));
                    return None;
                }
            }
        }
        (self.log)("QDLink Wi-Fi: car did not connect within 20s, waiting for next broadcast");
        None
    }
}

impl CarTransport for QdWifiTransport {
    fn stop(&self, reason: &str) {
        let was_running = self.running.swap(false, Ordering::SeqCst);
        let active = self
            .active_qd
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(qd) = active {
            qd.stop(reason);
        } else if was_running {
            (self.log)(&format!("QDLink Wi-Fi stopped: {reason}"));
            (self.on_closed)(reason);
        }
    }
}

fn bind_mirror_tcp_listener() -> io::Result<TcpListener> {
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() as usize);
    let span = (QDLINK_TCP_PORT_MAX - QDLINK_TCP_PORT_MIN) as usize;
    for offset in 0..32 {
        let port = QDLINK_TCP_PORT_MIN + ((seed + offset * 37) % span) as u16;
        if let Ok(listener) = TcpListener::bind(("0.0.0.0", port)) {
            return Ok(listener);
        }
    }
    TcpListener::bind(("0.0.0.0", 0))
}

#[cfg(unix)]
fn bind_reusable_udp(port: u16) -> io::Result<UdpSocket> {
    use std::os::unix::io::FromRawFd;

    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let one: libc::c_int = 1;
        let _ = libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_REUSEADDR,
            (&one as *const libc::c_int).cast(),
            std::mem::size_of::<libc::c_int>() as libc::socklen_t,
        );
        let mut addr: libc::sockaddr_in = std::mem::zeroed();
        addr.sin_family = libc::AF_INET as libc::sa_family_t;
        addr.sin_port = port.to_be();
        addr.sin_addr = libc::in_addr { s_addr: 0 };
        if libc::bind(
            fd,
            (&addr as *const libc::sockaddr_in).cast(),
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
        ) < 0
        {
            let err = io::Error::last_os_error();
            libc::close(fd);
            return Err(err);
        }
        Ok(UdpSocket::from_raw_fd(fd))
    }
}

#[cfg(not(unix))]
fn bind_reusable_udp(port: u16) -> io::Result<UdpSocket> {
    UdpSocket::bind(("0.0.0.0", port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mirror::test_helpers::FakeMirrorHost;
    use crate::qd::{QdFrames, QdReader};
    use std::io::{Read, Write};
    use std::net::TcpStream;

    #[test]
    fn broadcast_ack_matches_exact_174_byte_neusoft_wire_format() {
        let ack = build_broadcast_ack(34567);
        assert_eq!(174, ack.len());
        let expected = br#"QDrive_SSPLink_UDP_MSG00AE0DBroadcast_ACK0081{"ControlPort":0,"MirrorPort":34567,"AudioPort":0,"OS":0,"DeviceName":"","DeviceUUID":"","DeviceFeature":{"PassistMobileNum":""}}"#;
        assert_eq!(&expected[..], &ack[..]);
    }

    #[test]
    fn parse_connect_broadcast_handles_standard_and_tolerant_payloads() {
        let pkt = br#"QDrive_SSPLink_UDP_MSG006f11Connect_Broadcast003e{"DeviceUUID":"emgrand-2027","DeviceName":"Geely Emgrand"}"#;
        let parsed = parse_connect_broadcast(pkt).unwrap();
        assert_eq!("emgrand-2027", parsed.device_uuid);
        assert_eq!("Geely Emgrand", parsed.device_name);

        let pkt_numeric =
            br#"QDrive_SSPLink_UDP_MSG000011Connect_Broadcast0000{"DeviceUUID":12345,"DeviceName":"Emgrand"}"#;
        let parsed2 = parse_connect_broadcast(pkt_numeric).unwrap();
        assert_eq!("12345", parsed2.device_uuid);
        assert_eq!("Emgrand", parsed2.device_name);

        assert!(parse_connect_broadcast(b"garbage packet").is_none());
    }

    #[test]
    fn loopback_udp_discovery_to_tcp_unpadded_qd_session() {
        let car_udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let car_reply_port = car_udp.local_addr().unwrap().port();
        car_udp
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();

        let host = Arc::new(FakeMirrorHost::default());
        let transport = QdWifiTransport::with_ports(
            0,
            car_reply_port,
            PhoneDisplayInfo::default(),
            Arc::clone(&host) as Arc<dyn MirrorHost>,
            Arc::new(|_| {}),
            Arc::new(|_, _| {}),
            Box::new(|_| {}),
        );
        transport.start();

        let mut udp_port = 0u16;
        for _ in 0..40 {
            udp_port = transport.bound_udp_port();
            if udp_port != 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_ne!(0, udp_port);

        let bcast = br#"QDrive_SSPLink_UDP_MSG006f11Connect_Broadcast003e{"DeviceUUID":"geely-01","DeviceName":"Geely Emgrand 2027"}"#;
        car_udp
            .send_to(bcast, SocketAddr::from(([127, 0, 0, 1], udp_port)))
            .unwrap();

        let mut ack_buf = [0u8; 512];
        let (n, _) = car_udp.recv_from(&mut ack_buf).unwrap();
        let ack_str = std::str::from_utf8(&ack_buf[..n]).unwrap();
        assert!(ack_str.contains("Broadcast_ACK"));
        let json_part = extract_json_object(ack_str).unwrap();
        let v: Value = serde_json::from_str(json_part).unwrap();
        let mirror_port = v.get("MirrorPort").unwrap().as_u64().unwrap() as u16;
        assert!(mirror_port >= QDLINK_TCP_PORT_MIN);

        let mut car_tcp = TcpStream::connect(("127.0.0.1", mirror_port)).unwrap();
        car_tcp
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();

        // First packet from QdTransport is 512B !BIN AppStatus
        let mut app_status = [0u8; 512];
        car_tcp.read_exact(&mut app_status).unwrap();
        assert_eq!(b"!BIN", &app_status[0..4]);

        // Send CAR_INFO over TCP and expect unpadded 5A5A PHONE_INFO back
        let car_info = QdFrames::json_with_padding(
            QdFrames::TYPE_CMD,
            r#"{"CMD":"CAR_INFO","PARA":{"CarWidth":1920,"CarHeight":720,"CarType":"Geely Emgrand 2027"}}"#,
            false,
        );
        car_tcp.write_all(&car_info).unwrap();
        car_tcp.flush().unwrap();

        let mut rx_buf = [0u8; 2048];
        let mut reader = QdReader::new();
        let mut got_phone_info = false;
        for _ in 0..10 {
            let r = car_tcp.read(&mut rx_buf).unwrap();
            reader.feed(
                &rx_buf[..r],
                |msg_type, _, payload| {
                    if msg_type == QdFrames::TYPE_CMD {
                        let s = String::from_utf8_lossy(payload);
                        if s.contains("PHONE_INFO") {
                            assert!(r % 512 != 0 || payload.len() < 512);
                            got_phone_info = true;
                        }
                    }
                },
                |_, _| {},
                |_| {},
            );
            if got_phone_info {
                break;
            }
        }
        assert!(got_phone_info);
        transport.stop("test done");
    }
}
