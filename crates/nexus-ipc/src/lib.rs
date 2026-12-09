//! Bounded versioned messages. The transport is Unix-only in this release.
#[cfg(target_os = "linux")]
pub mod unix;

use std::io::{self, Error, ErrorKind};

pub const MAX_FRAME: usize = 16 * 1024;
pub const VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Op {
    Status = 1,
    Tasks,
    History,
    Stop,
    Create,
    Progress,
    Complete,
    Track,
    Pid,
    Finish,
    Watch,
    ClearHistory,
}

impl Op {
    fn decode(byte: u8) -> io::Result<Self> {
        Ok(match byte {
            1 => Self::Status,
            2 => Self::Tasks,
            3 => Self::History,
            4 => Self::Stop,
            5 => Self::Create,
            6 => Self::Progress,
            7 => Self::Complete,
            8 => Self::Track,
            9 => Self::Pid,
            10 => Self::Finish,
            11 => Self::Watch,
            12 => Self::ClearHistory,
            _ => return Err(invalid("unknown operation")),
        })
    }
}

pub fn invalid(message: &'static str) -> Error {
    Error::new(ErrorKind::InvalidData, message)
}

pub fn request(op: Op, data: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(2 + data.len());
    bytes.extend([VERSION, op as u8]);
    bytes.extend(data);
    bytes
}

pub fn decode_request(bytes: &[u8]) -> io::Result<(Op, &[u8])> {
    let [VERSION, op, payload @ ..] = bytes else {
        return Err(invalid("invalid request version or header"));
    };
    Ok((Op::decode(*op)?, payload))
}

pub fn response(success: bool, message: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(2 + message.len());
    bytes.extend([VERSION, u8::from(success)]);
    bytes.extend(message.as_bytes());
    bytes
}

pub fn decode_response(bytes: &[u8]) -> io::Result<&str> {
    let [VERSION, status @ (0 | 1), payload @ ..] = bytes else {
        return Err(invalid("invalid response version or header"));
    };
    let message = std::str::from_utf8(payload).map_err(|_| invalid("non-UTF-8 response"))?;
    if *status == 1 {
        Ok(message)
    } else {
        Err(Error::other(message.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_rejects_invalid_headers_and_versions() {
        for invalid in [&[][..], &[VERSION], &[VERSION, 255], &[2, 1]] {
            assert!(decode_request(invalid).is_err());
        }
        let bytes = request(Op::Create, b"compile");
        assert_eq!(
            decode_request(&bytes).unwrap(),
            (Op::Create, b"compile".as_slice())
        );
        assert!(decode_response(&[VERSION, 3]).is_err());
        assert!(decode_response(&[VERSION, 1, 255]).is_err());
    }
}
