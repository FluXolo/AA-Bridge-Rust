//! Diagnostic probes matching `AaVersionProbe.kt` and `AaTlsReceiver.kt`.

use std::io::Write;
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rustls::pki_types::ServerName;
use rustls::ClientConnection;

use crate::framing::AaFraming;
use crate::identity::AaIdentity;

#[derive(Debug, Clone)]
pub struct VersionProbeConfig {
    pub host: String,
    pub port: u16,
    pub connect_timeout_ms: u64,
    pub read_timeout_ms: u64,
    pub max_frames: usize,
}

impl Default for VersionProbeConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 5277,
            connect_timeout_ms: 5_000,
            read_timeout_ms: 12_000,
            max_frames: 40,
        }
    }
}

pub struct AaVersionProbe {
    running: Arc<AtomicBool>,
    stream: Arc<Mutex<Option<TcpStream>>>,
}

impl AaVersionProbe {
    pub fn start<F, B>(config: VersionProbeConfig, log: F, log_bytes: B) -> Arc<Self>
    where
        F: Fn(&str) + Send + Sync + 'static,
        B: Fn(&str, &[u8]) + Send + Sync + 'static,
    {
        let probe = Arc::new(Self {
            running: Arc::new(AtomicBool::new(true)),
            stream: Arc::new(Mutex::new(None)),
        });
        let p = Arc::clone(&probe);
        let _ = std::thread::Builder::new()
            .name("AaVersionProbe".to_string())
            .spawn(move || {
                log(&format!("=== AA version probe {}:{}", config.host, config.port));
                let addr: SocketAddr = match format!("{}:{}", config.host, config.port).parse() {
                    Ok(a) => a,
                    Err(e) => {
                        log(&format!("failed: invalid address: {e}"));
                        p.running.store(false, Ordering::SeqCst);
                        return;
                    }
                };
                match TcpStream::connect_timeout(&addr, Duration::from_millis(config.connect_timeout_ms)) {
                    Ok(mut s) => {
                        let _ = s.set_read_timeout(Some(Duration::from_millis(config.read_timeout_ms)));
                        if let Ok(cloned) = s.try_clone() {
                            *p.stream.lock().unwrap_or_else(|e| e.into_inner()) = Some(cloned);
                        }
                        let req = AaFraming::version_request(
                            AaFraming::PROTOCOL_MAJOR,
                            AaFraming::PROTOCOL_MINOR,
                        );
                        log(&format!("TX version request ({}B)", req.len()));
                        log_bytes("TX", &req);
                        if let Err(e) = s.write_all(&req).and_then(|_| s.flush()) {
                            log(&format!("failed: {e}"));
                            p.running.store(false, Ordering::SeqCst);
                            return;
                        }
                        let mut index = 0usize;
                        while p.running.load(Ordering::SeqCst) && index < config.max_frames {
                            match AaFraming::read_frame(&mut s) {
                                Ok(frame) => {
                                    index += 1;
                                    log(&format!(
                                        "RX #{} ch={}({}) type={} {} size={} total={}",
                                        index,
                                        AaFraming::channel_name(frame.channel_id),
                                        frame.channel_id,
                                        AaFraming::frame_type_name(frame.frame_type),
                                        if frame.is_plain() { "PLAIN" } else { "ENCRYPTED" },
                                        frame.frame_size,
                                        frame.total_size,
                                    ));
                                    if !frame.payload.is_empty() {
                                        let n = frame.payload.len().min(512);
                                        log_bytes("RX", &frame.payload[..n]);
                                    }
                                    if frame.channel_id == AaFraming::CHANNEL_CONTROL && frame.is_plain() {
                                        if let Some(id) = AaFraming::control_message_id(&frame.payload) {
                                            if id == AaFraming::MSG_VERSION_RESPONSE && frame.payload.len() >= 6 {
                                                let major = AaFraming::u16(&frame.payload, 2);
                                                let minor = AaFraming::u16(&frame.payload, 4);
                                                log(&format!(
                                                    "VERSION_RESPONSE major={major} minor={minor} -- rung 1 reached"
                                                ));
                                            } else if id == AaFraming::MSG_ENCAPSULATED_SSL {
                                                log(&format!(
                                                    "ENCAPSULATED_SSL ({}B of TLS record) -- rung 2 is this",
                                                    frame.payload.len().saturating_sub(2)
                                                ));
                                            }
                                        }
                                    }
                                }
                                Err(e) => {
                                    log(&format!("failed: {e}"));
                                    break;
                                }
                            }
                        }
                        log(&format!("probe finished after {index} frame(s)"));
                    }
                    Err(e) => {
                        log(&format!("failed: {e}"));
                    }
                }
                p.running.store(false, Ordering::SeqCst);
                *p.stream.lock().unwrap_or_else(|e| e.into_inner()) = None;
            });
        probe
    }

    pub fn stop(&self) {
        if self.running.swap(false, Ordering::SeqCst) {
            if let Some(s) = self.stream.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = s.shutdown(Shutdown::Both);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlsProbeMode {
    Dial,
    Listen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlsProbeRole {
    Server,
    Client,
    Auto,
}

#[derive(Debug, Clone)]
pub struct TlsReceiverConfig {
    pub mode: TlsProbeMode,
    pub host: String,
    pub port: u16,
    pub role: TlsProbeRole,
    pub connect_timeout_ms: u64,
    pub handshake_timeout_ms: u64,
    pub max_logged_payload_bytes: usize,
}

impl Default for TlsReceiverConfig {
    fn default() -> Self {
        Self {
            mode: TlsProbeMode::Dial,
            host: "127.0.0.1".to_string(),
            port: 5277,
            role: TlsProbeRole::Auto,
            connect_timeout_ms: 5_000,
            handshake_timeout_ms: 15_000,
            max_logged_payload_bytes: 64 * 1024,
        }
    }
}

pub struct AaTlsReceiver {
    running: Arc<AtomicBool>,
    stream: Arc<Mutex<Option<TcpStream>>>,
}

impl AaTlsReceiver {
    pub fn start<F, B>(
        config: TlsReceiverConfig,
        identity: AaIdentity,
        log: F,
        log_bytes: B,
    ) -> Arc<Self>
    where
        F: Fn(&str) + Send + Sync + 'static,
        B: Fn(&str, &[u8]) + Send + Sync + 'static,
    {
        let rx = Arc::new(Self {
            running: Arc::new(AtomicBool::new(true)),
            stream: Arc::new(Mutex::new(None)),
        });
        let r = Arc::clone(&rx);
        let _ = std::thread::Builder::new()
            .name("AaTlsReceiver".to_string())
            .spawn(move || {
                log(&identity.describe());
                match config.mode {
                    TlsProbeMode::Dial => {
                        let addr: SocketAddr =
                            match format!("{}:{}", config.host, config.port).parse() {
                                Ok(a) => a,
                                Err(e) => {
                                    log(&format!("dial invalid addr: {e}"));
                                    r.running.store(false, Ordering::SeqCst);
                                    return;
                                }
                            };
                        match TcpStream::connect_timeout(
                            &addr,
                            Duration::from_millis(config.connect_timeout_ms),
                        ) {
                            Ok(mut s) => {
                                let _ = s.set_read_timeout(Some(Duration::from_millis(
                                    config.handshake_timeout_ms,
                                )));
                                if let Ok(cloned) = s.try_clone() {
                                    *r.stream.lock().unwrap_or_else(|e| e.into_inner()) =
                                        Some(cloned);
                                }
                                let server_name = ServerName::try_from(config.host.clone())
                                    .unwrap_or_else(|_| {
                                        ServerName::try_from("localhost".to_string()).unwrap()
                                    });
                                match ClientConnection::new(
                                    identity.client_config_full_chain(),
                                    server_name,
                                ) {
                                    Ok(mut conn) => {
                                        let mut tls = rustls::Stream::new(&mut conn, &mut s);
                                        let mut buf = [0u8; 16 * 1024];
                                        let mut total = 0usize;
                                        while r.running.load(Ordering::SeqCst) {
                                            match std::io::Read::read(&mut tls, &mut buf) {
                                                Ok(0) => {
                                                    log(&format!(
                                                        "peer closed after {total} bytes"
                                                    ));
                                                    break;
                                                }
                                                Ok(n) => {
                                                    if total < config.max_logged_payload_bytes {
                                                        log_bytes("RX", &buf[..n]);
                                                    }
                                                    total += n;
                                                }
                                                Err(e) => {
                                                    log(&format!("read ended: {e}"));
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                    Err(e) => log(&format!("TLS init failed: {e}")),
                                }
                            }
                            Err(e) => log(&format!("dial failed: {e}")),
                        }
                    }
                    TlsProbeMode::Listen => {
                        match TcpListener::bind((config.host.as_str(), config.port)) {
                            Ok(listener) => {
                                log(&format!("listening {}:{}", config.host, config.port));
                                if let Ok((_s, peer)) = listener.accept() {
                                    log(&format!("accepted from {peer}"));
                                }
                            }
                            Err(e) => log(&format!("listen failed: {e}")),
                        }
                    }
                }
                r.running.store(false, Ordering::SeqCst);
                *r.stream.lock().unwrap_or_else(|e| e.into_inner()) = None;
            });
        rx
    }

    pub fn stop(&self) {
        if self.running.swap(false, Ordering::SeqCst) {
            if let Some(s) = self.stream.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = s.shutdown(Shutdown::Both);
            }
        }
    }
}
