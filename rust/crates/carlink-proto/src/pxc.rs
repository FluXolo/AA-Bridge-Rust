//! PXC control protocol on `tcp:10922` matching `PxcChannel.kt`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use crate::mirror::{MirrorStream, StreamHandler};

#[derive(Debug, Clone)]
pub struct ClientInfoDevice {
    pub phone_brand: String,
    pub phone_model: String,
    pub phone_os_version: String,
}

impl Default for ClientInfoDevice {
    fn default() -> Self {
        Self {
            phone_brand: "Android".to_string(),
            phone_model: "Android".to_string(),
            phone_os_version: "14".to_string(),
        }
    }
}

pub struct PxcChannel {
    buffers: Mutex<HashMap<i32, Vec<u8>>>,
    channel_of: Mutex<HashMap<i32, i32>>,
    p2c_stream: Mutex<Option<Arc<dyn MirrorStream>>>,
    hb_stop: Mutex<Option<Arc<AtomicBool>>>,
    stream_lookup: Box<dyn Fn(i32) -> Option<Arc<dyn MirrorStream>> + Send + Sync>,
    log: Box<dyn Fn(&str) + Send + Sync>,
    on_client_info: Box<dyn Fn(&Value) + Send + Sync>,
    reply_body: Box<dyn Fn(i32) -> Option<Vec<u8>> + Send + Sync>,
    device: ClientInfoDevice,
}

impl PxcChannel {
    pub const CLIENT_INFO: i32 = 0x10010;
    pub const P2C_CHANNEL: i32 = 0x20000;
    pub const HEARTBEAT: i32 = 0x7000_0000;

    pub fn new(
        device: ClientInfoDevice,
        stream_lookup: Box<dyn Fn(i32) -> Option<Arc<dyn MirrorStream>> + Send + Sync>,
        log: Box<dyn Fn(&str) + Send + Sync>,
        on_client_info: Box<dyn Fn(&Value) + Send + Sync>,
        reply_body: Box<dyn Fn(i32) -> Option<Vec<u8>> + Send + Sync>,
    ) -> Self {
        Self {
            buffers: Mutex::new(HashMap::new()),
            channel_of: Mutex::new(HashMap::new()),
            p2c_stream: Mutex::new(None),
            hb_stop: Mutex::new(None),
            stream_lookup,
            log,
            on_client_info,
            reply_body,
            device,
        }
    }

    pub fn send_p2c(&self, cmd: i32, body: &[u8]) -> bool {
        let guard = self.p2c_stream.lock().unwrap_or_else(|e| e.into_inner());
        let Some(s) = guard.as_ref().filter(|s| !s.is_closed()).cloned() else {
            return false;
        };
        drop(guard);
        (self.log)(&format!(
            "PXC P2C send 0x{:08X} len={}{}",
            cmd as u32,
            body.len(),
            preview(body)
        ));
        s.write(&Self::head(cmd, body, 0));
        true
    }

    pub fn head(cmd: i32, body: &[u8], extra: i32) -> Vec<u8> {
        let total = (16 + body.len()) as i32;
        let mut out = Vec::with_capacity(16 + body.len());
        out.extend_from_slice(&cmd.to_le_bytes());
        out.extend_from_slice(&total.to_le_bytes());
        out.extend_from_slice(&(cmd ^ total).to_le_bytes());
        out.extend_from_slice(&extra.to_le_bytes());
        out.extend_from_slice(body);
        out
    }

    fn needs_reply(cmd: i32) -> bool {
        !matches!(cmd, 0x40010 | 0x30030 | 0x30020 | 0x30040 | 0x102B0)
            && ((cmd as u32) & 0xFF00_0000) != 0x6000_0000
    }

    fn client_info_reply(&self) -> Vec<u8> {
        let uuid = format!("caraalink-{}", self.device.phone_model.replace(' ', "_"));
        json!({
            "pxcVersion": "1.0.2",
            "phoneUUID": uuid,
            "phoneBrand": self.device.phone_brand,
            "phoneModel": self.device.phone_model,
            "phoneOsVersion": self.device.phone_os_version,
            "phoneOs": "android",
            "token": 0,
            "supportH264IFrame": true
        })
        .to_string()
        .into_bytes()
    }

    fn start_heartbeat(&self, stream: Arc<dyn MirrorStream>) {
        self.stop_heartbeat();
        let stop = Arc::new(AtomicBool::new(false));
        *self.hb_stop.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(&stop));
        let _ = std::thread::Builder::new()
            .name("PxcHeartbeat".to_string())
            .spawn(move || {
                while !stop.load(Ordering::SeqCst) && !stream.is_closed() {
                    stream.write(&Self::head(Self::HEARTBEAT, &[], 0));
                    for _ in 0..20 {
                        if stop.load(Ordering::SeqCst) || stream.is_closed() {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            });
    }

    fn stop_heartbeat(&self) {
        if let Some(prev) = self
            .hb_stop
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            prev.store(true, Ordering::SeqCst);
        }
    }

    fn handle(&self, stream: &dyn MirrorStream, cmd: i32, extra: i32, body: &[u8]) {
        let id = stream.local_id();
        let existing = {
            let mut ch = self.channel_of.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(&c) = ch.get(&id) {
                Some(c)
            } else {
                ch.insert(id, cmd);
                None
            }
        };

        if existing.is_none() {
            (self.log)(&format!(
                "PXC channel open 0x{:08X} on stream {id}",
                cmd as u32
            ));
            stream.write(&Self::head(cmd.wrapping_add(1), &[], extra));
            if cmd == Self::P2C_CHANNEL {
                if let Some(arc) = (self.stream_lookup)(id) {
                    *self.p2c_stream.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(Arc::clone(&arc));
                    self.start_heartbeat(arc);
                }
            }
            return;
        }

        if existing == Some(Self::P2C_CHANNEL) {
            if cmd != Self::HEARTBEAT + 1 {
                (self.log)(&format!(
                    "PXC P2C reply 0x{:08X} len={}{}",
                    cmd as u32,
                    body.len(),
                    preview(body)
                ));
            }
            return;
        }

        if cmd != Self::HEARTBEAT && cmd != 0x10750 && cmd != 0x10430 {
            (self.log)(&format!(
                "PXC C2P 0x{:08X} len={}{}",
                cmd as u32,
                body.len(),
                preview(body)
            ));
        }

        if cmd == Self::CLIENT_INFO {
            if let Ok(val) = serde_json::from_slice::<Value>(body) {
                (self.on_client_info)(&val);
            }
            stream.write(&Self::head(
                cmd.wrapping_add(1),
                &self.client_info_reply(),
                0,
            ));
        } else if Self::needs_reply(cmd) {
            let reply = (self.reply_body)(cmd).unwrap_or_default();
            stream.write(&Self::head(cmd.wrapping_add(1), &reply, 0));
        }
    }
}

impl Drop for PxcChannel {
    fn drop(&mut self) {
        self.stop_heartbeat();
    }
}

impl StreamHandler for PxcChannel {
    fn on_open(&self, stream: &dyn MirrorStream) {
        self.buffers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(stream.local_id(), Vec::new());
    }

    fn on_close(&self, stream: &dyn MirrorStream) {
        let id = stream.local_id();
        self.buffers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        let removed = self
            .channel_of
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        if removed == Some(Self::P2C_CHANNEL) {
            self.stop_heartbeat();
        }
    }

    fn on_data(&self, stream: &dyn MirrorStream, data: &[u8]) {
        let id = stream.local_id();
        let mut packets = Vec::new();
        {
            let mut map = self.buffers.lock().unwrap_or_else(|e| e.into_inner());
            let buf = map.entry(id).or_default();
            buf.extend_from_slice(data);
            while buf.len() >= 16 {
                let cmd = i32::from_le_bytes(buf[0..4].try_into().unwrap());
                let total = i32::from_le_bytes(buf[4..8].try_into().unwrap());
                let csum = i32::from_le_bytes(buf[8..12].try_into().unwrap());
                let extra = i32::from_le_bytes(buf[12..16].try_into().unwrap());
                if (cmd ^ total) != csum || total < 16 {
                    (self.log)(&format!(
                        "PXC bad head on {id}, dropping {} bytes",
                        buf.len()
                    ));
                    buf.clear();
                    break;
                }
                let total_u = total as usize;
                if buf.len() < total_u {
                    break;
                }
                let body = buf[16..total_u].to_vec();
                buf.drain(..total_u);
                packets.push((cmd, extra, body));
            }
        }
        for (cmd, extra, body) in packets {
            self.handle(stream, cmd, extra, &body);
        }
    }
}

fn preview(body: &[u8]) -> String {
    if body.is_empty() {
        return String::new();
    }
    if let Ok(text) = std::str::from_utf8(body) {
        if text
            .chars()
            .all(|c| c == '\n' || c == '\r' || c == '\t' || (' '..='~').contains(&c))
        {
            let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let truncated: String = collapsed.chars().take(300).collect();
            return format!(" {truncated}");
        }
    }
    let hex: String = body.iter().take(48).map(|b| format!("{b:02X}")).collect();
    format!(" hex={hex}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mirror::test_helpers::FakeStream;

    #[test]
    fn opens_channel_and_answers_client_info() {
        let stream = FakeStream::new(1);
        let s_lookup: Arc<dyn MirrorStream> = stream.clone();
        let got_brand = Arc::new(Mutex::new(None::<String>));
        let got_brand_cb = Arc::clone(&got_brand);

        let pxc = PxcChannel::new(
            ClientInfoDevice {
                phone_brand: "Google".into(),
                phone_model: "Pixel 9".into(),
                phone_os_version: "15".into(),
            },
            Box::new(move |_| Some(Arc::clone(&s_lookup))),
            Box::new(|_| {}),
            Box::new(move |v| {
                *got_brand_cb.lock().unwrap() =
                    v.get("HUName").and_then(|x| x.as_str()).map(str::to_string);
            }),
            Box::new(|_| None),
        );

        pxc.on_open(&*stream);
        pxc.on_data(&*stream, &PxcChannel::head(0x10000, &[], 42));
        pxc.on_data(
            &*stream,
            &PxcChannel::head(PxcChannel::CLIENT_INFO, br#"{"HUName":"Geely"}"#, 0),
        );

        let written = stream.written.lock().unwrap();
        assert_eq!(2, written.len());
        assert_eq!(
            0x10001,
            i32::from_le_bytes(written[0][0..4].try_into().unwrap())
        );
        assert_eq!(
            42,
            i32::from_le_bytes(written[0][12..16].try_into().unwrap())
        );
        assert_eq!(
            0x10011,
            i32::from_le_bytes(written[1][0..4].try_into().unwrap())
        );
        let info: Value = serde_json::from_slice(&written[1][16..]).unwrap();
        assert_eq!("caraalink-Pixel_9", info["phoneUUID"]);
        assert_eq!(Some("Geely".to_string()), *got_brand.lock().unwrap());
    }
}
