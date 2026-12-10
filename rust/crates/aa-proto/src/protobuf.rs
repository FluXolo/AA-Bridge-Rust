//! Minimal protobuf wire reader/writer matching `AaProtobuf.kt`.

use thiserror::Error;

pub const WIRE_VARINT: u32 = 0;
pub const WIRE_FIXED64: u32 = 1;
pub const WIRE_LENGTH: u32 = 2;
pub const WIRE_FIXED32: u32 = 5;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ProtoError {
    #[error("varint too long")]
    VarintTooLong,
    #[error("truncated varint at {0}")]
    TruncatedVarint(usize),
    #[error("length {len} overruns buffer at {offset}/{total}")]
    LengthOverrun {
        len: usize,
        offset: usize,
        total: usize,
    },
    #[error("truncated fixed field at {offset}/{total}")]
    TruncatedFixed { offset: usize, total: usize },
    #[error("unsupported wire type {wire_type} (field {field})")]
    UnsupportedWireType { wire_type: u32, field: u32 },
}

#[derive(Debug, Default, Clone)]
pub struct ProtobufWriter {
    out: Vec<u8>,
}

impl ProtobufWriter {
    pub fn new() -> Self {
        Self { out: Vec::new() }
    }

    pub fn varint(mut self, field: u32, value: u64) -> Self {
        self.tag(field, WIRE_VARINT);
        self.raw_varint(value);
        self
    }

    pub fn int(self, field: u32, value: i32) -> Self {
        self.varint(field, value as i64 as u64)
    }

    pub fn bool(self, field: u32, value: bool) -> Self {
        self.varint(field, if value { 1 } else { 0 })
    }

    pub fn string(self, field: u32, value: &str) -> Self {
        self.bytes(field, value.as_bytes())
    }

    pub fn bytes(mut self, field: u32, value: &[u8]) -> Self {
        self.tag(field, WIRE_LENGTH);
        self.raw_varint(value.len() as u64);
        self.out.extend_from_slice(value);
        self
    }

    pub fn message(self, field: u32, body: &[u8]) -> Self {
        self.bytes(field, body)
    }

    pub fn build(self) -> Vec<u8> {
        self.out
    }

    fn tag(&mut self, field: u32, wire_type: u32) {
        self.raw_varint(((field as u64) << 3) | (wire_type as u64));
    }

    fn raw_varint(&mut self, mut value: u64) {
        loop {
            let b = (value & 0x7F) as u8;
            value >>= 7;
            if value != 0 {
                self.out.push(b | 0x80);
            } else {
                self.out.push(b);
                return;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtobufField {
    pub number: u32,
    pub wire_type: u32,
    pub varint: u64,
    pub bytes: Option<Vec<u8>>,
}

impl ProtobufField {
    pub fn as_i64(&self) -> i64 {
        self.varint as i64
    }

    pub fn utf8(&self) -> String {
        match &self.bytes {
            Some(b) => String::from_utf8_lossy(b).into_owned(),
            None => String::new(),
        }
    }
}

pub fn parse_fields(data: &[u8]) -> Result<Vec<ProtobufField>, ProtoError> {
    let mut fields = Vec::new();
    let mut i = 0usize;
    while i < data.len() {
        let (tag, next_tag) = read_varint(data, i)?;
        i = next_tag;
        let number = (tag >> 3) as u32;
        let wire_type = (tag & 0x07) as u32;
        match wire_type {
            WIRE_VARINT => {
                let (v, next) = read_varint(data, i)?;
                i = next;
                fields.push(ProtobufField {
                    number,
                    wire_type,
                    varint: v,
                    bytes: None,
                });
            }
            WIRE_LENGTH => {
                let (len, next) = read_varint(data, i)?;
                i = next;
                let n = usize::try_from(len).map_err(|_| ProtoError::LengthOverrun {
                    len: usize::MAX,
                    offset: i,
                    total: data.len(),
                })?;
                if i.checked_add(n).is_none_or(|end| end > data.len()) {
                    return Err(ProtoError::LengthOverrun {
                        len: n,
                        offset: i,
                        total: data.len(),
                    });
                }
                fields.push(ProtobufField {
                    number,
                    wire_type,
                    varint: 0,
                    bytes: Some(data[i..i + n].to_vec()),
                });
                i += n;
            }
            WIRE_FIXED64 => {
                if i + 8 > data.len() {
                    return Err(ProtoError::TruncatedFixed {
                        offset: i,
                        total: data.len(),
                    });
                }
                fields.push(ProtobufField {
                    number,
                    wire_type,
                    varint: 0,
                    bytes: Some(data[i..i + 8].to_vec()),
                });
                i += 8;
            }
            WIRE_FIXED32 => {
                if i + 4 > data.len() {
                    return Err(ProtoError::TruncatedFixed {
                        offset: i,
                        total: data.len(),
                    });
                }
                fields.push(ProtobufField {
                    number,
                    wire_type,
                    varint: 0,
                    bytes: Some(data[i..i + 4].to_vec()),
                });
                i += 4;
            }
            other => {
                return Err(ProtoError::UnsupportedWireType {
                    wire_type: other,
                    field: number,
                });
            }
        }
    }
    Ok(fields)
}

pub fn read_varint(data: &[u8], offset: usize) -> Result<(u64, usize), ProtoError> {
    let mut result = 0u64;
    let mut shift = 0u32;
    let mut i = offset;
    while i < data.len() {
        let b = data[i];
        result |= ((b & 0x7F) as u64) << shift;
        i += 1;
        if (b & 0x80) == 0 {
            return Ok((result, i));
        }
        shift += 7;
        if shift > 63 {
            return Err(ProtoError::VarintTooLong);
        }
    }
    Err(ProtoError::TruncatedVarint(offset))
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
    fn string_field_encodes_tag_then_length_then_utf8() {
        let bytes = ProtobufWriter::new().string(5, "A").build();
        assert_eq!("2A 01 41", hex(&bytes));
    }

    #[test]
    fn varint_field_encodes_tag_then_value() {
        let bytes = ProtobufWriter::new().int(1, 300).build();
        assert_eq!("08 AC 02", hex(&bytes));
    }

    #[test]
    fn discovery_request_round_trips() {
        let bytes = ProtobufWriter::new()
            .string(4, "CarAALink")
            .string(5, "CarAALink")
            .build();
        let fields = parse_fields(&bytes).unwrap();
        assert_eq!(2, fields.len());
        assert_eq!(4, fields[0].number);
        assert_eq!("CarAALink", fields[0].utf8());
        assert_eq!(5, fields[1].number);
        assert_eq!("CarAALink", fields[1].utf8());
    }

    #[test]
    fn nested_message_field_parses_back_out() {
        let inner = ProtobufWriter::new().int(1, 7).build();
        let outer = ProtobufWriter::new().message(1, &inner).build();
        let fields = parse_fields(&outer).unwrap();
        assert_eq!(1, fields.len());
        assert_eq!(1, fields[0].number);
        let inner_fields = parse_fields(fields[0].bytes.as_deref().unwrap()).unwrap();
        assert_eq!(7, inner_fields[0].varint);
    }

    #[test]
    fn large_varint_round_trips() {
        let bytes = ProtobufWriter::new().int(13, 2_000_000).build();
        let fields = parse_fields(&bytes).unwrap();
        assert_eq!(2_000_000, fields[0].varint);
    }

    #[test]
    fn truncated_length_delimited_field_is_rejected() {
        let bad = [0x0A, 0x05, 0x41, 0x42];
        assert!(parse_fields(&bad).is_err());
    }

    #[test]
    fn unsupported_wire_type_is_rejected() {
        let bad = [0x0B];
        assert!(parse_fields(&bad).is_err());
    }
}
