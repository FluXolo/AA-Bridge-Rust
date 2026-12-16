//! CarbitLink mirror control (`tcp:10921`) and data (`tcp:10920`) channels.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Android `MotionEvent` action constants used across mirror touch handlers.
pub const ACTION_DOWN: i32 = 0;
pub const ACTION_UP: i32 = 1;
pub const ACTION_MOVE: i32 = 2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchPoint {
    pub id: i32,
    pub action: i32,
    pub x: f32,
    pub y: f32,
}

/// Android keycodes forwarded from car hardware / QDLink buttons into Android Auto.
pub const KEYCODE_BACK: i32 = 4;
pub const KEYCODE_MEDIA_PLAY_PAUSE: i32 = 85;
pub const KEYCODE_MEDIA_NEXT: i32 = 87;
pub const KEYCODE_MEDIA_PREVIOUS: i32 = 88;
pub const KEYCODE_VOICE_ASSIST: i32 = 231;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureConfig {
    pub width: i32,
    pub height: i32,
    pub want_fps: i32,
    pub want_encoder: i32,
    pub bit_rate: i32,
    pub orientation: i32,
    pub display_id: i32,
    pub support_extend_protocol: i32,
    pub align: i32,
}

impl CaptureConfig {
    pub fn encode_width(&self) -> i32 {
        self.width & !(self.align - 1)
    }

    pub fn encode_height(&self) -> i32 {
        self.height & !(self.align - 1)
    }

    pub fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < 24 {
            return None;
        }
        let w = u16::from_le_bytes([b[0], b[1]]) as i32;
        let h = u16::from_le_bytes([b[2], b[3]]) as i32;
        let fps = i32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        let raw_enc = i32::from_le_bytes([b[8], b[9], b[10], b[11]]);
        let enc = if raw_enc == 0 { 1 } else { raw_enc };
        // bytes 12..16 supportCodec, 16..20 min/max quality
        let bit_rate = i32::from_le_bytes([b[20], b[21], b[22], b[23]]);
        let mut orientation = 0i32;
        let mut display_id = 0i32;
        let mut ext = 0i32;
        if b.len() >= 32 {
            // b[24] capScreenMode, b[25] touchMode
            orientation = (b[26] as i8) as i32;
            display_id = (b[27] as i8) as i32;
            // b[28] videoType
            ext = (b[29] as i8) as i32;
        }
        Some(Self {
            width: w,
            height: h,
            want_fps: fps,
            want_encoder: enc,
            bit_rate,
            orientation,
            display_id,
            support_extend_protocol: ext,
            align: 16,
        })
    }
}

pub trait MirrorStream: Send + Sync {
    fn local_id(&self) -> i32;
    fn is_closed(&self) -> bool;
    fn write(&self, data: &[u8]);
    fn backlog_age_ms(&self) -> i64;
    fn clear_backlog(&self);
}

pub trait StreamHandler: Send + Sync {
    fn on_open(&self, _stream: &dyn MirrorStream) {}
    fn on_data(&self, stream: &dyn MirrorStream, data: &[u8]);
    fn on_close(&self, _stream: &dyn MirrorStream) {}
}

pub type StreamRouter = Box<dyn Fn(&str) -> Option<Arc<dyn StreamHandler>> + Send + Sync>;
pub type BytesLogger = Arc<dyn Fn(&str, &[u8]) + Send + Sync>;
pub type HexPreviewFn = Box<dyn Fn(&[u8]) -> String + Send + Sync>;

pub trait MirrorHost: Send + Sync {
    fn on_capture_config(&self, config: CaptureConfig);
    fn on_start_video(&self) -> bool;
    fn on_touch(&self, action: i32, x: i32, y: i32);
    fn on_multi_touch(&self, points: &[TouchPoint]) {
        if let Some(p) = points.first() {
            self.on_touch(p.action, p.x as i32, p.y as i32);
        }
    }
    fn on_key(&self, key: i32);
    fn on_car_info(&self, _brand: Option<String>, _model: Option<String>, _car_id: Option<String>) {
    }
    fn on_data_stream_open(&self, stream: std::sync::Arc<dyn MirrorStream>);
    fn on_data_stream_closed(&self, stream_local_id: i32);
    fn on_frame_requested(&self, stream: std::sync::Arc<dyn MirrorStream>);
}

pub fn encode_req(msg_type: u16, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&msg_type.to_le_bytes());
    out.extend_from_slice(&(body.len() as u16).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(body);
    out
}

#[derive(Default)]
pub struct ReqFramer {
    buf: Vec<u8>,
}

impl ReqFramer {
    pub fn feed<F: FnMut(u16, &[u8])>(&mut self, data: &[u8], mut on_message: F) {
        self.buf.extend_from_slice(data);
        while self.buf.len() >= 8 {
            let msg_type = u16::from_le_bytes([self.buf[0], self.buf[1]]);
            let len = u16::from_le_bytes([self.buf[2], self.buf[3]]) as usize;
            if self.buf.len() < 8 + len {
                return;
            }
            let body = self.buf[8..8 + len].to_vec();
            self.buf.drain(..8 + len);
            on_message(msg_type, &body);
        }
    }
}

pub struct MirrorControlChannel<H: MirrorHost> {
    framers: Mutex<HashMap<i32, ReqFramer>>,
    host: std::sync::Arc<H>,
    log: Box<dyn Fn(&str) + Send + Sync>,
    verbose: Box<dyn Fn() -> bool + Send + Sync>,
    hex_preview: HexPreviewFn,
}

impl<H: MirrorHost> MirrorControlChannel<H> {
    pub const REQ_CONFIG_CAPTURE: u16 = 0x10;
    pub const REQ_SCREEN_EVENT: u16 = 0x20;
    pub const REQ_GET_VERSION: u16 = 0x30;
    pub const REQ_HEARTBEAT: u16 = 0x40;
    pub const REQ_DATA_START: u16 = 0x70;
    pub const RLY_UN_SUPPORT: u16 = 0x7F02;
    pub const RLY_INIT_FAILED: u16 = 0x7F05;
    pub const H264: i32 = 2;
    pub const KEY_HOME: i32 = 1042;
    pub const KEY_BACK: i32 = 1044;

    pub fn new(
        host: std::sync::Arc<H>,
        log: Box<dyn Fn(&str) + Send + Sync>,
        verbose: Box<dyn Fn() -> bool + Send + Sync>,
        hex_preview: HexPreviewFn,
    ) -> Self {
        Self {
            framers: Mutex::new(HashMap::new()),
            host,
            log,
            verbose,
            hex_preview,
        }
    }

    fn handle(&self, stream: &dyn MirrorStream, msg_type: u16, body: &[u8]) {
        let sniffing = (self.verbose)();
        if msg_type != Self::REQ_SCREEN_EVENT && msg_type != Self::REQ_HEARTBEAT {
            let suffix = if sniffing {
                format!(" {}", (self.hex_preview)(body))
            } else {
                String::new()
            };
            (self.log)(&format!(
                "MIRROR ctrl 0x{msg_type:04X} len={}{suffix}",
                body.len()
            ));
        } else if sniffing {
            (self.log)(&format!(
                "MIRROR ctrl 0x{msg_type:04X} len={} [sniff] {}",
                body.len(),
                (self.hex_preview)(body)
            ));
        }

        match msg_type {
            Self::REQ_GET_VERSION => {
                let mut reply = Vec::with_capacity(8);
                reply.extend_from_slice(&5002i32.to_le_bytes());
                reply.extend_from_slice(&1i32.to_le_bytes());
                stream.write(&encode_req(0x31, &reply));
            }
            Self::REQ_HEARTBEAT => stream.write(&encode_req(0x41, &[])),
            Self::REQ_CONFIG_CAPTURE => {
                let Some(cfg) = CaptureConfig::parse(body) else {
                    stream.write(&encode_req(Self::RLY_UN_SUPPORT, &[]));
                    return;
                };
                (self.log)(&format!("CONFIG_CAPTURE {cfg:?}"));
                let ew = cfg.encode_width() as u16;
                let eh = cfg.encode_height() as u16;
                let ext = cfg.support_extend_protocol;
                self.host.on_capture_config(cfg);
                let mut rly = Vec::with_capacity(if ext != 0 { 9 } else { 8 });
                rly.extend_from_slice(&Self::H264.to_le_bytes());
                rly.extend_from_slice(&ew.to_le_bytes());
                rly.extend_from_slice(&eh.to_le_bytes());
                if ext != 0 {
                    rly.push(ext as u8);
                }
                stream.write(&encode_req(0x11, &rly));
            }
            Self::REQ_DATA_START => {
                let code = if self.host.on_start_video() {
                    0x71
                } else {
                    Self::RLY_INIT_FAILED
                };
                stream.write(&encode_req(code, &[]));
            }
            Self::REQ_SCREEN_EVENT => {
                if body.len() < 10 {
                    return;
                }
                let ev_type = i16::from_le_bytes([body[0], body[1]]) as i32;
                let x = i16::from_le_bytes([body[2], body[3]]) as i32;
                let y = i16::from_le_bytes([body[4], body[5]]) as i32;
                let key = u16::from_le_bytes([body[8], body[9]]) as i32;
                match ev_type {
                    1 => self.host.on_touch(ACTION_UP, x, y),
                    2 => self.host.on_touch(ACTION_DOWN, x, y),
                    3 => self.host.on_touch(ACTION_MOVE, x, y),
                    4 => self.host.on_key(key),
                    _ => {}
                }
            }
            _ => stream.write(&encode_req(Self::RLY_UN_SUPPORT, &[])),
        }
    }
}

impl<H: MirrorHost> StreamHandler for MirrorControlChannel<H> {
    fn on_open(&self, stream: &dyn MirrorStream) {
        self.framers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(stream.local_id(), ReqFramer::default());
    }

    fn on_close(&self, stream: &dyn MirrorStream) {
        self.framers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&stream.local_id());
    }

    fn on_data(&self, stream: &dyn MirrorStream, data: &[u8]) {
        let mut msgs = Vec::new();
        {
            let mut map = self.framers.lock().unwrap_or_else(|e| e.into_inner());
            let framer = map.entry(stream.local_id()).or_default();
            framer.feed(data, |t, b| msgs.push((t, b.to_vec())));
        }
        for (t, b) in msgs {
            self.handle(stream, t, &b);
        }
    }
}

pub struct MirrorDataChannel<H: MirrorHost> {
    framers: Mutex<HashMap<i32, ReqFramer>>,
    host: std::sync::Arc<H>,
    log: Box<dyn Fn(&str) + Send + Sync>,
    stream_lookup: Box<dyn Fn(i32) -> Option<std::sync::Arc<dyn MirrorStream>> + Send + Sync>,
}

impl<H: MirrorHost> MirrorDataChannel<H> {
    pub const REQ_DATA_NEXT: u16 = 0x72;
    pub const NO_FRAME: [u8; 4] = [0, 0, 0, 0];

    pub fn new(
        host: std::sync::Arc<H>,
        log: Box<dyn Fn(&str) + Send + Sync>,
        stream_lookup: Box<dyn Fn(i32) -> Option<std::sync::Arc<dyn MirrorStream>> + Send + Sync>,
    ) -> Self {
        Self {
            framers: Mutex::new(HashMap::new()),
            host,
            log,
            stream_lookup,
        }
    }

    pub fn frame(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 + data.len());
        out.extend_from_slice(&(data.len() as i32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    pub fn on_open_arc(&self, stream: std::sync::Arc<dyn MirrorStream>) {
        let id = stream.local_id();
        self.framers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, ReqFramer::default());
        (self.log)(&format!("MIRROR data stream open (local {id})"));
        self.host.on_data_stream_open(stream);
    }
}

impl<H: MirrorHost> StreamHandler for MirrorDataChannel<H> {
    fn on_open(&self, stream: &dyn MirrorStream) {
        let id = stream.local_id();
        self.framers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, ReqFramer::default());
        (self.log)(&format!("MIRROR data stream open (local {id})"));
        if let Some(arc) = (self.stream_lookup)(id) {
            self.host.on_data_stream_open(arc);
        }
    }

    fn on_close(&self, stream: &dyn MirrorStream) {
        let id = stream.local_id();
        self.framers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        self.host.on_data_stream_closed(id);
    }

    fn on_data(&self, stream: &dyn MirrorStream, data: &[u8]) {
        let id = stream.local_id();
        let mut types = Vec::new();
        {
            let mut map = self.framers.lock().unwrap_or_else(|e| e.into_inner());
            let framer = map.entry(id).or_default();
            framer.feed(data, |t, _| types.push(t));
        }
        for t in types {
            if t == Self::REQ_DATA_NEXT {
                if let Some(arc) = (self.stream_lookup)(id) {
                    self.host.on_frame_requested(arc);
                }
            } else {
                stream.write(&encode_req(0x7F02, &[]));
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod test_helpers {
    use super::*;
    use std::sync::Arc;

    #[derive(Default)]
    pub struct FakeStream {
        pub id: i32,
        pub closed: bool,
        pub written: Mutex<Vec<Vec<u8>>>,
    }

    impl FakeStream {
        pub fn new(id: i32) -> Arc<Self> {
            Arc::new(Self {
                id,
                closed: false,
                written: Mutex::new(Vec::new()),
            })
        }
    }

    impl MirrorStream for FakeStream {
        fn local_id(&self) -> i32 {
            self.id
        }
        fn is_closed(&self) -> bool {
            self.closed
        }
        fn write(&self, data: &[u8]) {
            self.written.lock().unwrap().push(data.to_vec());
        }
        fn backlog_age_ms(&self) -> i64 {
            0
        }
        fn clear_backlog(&self) {}
    }

    #[derive(Default)]
    pub struct FakeMirrorHost {
        pub captured_configs: Mutex<Vec<CaptureConfig>>,
        pub touches: Mutex<Vec<(i32, i32, i32)>>,
        pub keys: Mutex<Vec<i32>>,
        pub opened: Mutex<Vec<i32>>,
        pub closed: Mutex<Vec<i32>>,
        pub frame_requests: Mutex<Vec<i32>>,
        pub start_video_calls: Mutex<usize>,
    }

    impl MirrorHost for FakeMirrorHost {
        fn on_capture_config(&self, config: CaptureConfig) {
            self.captured_configs.lock().unwrap().push(config);
        }
        fn on_start_video(&self) -> bool {
            *self.start_video_calls.lock().unwrap() += 1;
            true
        }
        fn on_touch(&self, action: i32, x: i32, y: i32) {
            self.touches.lock().unwrap().push((action, x, y));
        }
        fn on_key(&self, key: i32) {
            self.keys.lock().unwrap().push(key);
        }
        fn on_data_stream_open(&self, stream: Arc<dyn MirrorStream>) {
            self.opened.lock().unwrap().push(stream.local_id());
        }
        fn on_data_stream_closed(&self, stream_local_id: i32) {
            self.closed.lock().unwrap().push(stream_local_id);
        }
        fn on_frame_requested(&self, stream: Arc<dyn MirrorStream>) {
            self.frame_requests.lock().unwrap().push(stream.local_id());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_helpers::*;
    use super::*;
    use std::sync::Arc;

    fn screen_event(ev_type: i16, x: i16, y: i16, key: u16) -> Vec<u8> {
        let mut out = Vec::with_capacity(10);
        out.extend_from_slice(&ev_type.to_le_bytes());
        out.extend_from_slice(&x.to_le_bytes());
        out.extend_from_slice(&y.to_le_bytes());
        out.extend_from_slice(&0i16.to_le_bytes());
        out.extend_from_slice(&key.to_le_bytes());
        out
    }

    fn msg_type(frame: &[u8]) -> u16 {
        u16::from_le_bytes([frame[0], frame[1]])
    }

    #[test]
    fn capture_config_parse_matches_live_car() {
        let mut b = Vec::new();
        b.extend_from_slice(&1920u16.to_le_bytes());
        b.extend_from_slice(&720u16.to_le_bytes());
        b.extend_from_slice(&0i32.to_le_bytes());
        b.extend_from_slice(&2i32.to_le_bytes());
        b.extend_from_slice(&0i32.to_le_bytes());
        b.extend_from_slice(&0i16.to_le_bytes());
        b.extend_from_slice(&0i16.to_le_bytes());
        b.extend_from_slice(&4_194_304i32.to_le_bytes());
        b.extend_from_slice(&[0, 0, 1, 0, 0, 0, 0, 0]);

        let cfg = CaptureConfig::parse(&b).unwrap();
        assert_eq!(1920, cfg.width);
        assert_eq!(720, cfg.height);
        assert_eq!(0, cfg.want_fps);
        assert_eq!(2, cfg.want_encoder);
        assert_eq!(4_194_304, cfg.bit_rate);
        assert_eq!(1, cfg.orientation);
        assert_eq!(0, cfg.display_id);
        assert_eq!(0, cfg.support_extend_protocol);
        assert_eq!(1920, cfg.encode_width());
        assert_eq!(720, cfg.encode_height());
    }

    #[test]
    fn capture_config_without_tail_defaults_to_zero() {
        let mut b = Vec::new();
        b.extend_from_slice(&1280u16.to_le_bytes());
        b.extend_from_slice(&720u16.to_le_bytes());
        b.extend_from_slice(&30i32.to_le_bytes());
        b.extend_from_slice(&1i32.to_le_bytes());
        b.extend_from_slice(&0i32.to_le_bytes());
        b.extend_from_slice(&0i16.to_le_bytes());
        b.extend_from_slice(&0i16.to_le_bytes());
        b.extend_from_slice(&3_000_000i32.to_le_bytes());

        let cfg = CaptureConfig::parse(&b).unwrap();
        assert_eq!(1280, cfg.width);
        assert_eq!(720, cfg.height);
        assert_eq!(0, cfg.orientation);
        assert_eq!(0, cfg.display_id);
        assert_eq!(0, cfg.support_extend_protocol);
    }

    #[test]
    fn mirror_data_channel_frame_and_no_frame() {
        let framed = MirrorDataChannel::<FakeMirrorHost>::frame(&[1, 2, 3, 4, 5]);
        assert_eq!(9, framed.len());
        assert_eq!(5, i32::from_le_bytes(framed[0..4].try_into().unwrap()));
        assert_eq!(&[1, 2, 3, 4, 5], &framed[4..9]);
        assert_eq!(4, MirrorDataChannel::<FakeMirrorHost>::NO_FRAME.len());
        assert_eq!(
            0,
            i32::from_le_bytes(MirrorDataChannel::<FakeMirrorHost>::NO_FRAME)
        );
    }

    #[test]
    fn control_channel_heartbeat_config_start_touch_key_unknown() {
        let host = Arc::new(FakeMirrorHost::default());
        let ch = MirrorControlChannel::new(
            Arc::clone(&host),
            Box::new(|_| {}),
            Box::new(|| false),
            Box::new(|_| String::new()),
        );
        let stream = FakeStream::new(1);
        ch.on_open(&*stream);

        ch.on_data(
            &*stream,
            &encode_req(MirrorControlChannel::<FakeMirrorHost>::REQ_HEARTBEAT, &[]),
        );
        assert_eq!(0x41, msg_type(&stream.written.lock().unwrap()[0]));

        stream.written.lock().unwrap().clear();
        let mut body = Vec::new();
        body.extend_from_slice(&1920u16.to_le_bytes());
        body.extend_from_slice(&720u16.to_le_bytes());
        body.extend_from_slice(&0i32.to_le_bytes());
        body.extend_from_slice(&2i32.to_le_bytes());
        body.extend_from_slice(&0i32.to_le_bytes());
        body.extend_from_slice(&0i32.to_le_bytes());
        body.extend_from_slice(&4_194_304i32.to_le_bytes());
        ch.on_data(
            &*stream,
            &encode_req(
                MirrorControlChannel::<FakeMirrorHost>::REQ_CONFIG_CAPTURE,
                &body,
            ),
        );
        assert_eq!(1, host.captured_configs.lock().unwrap().len());
        let reply = stream.written.lock().unwrap()[0].clone();
        assert_eq!(0x11, msg_type(&reply));
        assert_eq!(2, i32::from_le_bytes(reply[8..12].try_into().unwrap()));
        assert_eq!(1920, u16::from_le_bytes([reply[12], reply[13]]));
        assert_eq!(720, u16::from_le_bytes([reply[14], reply[15]]));

        stream.written.lock().unwrap().clear();
        ch.on_data(
            &*stream,
            &encode_req(MirrorControlChannel::<FakeMirrorHost>::REQ_DATA_START, &[]),
        );
        assert_eq!(1, *host.start_video_calls.lock().unwrap());
        assert_eq!(0x71, msg_type(&stream.written.lock().unwrap()[0]));

        ch.on_data(
            &*stream,
            &encode_req(
                MirrorControlChannel::<FakeMirrorHost>::REQ_SCREEN_EVENT,
                &screen_event(2, 100, 200, 0),
            ),
        );
        ch.on_data(
            &*stream,
            &encode_req(
                MirrorControlChannel::<FakeMirrorHost>::REQ_SCREEN_EVENT,
                &screen_event(3, 110, 210, 0),
            ),
        );
        ch.on_data(
            &*stream,
            &encode_req(
                MirrorControlChannel::<FakeMirrorHost>::REQ_SCREEN_EVENT,
                &screen_event(1, 120, 220, 0),
            ),
        );
        assert_eq!(
            vec![
                (ACTION_DOWN, 100, 200),
                (ACTION_MOVE, 110, 210),
                (ACTION_UP, 120, 220),
            ],
            *host.touches.lock().unwrap()
        );

        ch.on_data(
            &*stream,
            &encode_req(
                MirrorControlChannel::<FakeMirrorHost>::REQ_SCREEN_EVENT,
                &screen_event(4, 0, 0, 1042),
            ),
        );
        assert_eq!(vec![1042], *host.keys.lock().unwrap());

        stream.written.lock().unwrap().clear();
        ch.on_data(&*stream, &encode_req(0x9999, &[]));
        assert_eq!(0x7F02, msg_type(&stream.written.lock().unwrap()[0]));
    }

    #[test]
    fn data_channel_open_close_pull_and_unknown() {
        let host = Arc::new(FakeMirrorHost::default());
        let stream = FakeStream::new(7);
        let stream_for_lookup: Arc<dyn MirrorStream> = stream.clone();
        let ch = MirrorDataChannel::new(
            Arc::clone(&host),
            Box::new(|_| {}),
            Box::new(move |id| {
                if id == 7 {
                    Some(Arc::clone(&stream_for_lookup))
                } else {
                    None
                }
            }),
        );
        ch.on_open(&*stream);
        assert_eq!(vec![7], *host.opened.lock().unwrap());

        ch.on_data(
            &*stream,
            &encode_req(MirrorDataChannel::<FakeMirrorHost>::REQ_DATA_NEXT, &[]),
        );
        assert_eq!(vec![7], *host.frame_requests.lock().unwrap());
        assert!(stream.written.lock().unwrap().is_empty());

        ch.on_data(&*stream, &encode_req(0x1234, &[]));
        assert_eq!(vec![7], *host.frame_requests.lock().unwrap());
        assert_eq!(0x7F02, msg_type(&stream.written.lock().unwrap()[0]));

        ch.on_close(&*stream);
        assert_eq!(vec![7], *host.closed.lock().unwrap());
    }
}
