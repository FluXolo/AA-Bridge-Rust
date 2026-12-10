//! Android Auto wire frame codec matching `AaFraming.kt` / `opencardev/aasdk`.

use std::io::{self, Read};

/// Android Auto frame/message codec constants and helpers.
pub struct AaFraming;

impl AaFraming {
    // ChannelId — order matters, it is the enum's ordinal (ChannelId.hpp).
    pub const CHANNEL_CONTROL: u8 = 0;
    pub const CHANNEL_SENSOR: u8 = 1;
    pub const CHANNEL_MEDIA_SINK: u8 = 2;
    pub const CHANNEL_MEDIA_SINK_VIDEO: u8 = 3;
    pub const CHANNEL_INPUT_SOURCE: u8 = 8;

    // FrameType.hpp
    pub const FRAME_MIDDLE: u8 = 0x00;
    pub const FRAME_FIRST: u8 = 0x01;
    pub const FRAME_LAST: u8 = 0x02;
    pub const FRAME_BULK: u8 = 0x03; // FIRST | LAST

    // MessageType.hpp
    pub const MESSAGE_SPECIFIC: u8 = 0x00;
    pub const MESSAGE_CONTROL: u8 = 0x04;

    // EncryptionType.hpp
    pub const ENCRYPTION_PLAIN: u8 = 0x00;
    pub const ENCRYPTION_ENCRYPTED: u8 = 0x08;

    // ControlMessageType.proto
    pub const MSG_VERSION_REQUEST: u16 = 1;
    pub const MSG_VERSION_RESPONSE: u16 = 2;
    pub const MSG_ENCAPSULATED_SSL: u16 = 3;
    pub const MSG_AUTH_COMPLETE: u16 = 4;
    pub const MSG_SERVICE_DISCOVERY_REQUEST: u16 = 5;
    pub const MSG_SERVICE_DISCOVERY_RESPONSE: u16 = 6;
    pub const MSG_CHANNEL_OPEN_REQUEST: u16 = 7;
    pub const MSG_CHANNEL_OPEN_RESPONSE: u16 = 8;
    pub const MSG_PING_REQUEST: u16 = 11;
    pub const MSG_PING_RESPONSE: u16 = 12;
    pub const MSG_NAV_FOCUS_REQUEST: u16 = 13;
    pub const MSG_NAV_FOCUS_NOTIFICATION: u16 = 14;
    pub const MSG_SHUTDOWN_REQUEST: u16 = 15;
    pub const MSG_SHUTDOWN_RESPONSE: u16 = 16;
    pub const MSG_AUDIO_FOCUS_REQUEST: u16 = 18;
    pub const MSG_AUDIO_FOCUS_NOTIFICATION: u16 = 19;

    // MediaMessageId.proto (media sink/source channels)
    pub const MSG_MEDIA_DATA: u16 = 0;
    pub const MSG_MEDIA_CODEC_CONFIG: u16 = 1;
    pub const MSG_MEDIA_SETUP: u16 = 32768;
    pub const MSG_MEDIA_START: u16 = 32769;
    pub const MSG_MEDIA_STOP: u16 = 32770;
    pub const MSG_MEDIA_CONFIG: u16 = 32771;
    pub const MSG_AV_MEDIA_ACK: u16 = 32772;
    pub const MSG_MEDIA_MICROPHONE_REQUEST: u16 = 32773;
    pub const MSG_MEDIA_VIDEO_FOCUS_REQUEST: u16 = 32775;
    pub const MSG_MEDIA_VIDEO_FOCUS_NOTIFICATION: u16 = 32776;

    // SensorMessageId.proto (sensor channel)
    pub const MSG_SENSOR_REQUEST: u16 = 32769;
    pub const MSG_SENSOR_RESPONSE: u16 = 32770;
    pub const MSG_SENSOR_EVENT: u16 = 32771;

    // InputMessageId.proto (input channel)
    pub const MSG_INPUT_REPORT: u16 = 32769;
    pub const MSG_INPUT_BINDING_REQUEST: u16 = 32770;
    pub const MSG_INPUT_BINDING_RESPONSE: u16 = 32771;

    pub const PROTOCOL_MAJOR: u16 = 1;
    pub const PROTOCOL_MINOR: u16 = 6;

    /// Encodes one frame around `payload`.
    pub fn frame(
        channel_id: u8,
        frame_type: u8,
        encryption: u8,
        message_type: u8,
        payload: &[u8],
        total_size: Option<u32>,
    ) -> Vec<u8> {
        let size_field = if frame_type == Self::FRAME_FIRST {
            6
        } else {
            2
        };
        let mut out = Vec::with_capacity(2 + size_field + payload.len());
        out.push(channel_id);
        out.push(encryption | message_type | frame_type);
        let frame_len = payload.len() as u16;
        out.extend_from_slice(&frame_len.to_be_bytes());
        if size_field == 6 {
            let total = total_size.unwrap_or(payload.len() as u32);
            out.extend_from_slice(&total.to_be_bytes());
        }
        out.extend_from_slice(payload);
        out
    }

    /// Control-channel message: `uint16` big-endian `message_id` + `body`.
    pub fn control_message(message_id: u16, body: &[u8], encryption: u8) -> Vec<u8> {
        let mut payload = Vec::with_capacity(2 + body.len());
        payload.extend_from_slice(&message_id.to_be_bytes());
        payload.extend_from_slice(body);
        Self::frame(
            Self::CHANNEL_CONTROL,
            Self::FRAME_BULK,
            encryption,
            Self::MESSAGE_SPECIFIC,
            &payload,
            None,
        )
    }

    /// The version request: `00 03 00 06 00 01 00 01 00 06` for default (1, 6).
    pub fn version_request(major: u16, minor: u16) -> Vec<u8> {
        let mut body = [0u8; 4];
        Self::put_u16(&mut body, 0, major);
        Self::put_u16(&mut body, 2, minor);
        Self::control_message(Self::MSG_VERSION_REQUEST, &body, Self::ENCRYPTION_PLAIN)
    }

    pub fn put_u16(dst: &mut [u8], offset: usize, value: u16) {
        dst[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
    }

    pub fn put_u32(dst: &mut [u8], offset: usize, value: u32) {
        dst[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
    }

    pub fn u16(src: &[u8], offset: usize) -> u16 {
        u16::from_be_bytes([src[offset], src[offset + 1]])
    }

    pub fn u32(src: &[u8], offset: usize) -> u32 {
        u32::from_be_bytes([
            src[offset],
            src[offset + 1],
            src[offset + 2],
            src[offset + 3],
        ])
    }

    /// Message id of a control-channel payload, or `None` if too short.
    pub fn control_message_id(payload: &[u8]) -> Option<u16> {
        if payload.len() >= 2 {
            Some(Self::u16(payload, 0))
        } else {
            None
        }
    }

    pub fn channel_name(id: u8) -> String {
        match id {
            Self::CHANNEL_CONTROL => "CONTROL".to_string(),
            Self::CHANNEL_SENSOR => "SENSOR".to_string(),
            Self::CHANNEL_MEDIA_SINK => "MEDIA_SINK".to_string(),
            Self::CHANNEL_MEDIA_SINK_VIDEO => "MEDIA_SINK_VIDEO".to_string(),
            Self::CHANNEL_INPUT_SOURCE => "INPUT_SOURCE".to_string(),
            other => format!("ch{other}"),
        }
    }

    pub fn control_message_name(id: i32) -> String {
        match id {
            1 => "VERSION_REQUEST".to_string(),
            2 => "VERSION_RESPONSE".to_string(),
            3 => "ENCAPSULATED_SSL".to_string(),
            5 => "SERVICE_DISCOVERY_REQUEST".to_string(),
            6 => "SERVICE_DISCOVERY_RESPONSE".to_string(),
            7 => "CHANNEL_OPEN_REQUEST".to_string(),
            8 => "CHANNEL_OPEN_RESPONSE".to_string(),
            11 => "PING_REQUEST".to_string(),
            12 => "PING_RESPONSE".to_string(),
            13 => "NAV_FOCUS_REQUEST".to_string(),
            14 => "NAV_FOCUS_NOTIFICATION".to_string(),
            15 => "SHUTDOWN_REQUEST".to_string(),
            16 => "SHUTDOWN_RESPONSE".to_string(),
            18 => "AUDIO_FOCUS_REQUEST".to_string(),
            19 => "AUDIO_FOCUS_NOTIFICATION".to_string(),
            0 => "MEDIA_DATA".to_string(),
            32768 => "MEDIA_SETUP".to_string(),
            32769 => "MEDIA_START/SENSOR_REQUEST".to_string(),
            32770 => "MEDIA_STOP".to_string(),
            32771 => "MEDIA_CONFIG".to_string(),
            32775 => "MEDIA_VIDEO_FOCUS_REQUEST".to_string(),
            32776 => "MEDIA_VIDEO_FOCUS_NOTIFICATION".to_string(),
            32772 => "AV_MEDIA_ACK".to_string(),
            other => format!("msg#{other}"),
        }
    }

    pub fn frame_type_name(t: u8) -> String {
        match t {
            Self::FRAME_BULK => "BULK".to_string(),
            Self::FRAME_FIRST => "FIRST".to_string(),
            Self::FRAME_LAST => "LAST".to_string(),
            Self::FRAME_MIDDLE => "MIDDLE".to_string(),
            other => format!("frame{other}"),
        }
    }

    /// Reads one AA frame from any blocking `Read` stream.
    pub fn read_frame<R: Read>(input: &mut R) -> io::Result<Frame> {
        let mut header = [0u8; 2];
        input.read_exact(&mut header)?;
        let channel_id = header[0];
        let flags = header[1];
        let frame_type = flags & 0x03;
        let message_type = flags & 0x04;
        let encryption = flags & 0x08;

        let (frame_size, total_size) = if frame_type == Self::FRAME_FIRST {
            let mut size_bytes = [0u8; 6];
            input.read_exact(&mut size_bytes)?;
            (Self::u16(&size_bytes, 0), Self::u32(&size_bytes, 2))
        } else {
            let mut size_bytes = [0u8; 2];
            input.read_exact(&mut size_bytes)?;
            let fs = Self::u16(&size_bytes, 0);
            (fs, fs as u32)
        };

        let mut payload = vec![0u8; frame_size as usize];
        if frame_size > 0 {
            input.read_exact(&mut payload)?;
        }
        Ok(Frame {
            channel_id,
            frame_type,
            message_type,
            encryption,
            frame_size,
            total_size,
            payload,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub channel_id: u8,
    pub frame_type: u8,
    pub message_type: u8,
    pub encryption: u8,
    pub frame_size: u16,
    pub total_size: u32,
    pub payload: Vec<u8>,
}

impl Frame {
    pub fn is_first(&self) -> bool {
        (self.frame_type & AaFraming::FRAME_FIRST) != 0
    }

    pub fn is_last(&self) -> bool {
        (self.frame_type & AaFraming::FRAME_LAST) != 0
    }

    pub fn is_plain(&self) -> bool {
        self.encryption == AaFraming::ENCRYPTION_PLAIN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn version_request_matches_aasdk_byte_for_byte() {
        assert_eq!(
            "00 03 00 06 00 01 00 01 00 06",
            hex(&AaFraming::version_request(
                AaFraming::PROTOCOL_MAJOR,
                AaFraming::PROTOCOL_MINOR
            ))
        );
    }

    #[test]
    fn version_request_honours_an_explicit_version() {
        let bytes = AaFraming::version_request(4, 1);
        assert_eq!("00 03 00 06 00 01 00 04 00 01", hex(&bytes));
    }

    #[test]
    fn plain_bulk_frame_header_layout() {
        let frame = AaFraming::frame(
            AaFraming::CHANNEL_CONTROL,
            AaFraming::FRAME_BULK,
            AaFraming::ENCRYPTION_PLAIN,
            AaFraming::MESSAGE_SPECIFIC,
            &[1, 2, 3],
            None,
        );
        assert_eq!("00 03 00 03 01 02 03", hex(&frame));
    }

    #[test]
    fn encrypted_control_flag_byte_is_0x0b() {
        let frame = AaFraming::frame(
            AaFraming::CHANNEL_CONTROL,
            AaFraming::FRAME_BULK,
            AaFraming::ENCRYPTION_ENCRYPTED,
            AaFraming::MESSAGE_SPECIFIC,
            &[9],
            None,
        );
        assert_eq!(0x00, frame[0]);
        assert_eq!(0x0B, frame[1]);
    }

    #[test]
    fn first_frame_uses_the_extended_size_field() {
        let payload: Vec<u8> = (0..16).collect();
        let frame = AaFraming::frame(
            AaFraming::CHANNEL_CONTROL,
            AaFraming::FRAME_FIRST,
            AaFraming::ENCRYPTION_PLAIN,
            AaFraming::MESSAGE_SPECIFIC,
            &payload,
            Some(100),
        );
        assert_eq!(24, frame.len());
        assert_eq!(0x01, frame[1]);
        assert_eq!(16, AaFraming::u16(&frame, 2));
        assert_eq!(100, AaFraming::u32(&frame, 4));
    }

    #[test]
    fn control_message_prefixes_the_big_endian_message_id() {
        let frame = AaFraming::control_message(
            AaFraming::MSG_PING_RESPONSE,
            &[0xAA],
            AaFraming::ENCRYPTION_PLAIN,
        );
        assert_eq!("00 03 00 03 00 0C AA", hex(&frame));
    }

    #[test]
    fn uint16_and_uint32_are_big_endian() {
        let mut out = [0u8; 6];
        AaFraming::put_u16(&mut out, 0, 0x1234);
        AaFraming::put_u32(&mut out, 2, 0x01020304);
        assert_eq!("12 34 01 02 03 04", hex(&out));
        assert_eq!(0x1234, AaFraming::u16(&out, 0));
        assert_eq!(0x01020304, AaFraming::u32(&out, 2));
    }

    #[test]
    fn frame_type_names_round_trip() {
        assert_eq!("BULK", AaFraming::frame_type_name(AaFraming::FRAME_BULK));
        assert_eq!("FIRST", AaFraming::frame_type_name(AaFraming::FRAME_FIRST));
        assert_eq!("LAST", AaFraming::frame_type_name(AaFraming::FRAME_LAST));
        assert_eq!(
            "MIDDLE",
            AaFraming::frame_type_name(AaFraming::FRAME_MIDDLE)
        );
    }

    #[test]
    fn version_response_from_gearhead_parses() {
        let payload = [0x00, 0x02, 0x00, 0x01, 0x00, 0x07, 0x00, 0x00];
        assert_eq!(
            Some(AaFraming::MSG_VERSION_RESPONSE),
            AaFraming::control_message_id(&payload)
        );
        assert_eq!(1, AaFraming::u16(&payload, 2));
        assert_eq!(7, AaFraming::u16(&payload, 4));
        assert_eq!(0, AaFraming::u16(&payload, 6));
    }
}
