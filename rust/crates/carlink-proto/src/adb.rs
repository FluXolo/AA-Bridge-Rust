//! Device-side ADB-over-AOA multiplexer (`AdbTransport.kt`) and `AdbHandshakeProbe.kt`.

use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::mirror::{MirrorStream, StreamHandler, StreamRouter};
use crate::socket_transport::CarTransport;

const VERSION: i32 = 0x0100_0000;
const VERSION_SKIP_CHECKSUM: i32 = 0x0100_0001;
const BANNER: &[u8] = b"device::ro.product.name=jadbd";

const fn cmd_tag(s: &[u8; 4]) -> i32 {
    (s[0] as i32) | ((s[1] as i32) << 8) | ((s[2] as i32) << 16) | ((s[3] as i32) << 24)
}

pub const CMD_CNXN: i32 = cmd_tag(b"CNXN");
pub const CMD_OPEN: i32 = cmd_tag(b"OPEN");
pub const CMD_OKAY: i32 = cmd_tag(b"OKAY");
pub const CMD_CLSE: i32 = cmd_tag(b"CLSE");
pub const CMD_WRTE: i32 = cmd_tag(b"WRTE");

#[derive(Debug, Clone)]
pub struct QueuedChunk {
    pub bytes: Vec<u8>,
    pub at: Instant,
}

impl QueuedChunk {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            at: Instant::now(),
        }
    }

    pub fn age_ms(&self) -> i64 {
        self.at.elapsed().as_millis() as i64
    }
}

struct AdbStreamInner {
    queue: VecDeque<QueuedChunk>,
    can_send: bool,
    closed: bool,
}

pub struct AdbStream {
    local_id: i32,
    remote_id: i32,
    service: String,
    handler: Arc<dyn StreamHandler>,
    inner: Mutex<AdbStreamInner>,
    closed_flag: AtomicBool,
    transport: std::sync::Weak<AdbTransportInner>,
}

impl AdbStream {
    fn pump(&self) {
        let chunk = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !g.can_send || g.closed {
                return;
            }
            let Some(c) = g.queue.pop_front() else {
                return;
            };
            g.can_send = false;
            c.bytes
        };
        if let Some(t) = self.transport.upgrade() {
            t.send_packet(CMD_WRTE, self.local_id, self.remote_id, &chunk);
        }
    }

    fn on_remote_okay(&self) {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.can_send = true;
        }
        self.pump();
    }

    fn closed_by_remote(&self) {
        if self.closed_flag.swap(true, Ordering::SeqCst) {
            return;
        }
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.closed = true;
        }
        if let Some(t) = self.transport.upgrade() {
            t.streams
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&self.local_id);
        }
        self.handler.on_close(self);
    }
}

impl MirrorStream for AdbStream {
    fn local_id(&self) -> i32 {
        self.local_id
    }

    fn is_closed(&self) -> bool {
        self.closed_flag.load(Ordering::SeqCst)
    }

    fn write(&self, data: &[u8]) {
        if self.is_closed() || data.is_empty() {
            return;
        }
        let max_data = self
            .transport
            .upgrade()
            .map(|t| t.max_data.load(Ordering::SeqCst).max(1) as usize)
            .unwrap_or(4096);
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            for chunk in data.chunks(max_data) {
                g.queue.push_back(QueuedChunk::new(chunk.to_vec()));
            }
        }
        self.pump();
    }

    fn backlog_age_ms(&self) -> i64 {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.queue.front().map_or(0, QueuedChunk::age_ms)
    }

    fn clear_backlog(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.queue.clear();
    }
}

struct AdbTransportInner {
    running: AtomicBool,
    streams: Mutex<HashMap<i32, Arc<AdbStream>>>,
    next_local_id: AtomicI32,
    max_data: AtomicI32,
    writer: Mutex<Option<Box<dyn Write + Send>>>,
    reader_drop: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    log: Box<dyn Fn(&str) + Send + Sync>,
    handler_for: StreamRouter,
    on_closed: Box<dyn Fn(&str) + Send + Sync>,
    skip_settle_delay: bool,
}

impl AdbTransportInner {
    fn send_packet(&self, cmd: i32, arg0: i32, arg1: i32, payload: &[u8]) {
        let header = build_adb_header(cmd, arg0, arg1, payload);
        let res = {
            let mut w_guard = self.writer.lock().unwrap_or_else(|e| e.into_inner());
            let Some(w) = w_guard.as_mut() else {
                return;
            };
            w.write_all(&header)
                .and_then(|_| {
                    if payload.is_empty() {
                        Ok(())
                    } else {
                        w.write_all(payload)
                    }
                })
                .and_then(|_| w.flush())
        };
        if let Err(e) = res {
            let msg = format!("write failed: {e}");
            (self.log)(&msg);
            self.stop(&msg);
        }
    }

    fn stop(&self, reason: &str) {
        if !self.running.swap(false, Ordering::SeqCst) {
            return;
        }
        let all: Vec<_> = self
            .streams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect();
        for s in all {
            s.closed_by_remote();
        }
        *self.writer.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(drop_fn) = self
            .reader_drop
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            drop_fn();
        }
        (self.log)(&format!("Transport stopped: {reason}"));
        (self.on_closed)(reason);
    }

    fn send_zero_kick(&self) -> bool {
        let zeros = [0u8; 24];
        for attempt in 1..=50 {
            if !self.running.load(Ordering::SeqCst) {
                return false;
            }
            let res = {
                let mut w_guard = self.writer.lock().unwrap_or_else(|e| e.into_inner());
                match w_guard.as_mut() {
                    Some(w) => w.write_all(&zeros).and_then(|_| w.flush()),
                    None => return false,
                }
            };
            match res {
                Ok(()) => {
                    (self.log)(&format!(
                        "zero kick sent (attempt {attempt}), waiting for CNXN"
                    ));
                    return true;
                }
                Err(e) => {
                    (self.log)(&format!("zero kick attempt {attempt} failed: {e}"));
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
        false
    }

    fn handle_packet(self: &Arc<Self>, cmd: i32, arg0: i32, arg1: i32, payload: &[u8]) {
        match cmd {
            CMD_CNXN => {
                let is_new = (arg0 == VERSION || arg0 == VERSION_SKIP_CHECKSUM) && arg1 != 0x1000;
                let max_data = if is_new { arg1 } else { 4096 };
                self.max_data.store(max_data, Ordering::SeqCst);
                (self.log)(&format!(
                    "CNXN from head unit v=0x{:x} maxdata={arg1} '{}'",
                    arg0 as u32,
                    String::from_utf8_lossy(payload)
                ));
                let old: Vec<_> = self
                    .streams
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .values()
                    .cloned()
                    .collect();
                for s in old {
                    s.closed_by_remote();
                }
                self.send_packet(
                    CMD_CNXN,
                    if is_new {
                        VERSION_SKIP_CHECKSUM
                    } else {
                        VERSION
                    },
                    max_data,
                    BANNER,
                );
            }
            CMD_OPEN => {
                let service = String::from_utf8_lossy(payload)
                    .trim_end_matches('\0')
                    .to_string();
                let Some(handler) = (self.handler_for)(&service) else {
                    (self.log)(&format!("OPEN '{service}' remote={arg0} -> refused"));
                    self.send_packet(CMD_CLSE, 0, arg0, &[]);
                    return;
                };
                let local_id = self.next_local_id.fetch_add(1, Ordering::SeqCst);
                let stream = Arc::new(AdbStream {
                    local_id,
                    remote_id: arg0,
                    service: service.clone(),
                    handler: Arc::clone(&handler),
                    inner: Mutex::new(AdbStreamInner {
                        queue: VecDeque::new(),
                        can_send: true,
                        closed: false,
                    }),
                    closed_flag: AtomicBool::new(false),
                    transport: Arc::downgrade(self),
                });
                self.streams
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(local_id, Arc::clone(&stream));
                (self.log)(&format!(
                    "OPEN '{service}' remote={arg0} -> local={local_id}"
                ));
                self.send_packet(CMD_OKAY, local_id, arg0, &[]);
                handler.on_open(&*stream);
            }
            CMD_WRTE => {
                let stream = self
                    .streams
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&arg1)
                    .cloned();
                let Some(stream) = stream else {
                    self.send_packet(CMD_CLSE, 0, arg0, &[]);
                    return;
                };
                self.send_packet(CMD_OKAY, stream.local_id, stream.remote_id, &[]);
                stream.handler.on_data(&*stream, payload);
            }
            CMD_OKAY => {
                if let Some(stream) = self
                    .streams
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&arg1)
                    .cloned()
                {
                    stream.on_remote_okay();
                }
            }
            CMD_CLSE => {
                if let Some(stream) = self
                    .streams
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&arg1)
                    .cloned()
                {
                    (self.log)(&format!(
                        "CLSE '{}' local={}",
                        stream.service, stream.local_id
                    ));
                    stream.closed_by_remote();
                }
            }
            other => {
                (self.log)(&format!("unhandled ADB cmd 0x{:x}", other as u32));
            }
        }
    }
}

pub struct AdbTransport {
    inner: Arc<AdbTransportInner>,
    reader: Mutex<Option<Box<dyn Read + Send>>>,
}

impl AdbTransport {
    pub fn new(
        reader: Box<dyn Read + Send>,
        writer: Box<dyn Write + Send>,
        log: Box<dyn Fn(&str) + Send + Sync>,
        handler_for: StreamRouter,
        on_closed: Box<dyn Fn(&str) + Send + Sync>,
    ) -> Arc<Self> {
        Self::with_options(reader, writer, log, handler_for, on_closed, false)
    }

    pub fn with_options(
        reader: Box<dyn Read + Send>,
        writer: Box<dyn Write + Send>,
        log: Box<dyn Fn(&str) + Send + Sync>,
        handler_for: StreamRouter,
        on_closed: Box<dyn Fn(&str) + Send + Sync>,
        skip_settle_delay: bool,
    ) -> Arc<Self> {
        Arc::new(Self {
            inner: Arc::new(AdbTransportInner {
                running: AtomicBool::new(false),
                streams: Mutex::new(HashMap::new()),
                next_local_id: AtomicI32::new(1),
                max_data: AtomicI32::new(4096),
                writer: Mutex::new(Some(writer)),
                reader_drop: Mutex::new(None),
                log,
                handler_for,
                on_closed,
                skip_settle_delay,
            }),
            reader: Mutex::new(Some(reader)),
        })
    }

    pub fn lookup_stream(&self, local_id: i32) -> Option<Arc<dyn MirrorStream>> {
        self.inner
            .streams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&local_id)
            .map(|s| Arc::clone(s) as Arc<dyn MirrorStream>)
    }

    pub fn start(self: &Arc<Self>) {
        if self
            .inner
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let mut reader = self.reader.lock().unwrap_or_else(|e| e.into_inner()).take();
        let inner = Arc::clone(&self.inner);
        let _ = std::thread::Builder::new()
            .name("AdbTransport".to_string())
            .spawn(move || {
                if !inner.skip_settle_delay {
                    for _ in 0..15 {
                        if !inner.running.load(Ordering::SeqCst) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
                if !inner.send_zero_kick() {
                    inner.stop("write failed: device not responding after zero kick retries");
                    return;
                }
                let Some(mut rd) = reader.take() else {
                    inner.stop("missing reader");
                    return;
                };
                let mut buf = [0u8; 16 * 1024];
                let mut pending = Vec::new();
                let mut reason = "eof".to_string();
                while inner.running.load(Ordering::SeqCst) {
                    match rd.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            pending.extend_from_slice(&buf[..n]);
                            loop {
                                while pending.len() >= 24 && !header_magic_valid(&pending) {
                                    pending.remove(0);
                                }
                                if pending.len() < 24 {
                                    break;
                                }
                                let cmd = i32::from_le_bytes(pending[0..4].try_into().unwrap());
                                let arg0 = i32::from_le_bytes(pending[4..8].try_into().unwrap());
                                let arg1 = i32::from_le_bytes(pending[8..12].try_into().unwrap());
                                let len = i32::from_le_bytes(pending[12..16].try_into().unwrap());
                                if len < 0 || pending.len() < 24 + (len as usize) {
                                    break;
                                }
                                let payload = pending[24..24 + (len as usize)].to_vec();
                                pending.drain(..24 + (len as usize));
                                inner.handle_packet(cmd, arg0, arg1, &payload);
                            }
                        }
                        Err(e) => {
                            reason = e.to_string();
                            break;
                        }
                    }
                }
                inner.stop(&reason);
            });
    }
}

impl CarTransport for AdbTransport {
    fn stop(&self, reason: &str) {
        self.inner.stop(reason);
    }
}

pub fn build_adb_header(cmd: i32, arg0: i32, arg1: i32, payload: &[u8]) -> [u8; 24] {
    let checksum: i32 = payload.iter().map(|&b| b as i32).sum();
    let magic = cmd ^ -1;
    let mut h = [0u8; 24];
    h[0..4].copy_from_slice(&cmd.to_le_bytes());
    h[4..8].copy_from_slice(&arg0.to_le_bytes());
    h[8..12].copy_from_slice(&arg1.to_le_bytes());
    h[12..16].copy_from_slice(&(payload.len() as i32).to_le_bytes());
    h[16..20].copy_from_slice(&checksum.to_le_bytes());
    h[20..24].copy_from_slice(&magic.to_le_bytes());
    h
}

pub fn header_magic_valid(b: &[u8]) -> bool {
    if b.len() < 24 {
        return false;
    }
    let cmd = i32::from_le_bytes(b[0..4].try_into().unwrap());
    let magic = i32::from_le_bytes(b[20..24].try_into().unwrap());
    magic == (cmd ^ -1)
}

pub fn build_adb_message(cmd: i32, arg0: i32, arg1: i32, payload: &[u8]) -> Vec<u8> {
    let header = build_adb_header(cmd, arg0, arg1, payload);
    let mut out = Vec::with_capacity(24 + payload.len());
    out.extend_from_slice(&header);
    out.extend_from_slice(payload);
    out
}

/// Diagnostic active ADB/PXC handshake probe (`AdbHandshakeProbe.kt`).
pub struct AdbHandshakeProbe {
    running: AtomicBool,
    bytes_read: AtomicU64,
}

impl AdbHandshakeProbe {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        mut reader: Box<dyn Read + Send>,
        mut writer: Box<dyn Write + Send>,
        phone_brand: String,
        phone_model: String,
        phone_os_version: String,
        log: Arc<dyn Fn(&str) + Send + Sync>,
        on_bytes_read: Arc<dyn Fn(u64) + Send + Sync>,
        on_done: Arc<dyn Fn(Option<String>) + Send + Sync>,
    ) -> Arc<Self> {
        let probe = Arc::new(Self {
            running: AtomicBool::new(true),
            bytes_read: AtomicU64::new(0),
        });
        let p = Arc::clone(&probe);
        let _ = std::thread::Builder::new()
            .name("AdbHandshakeProbe".to_string())
            .spawn(move || {
                // Zero kick up to 50 x 20 ms
                let mut kick_ok = false;
                for _ in 0..50 {
                    if !p.running.load(Ordering::SeqCst) {
                        on_done(None);
                        return;
                    }
                    if writer.write_all(&[0u8; 24]).and_then(|_| writer.flush()).is_ok() {
                        kick_ok = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                if !kick_ok {
                    p.running.store(false, Ordering::SeqCst);
                    on_done(Some("zero kick failed".to_string()));
                    return;
                }

                let mut buf = [0u8; 16 * 1024];
                let mut pending = Vec::new();
                let mut pxc_pending = Vec::new();
                let mut err_msg: Option<String> = None;

                while p.running.load(Ordering::SeqCst) {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let total = p.bytes_read.fetch_add(n as u64, Ordering::SeqCst) + n as u64;
                            on_bytes_read(total);
                            pending.extend_from_slice(&buf[..n]);
                            loop {
                                while pending.len() >= 24 && !header_magic_valid(&pending) {
                                    pending.remove(0);
                                }
                                if pending.len() < 24 {
                                    break;
                                }
                                let cmd = i32::from_le_bytes(pending[0..4].try_into().unwrap());
                                let arg0 = i32::from_le_bytes(pending[4..8].try_into().unwrap());
                                let arg1 = i32::from_le_bytes(pending[8..12].try_into().unwrap());
                                let len = i32::from_le_bytes(pending[12..16].try_into().unwrap());
                                if len < 0 || pending.len() < 24 + (len as usize) {
                                    break;
                                }
                                let payload = pending[24..24 + (len as usize)].to_vec();
                                pending.drain(..24 + (len as usize));

                                match cmd {
                                    CMD_CNXN => {
                                        let is_new = (arg0 == VERSION || arg0 == VERSION_SKIP_CHECKSUM)
                                            && arg1 != 0x1000;
                                        let ver = if is_new { VERSION_SKIP_CHECKSUM } else { VERSION };
                                        let max_data = if is_new { arg1 } else { 4096 };
                                        let _ = send_split(&mut *writer, CMD_CNXN, ver, max_data, BANNER);
                                    }
                                    CMD_OPEN => {
                                        log(&format!(
                                            "Probe OPEN '{}'",
                                            String::from_utf8_lossy(&payload).trim_end_matches('\0')
                                        ));
                                        let _ = send_split(&mut *writer, CMD_OKAY, 1, arg0, &[]);
                                    }
                                    CMD_WRTE => {
                                        let _ = send_split(&mut *writer, CMD_OKAY, 1, arg0, &[]);
                                        pxc_pending.extend_from_slice(&payload);
                                        while pxc_pending.len() >= 16 {
                                            let pcmd = i32::from_le_bytes(pxc_pending[0..4].try_into().unwrap());
                                            let ptot = i32::from_le_bytes(pxc_pending[4..8].try_into().unwrap());
                                            let pcsum = i32::from_le_bytes(pxc_pending[8..12].try_into().unwrap());
                                            let pextra = i32::from_le_bytes(pxc_pending[12..16].try_into().unwrap());
                                            if (pcmd ^ ptot) != pcsum || ptot < 16 {
                                                pxc_pending.clear();
                                                break;
                                            }
                                            if pxc_pending.len() < ptot as usize {
                                                break;
                                            }
                                            pxc_pending.drain(..ptot as usize);
                                            if pcmd == 0x10010 {
                                                let body = json!({
                                                    "pxcVersion": "1.0.2",
                                                    "phoneUUID": format!("caraalink-{}", phone_model.replace(' ', "_")),
                                                    "phoneBrand": phone_brand,
                                                    "phoneModel": phone_model,
                                                    "phoneOsVersion": phone_os_version,
                                                    "phoneOs": "android",
                                                    "token": 0,
                                                    "supportH264IFrame": true
                                                })
                                                .to_string()
                                                .into_bytes();
                                                let reply = crate::pxc::PxcChannel::head(0x10011, &body, 0);
                                                let _ = send_split(&mut *writer, CMD_WRTE, 1, arg0, &reply);
                                            } else if pcmd == 0x10000 {
                                                let reply = crate::pxc::PxcChannel::head(pcmd + 1, &[], pextra);
                                                let _ = send_split(&mut *writer, CMD_WRTE, 1, arg0, &reply);
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Err(e) => {
                            err_msg = Some(e.to_string());
                            break;
                        }
                    }
                }
                p.running.store(false, Ordering::SeqCst);
                on_done(err_msg);
            });
        probe
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

fn send_split(
    writer: &mut dyn Write,
    cmd: i32,
    arg0: i32,
    arg1: i32,
    payload: &[u8],
) -> io::Result<()> {
    let header = build_adb_header(cmd, arg0, arg1, payload);
    writer.write_all(&header)?;
    writer.flush()?;
    if !payload.is_empty() {
        writer.write_all(payload)?;
        writer.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    struct PipeReader(mpsc::Receiver<Vec<u8>>, Vec<u8>);
    impl Read for PipeReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            while self.1.is_empty() {
                match self.0.recv() {
                    Ok(chunk) => self.1.extend_from_slice(&chunk),
                    Err(_) => return Ok(0),
                }
            }
            let n = buf.len().min(self.1.len());
            buf[..n].copy_from_slice(&self.1[..n]);
            self.1.drain(..n);
            Ok(n)
        }
    }

    struct PipeWriter(mpsc::Sender<Vec<u8>>);
    impl Write for PipeWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0
                .send(buf.to_vec())
                .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "closed"))?;
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn adb_multiplexer_zero_kick_cnxn_open_wrte() {
        let (in_tx, in_rx) = mpsc::channel();
        let (out_tx, out_rx) = mpsc::channel();
        let echo_handler = Arc::new(EchoHandler);
        let h_clone: Arc<dyn StreamHandler> = echo_handler;
        let transport = AdbTransport::with_options(
            Box::new(PipeReader(in_rx, Vec::new())),
            Box::new(PipeWriter(out_tx)),
            Box::new(|_| {}),
            Box::new(move |svc| {
                if svc == "tcp:10921" {
                    Some(Arc::clone(&h_clone))
                } else {
                    None
                }
            }),
            Box::new(|_| {}),
            true,
        );
        transport.start();

        // Expect 24-byte zero kick
        let kick = out_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(vec![0u8; 24], kick);

        // Send CNXN from head unit
        in_tx
            .send(build_adb_message(
                CMD_CNXN,
                VERSION_SKIP_CHECKSUM,
                16384,
                b"host::",
            ))
            .unwrap();
        let cnxn_hdr = out_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let cnxn_body = out_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            CMD_CNXN,
            i32::from_le_bytes(cnxn_hdr[0..4].try_into().unwrap())
        );
        assert_eq!(
            16384,
            i32::from_le_bytes(cnxn_hdr[8..12].try_into().unwrap())
        );
        assert_eq!(BANNER, &cnxn_body[..]);

        // Send OPEN tcp:10921
        in_tx
            .send(build_adb_message(CMD_OPEN, 77, 0, b"tcp:10921\0"))
            .unwrap();
        let okay_hdr = out_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            CMD_OKAY,
            i32::from_le_bytes(okay_hdr[0..4].try_into().unwrap())
        );
        let local_id = i32::from_le_bytes(okay_hdr[4..8].try_into().unwrap());
        assert_eq!(77, i32::from_le_bytes(okay_hdr[8..12].try_into().unwrap()));

        // Send WRTE -> expects OKAY + echoed WRTE
        in_tx
            .send(build_adb_message(CMD_WRTE, 77, local_id, b"ping"))
            .unwrap();
        let ack_hdr = out_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            CMD_OKAY,
            i32::from_le_bytes(ack_hdr[0..4].try_into().unwrap())
        );
        let wrte_hdr = out_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let wrte_body = out_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            CMD_WRTE,
            i32::from_le_bytes(wrte_hdr[0..4].try_into().unwrap())
        );
        assert_eq!(b"ping", &wrte_body[..]);

        drop(in_tx);
        transport.stop("done");
    }

    struct EchoHandler;
    impl StreamHandler for EchoHandler {
        fn on_data(&self, stream: &dyn MirrorStream, data: &[u8]) {
            stream.write(data);
        }
    }
}
