//! Game protocol codec (refs/OpenTTD/src/network/core/packet.cpp + tcp_game.h).
//! Wire: u16 LE size (incl. size bytes) + u8 type + payload. Integers LE.

use bytes::{BufMut, Bytes, BytesMut};
use otc_constants::{COMPAT_MTU, PACKET_HEADER_BYTES, PACKET_SIZE_BYTES, TCP_MTU};
use thiserror::Error;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PacketGameType {
    ServerFull = 0,
    ServerBanned = 1,
    ClientJoin = 2,
    ServerError = 3,
    ClientUnused = 4,
    ServerUnused = 5,
    ServerGameInfo = 6,
    ClientGameInfo = 7,
    ServerNewGame = 8,
    ServerShutdown = 9,
    ServerAuthenticationRequest = 10,
    ClientAuthenticationResponse = 11,
    ServerEnableEncryption = 12,
    ClientIdentify = 13,
    ServerCheckNewGrfs = 14,
    ClientNewGrfsChecked = 15,
    ServerWelcome = 16,
    ServerClientInfo = 17,
    ClientGetMap = 18,
    ServerWaitForMap = 19,
    ServerMapBegin = 20,
    ServerMapSize = 21,
    ServerMapData = 22,
    ServerMapDone = 23,
    ClientMapOk = 24,
    ServerClientJoined = 25,
    ServerFrame = 26,
    ClientAck = 27,
    ServerSync = 28,
    ClientCommand = 29,
    ServerCommand = 30,
    ClientChat = 31,
    ServerChat = 32,
    ServerExternalChat = 33,
    ClientRemoteConsoleCommand = 34,
    ServerRemoteConsoleCommand = 35,
    ClientMove = 36,
    ServerMove = 37,
    ClientSetName = 38,
    ServerConfigurationUpdate = 39,
    ClientQuit = 40,
    ServerQuit = 41,
    ClientError = 42,
    ServerErrorQuit = 43,
}

impl PacketGameType {
    pub fn from_u8(v: u8) -> Option<Self> {
        if v <= 43 {
            Some(unsafe { std::mem::transmute::<u8, PacketGameType>(v) })
        } else {
            None
        }
    }
    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

#[derive(Debug, Error)]
pub enum CodecError {
    #[error("buffer too short: need {need}, have {have}")]
    TooShort { need: usize, have: usize },
    #[error("invalid packet size {size}")]
    InvalidSize { size: usize },
    #[error("unknown packet type {0}")]
    UnknownType(u8),
    #[error("packet exceeds MTU")]
    TooLarge,
    #[error("string not nul-terminated")]
    BadString,
}

#[derive(Debug, Clone)]
pub struct PacketBuilder {
    buf: BytesMut,
    limit: usize,
}

impl PacketBuilder {
    pub fn new(ty: PacketGameType) -> Self {
        Self::with_limit(ty, COMPAT_MTU)
    }
    pub fn with_limit(ty: PacketGameType, limit: usize) -> Self {
        let mut buf = BytesMut::with_capacity(limit.min(TCP_MTU));
        buf.put_u16_le(0);
        buf.put_u8(ty.as_u8());
        Self {
            buf,
            limit: limit.min(TCP_MTU),
        }
    }
    fn remaining(&self) -> usize {
        self.limit.saturating_sub(self.buf.len())
    }
    pub fn send_u8(&mut self, v: u8) -> Result<(), CodecError> {
        if self.remaining() < 1 {
            return Err(CodecError::TooLarge);
        }
        self.buf.put_u8(v);
        Ok(())
    }
    pub fn send_bool(&mut self, v: bool) -> Result<(), CodecError> {
        self.send_u8(u8::from(v))
    }
    pub fn send_u16(&mut self, v: u16) -> Result<(), CodecError> {
        if self.remaining() < 2 {
            return Err(CodecError::TooLarge);
        }
        self.buf.put_u16_le(v);
        Ok(())
    }
    pub fn send_u32(&mut self, v: u32) -> Result<(), CodecError> {
        if self.remaining() < 4 {
            return Err(CodecError::TooLarge);
        }
        self.buf.put_u32_le(v);
        Ok(())
    }
    pub fn send_u64(&mut self, v: u64) -> Result<(), CodecError> {
        if self.remaining() < 8 {
            return Err(CodecError::TooLarge);
        }
        self.buf.put_u64_le(v);
        Ok(())
    }
    pub fn send_string(&mut self, s: &str) -> Result<(), CodecError> {
        if self.remaining() < s.len() + 1 {
            return Err(CodecError::TooLarge);
        }
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.put_u8(0);
        Ok(())
    }
    pub fn send_bytes(&mut self, data: &[u8]) -> Result<(), CodecError> {
        if self.remaining() < data.len() {
            return Err(CodecError::TooLarge);
        }
        self.buf.extend_from_slice(data);
        Ok(())
    }
    pub fn finish(mut self) -> Result<Bytes, CodecError> {
        let size = self.buf.len();
        if size > self.limit || !((PACKET_HEADER_BYTES..=TCP_MTU).contains(&size)) {
            return Err(CodecError::InvalidSize { size });
        }
        self.buf[0] = (size & 0xff) as u8;
        self.buf[1] = ((size >> 8) & 0xff) as u8;
        Ok(self.buf.freeze())
    }
}

#[derive(Debug, Clone)]
pub struct PacketView {
    data: Bytes,
    pos: usize,
    ty: PacketGameType,
}

impl PacketView {
    /// Build a view over decrypted `type || payload` (no size, no MAC).
    pub fn from_type_and_payload(type_and_payload: Bytes) -> Result<Self, CodecError> {
        if type_and_payload.is_empty() {
            return Err(CodecError::TooShort { need: 1, have: 0 });
        }
        let ty = PacketGameType::from_u8(type_and_payload[0])
            .ok_or(CodecError::UnknownType(type_and_payload[0]))?;
        // Reconstruct a synthetic full packet: size + type+payload for shared readers.
        let size = (PACKET_SIZE_BYTES + type_and_payload.len()) as u16;
        let mut full = BytesMut::with_capacity(size as usize);
        full.put_u16_le(size);
        full.extend_from_slice(&type_and_payload);
        Ok(Self {
            data: full.freeze(),
            pos: PACKET_HEADER_BYTES,
            ty,
        })
    }
    pub fn try_parse(src: &[u8]) -> Result<Option<(Self, usize)>, CodecError> {
        if src.len() < PACKET_SIZE_BYTES {
            return Ok(None);
        }
        let size = u16::from_le_bytes([src[0], src[1]]) as usize;
        if !((PACKET_HEADER_BYTES..=TCP_MTU).contains(&size)) {
            return Err(CodecError::InvalidSize { size });
        }
        if src.len() < size {
            return Ok(None);
        }
        let ty = PacketGameType::from_u8(src[2]).ok_or(CodecError::UnknownType(src[2]))?;
        Ok(Some((
            Self {
                data: Bytes::copy_from_slice(&src[..size]),
                pos: PACKET_HEADER_BYTES,
                ty,
            },
            size,
        )))
    }
    pub fn packet_type(&self) -> PacketGameType {
        self.ty
    }
    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
    pub fn remaining_bytes(&self) -> Bytes {
        self.data.slice(self.pos..)
    }
    fn need(&self, n: usize) -> Result<(), CodecError> {
        if self.remaining() < n {
            Err(CodecError::TooShort {
                need: n,
                have: self.remaining(),
            })
        } else {
            Ok(())
        }
    }
    pub fn recv_u8(&mut self) -> Result<u8, CodecError> {
        self.need(1)?;
        let v = self.data[self.pos];
        self.pos += 1;
        Ok(v)
    }
    pub fn recv_bool(&mut self) -> Result<bool, CodecError> {
        Ok(self.recv_u8()? != 0)
    }
    pub fn recv_u16(&mut self) -> Result<u16, CodecError> {
        self.need(2)?;
        let v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }
    pub fn recv_u32(&mut self) -> Result<u32, CodecError> {
        self.need(4)?;
        let v = u32::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }
    pub fn recv_u64(&mut self) -> Result<u64, CodecError> {
        self.need(8)?;
        let mut b = [0u8; 8];
        b.copy_from_slice(&self.data[self.pos..self.pos + 8]);
        self.pos += 8;
        Ok(u64::from_le_bytes(b))
    }
    pub fn recv_string(&mut self) -> Result<String, CodecError> {
        let start = self.pos;
        while self.pos < self.data.len() {
            if self.data[self.pos] == 0 {
                let s = std::str::from_utf8(&self.data[start..self.pos])
                    .unwrap_or("")
                    .to_string();
                self.pos += 1;
                return Ok(s);
            }
            self.pos += 1;
        }
        Err(CodecError::BadString)
    }
    pub fn recv_bytes(&mut self, n: usize) -> Result<Bytes, CodecError> {
        self.need(n)?;
        let b = self.data.slice(self.pos..self.pos + n);
        self.pos += n;
        Ok(b)
    }
}

#[derive(Debug, Default)]
pub struct PacketStream {
    buf: BytesMut,
}

impl PacketStream {
    pub fn new() -> Self {
        Self {
            buf: BytesMut::with_capacity(8192),
        }
    }
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    /// Return a complete wire frame without interpreting packet type (needed when body starts with MAC).
    pub fn next_raw(&mut self) -> Result<Option<Bytes>, CodecError> {
        if self.buf.len() < PACKET_SIZE_BYTES {
            return Ok(None);
        }
        let size = u16::from_le_bytes([self.buf[0], self.buf[1]]) as usize;
        if !((PACKET_HEADER_BYTES..=TCP_MTU).contains(&size)) {
            return Err(CodecError::InvalidSize { size });
        }
        if self.buf.len() < size {
            return Ok(None);
        }
        let frame = self.buf.split_to(size).freeze();
        Ok(Some(frame))
    }
    pub fn next_packet(&mut self) -> Result<Option<PacketView>, CodecError> {
        match PacketView::try_parse(&self.buf)? {
            None => Ok(None),
            Some((pkt, n)) => {
                let _ = self.buf.split_to(n);
                Ok(Some(pkt))
            }
        }
    }
}

pub fn build_server_full() -> Result<Bytes, CodecError> {
    PacketBuilder::new(PacketGameType::ServerFull).finish()
}
pub fn build_server_banned() -> Result<Bytes, CodecError> {
    PacketBuilder::new(PacketGameType::ServerBanned).finish()
}
pub fn build_server_error(code: u8) -> Result<Bytes, CodecError> {
    let mut p = PacketBuilder::new(PacketGameType::ServerError);
    p.send_u8(code)?;
    p.finish()
}
pub fn build_server_shutdown() -> Result<Bytes, CodecError> {
    PacketBuilder::new(PacketGameType::ServerShutdown).finish()
}
pub fn build_server_frame(frame: u32, frame_max: u32) -> Result<Bytes, CodecError> {
    let mut p = PacketBuilder::new(PacketGameType::ServerFrame);
    p.send_u32(frame)?;
    p.send_u32(frame_max)?;
    p.finish()
}
pub fn build_server_map_begin() -> Result<Bytes, CodecError> {
    PacketBuilder::new(PacketGameType::ServerMapBegin).finish()
}
pub fn build_server_map_size(sz: u32) -> Result<Bytes, CodecError> {
    let mut p = PacketBuilder::new(PacketGameType::ServerMapSize);
    p.send_u32(sz)?;
    p.finish()
}
pub fn build_server_map_data(chunk: &[u8]) -> Result<Bytes, CodecError> {
    let mut p = PacketBuilder::with_limit(PacketGameType::ServerMapData, TCP_MTU);
    p.send_bytes(chunk)?;
    p.finish()
}
pub fn build_server_map_done() -> Result<Bytes, CodecError> {
    PacketBuilder::new(PacketGameType::ServerMapDone).finish()
}
pub fn build_server_welcome(client_id: u32) -> Result<Bytes, CodecError> {
    let mut p = PacketBuilder::new(PacketGameType::ServerWelcome);
    p.send_u32(client_id)?;
    p.finish()
}
pub fn build_server_check_newgrfs_empty() -> Result<Bytes, CodecError> {
    let mut p = PacketBuilder::new(PacketGameType::ServerCheckNewGrfs);
    p.send_u8(0)?; // zero NewGRFs
    p.finish()
}
pub fn build_server_enable_encryption_dummy() -> Result<Bytes, CodecError> {
    // placeholder until crypto handshake is complete; empty payload for mock path
    PacketBuilder::new(PacketGameType::ServerEnableEncryption).finish()
}
pub fn build_server_auth_request_dummy() -> Result<Bytes, CodecError> {
    let mut p = PacketBuilder::new(PacketGameType::ServerAuthenticationRequest);
    p.send_u8(0)?; // method count placeholder
    p.finish()
}
pub fn parse_client_join(pkt: &mut PacketView) -> Result<(String, u32), CodecError> {
    let revision = pkt.recv_string()?;
    let newgrf_version = if pkt.remaining() >= 4 {
        pkt.recv_u32()?
    } else {
        0
    };
    Ok((revision, newgrf_version))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_frame() {
        let raw = build_server_frame(100, 105).unwrap();
        assert_eq!((raw[0] as usize) | ((raw[1] as usize) << 8), raw.len());
        let (mut pkt, n) = PacketView::try_parse(&raw).unwrap().unwrap();
        assert_eq!(n, raw.len());
        assert_eq!(pkt.packet_type(), PacketGameType::ServerFrame);
        assert_eq!(pkt.recv_u32().unwrap(), 100);
        assert_eq!(pkt.recv_u32().unwrap(), 105);
    }
    #[test]
    fn stream_reassembly() {
        let a = build_server_full().unwrap();
        let mut stream = PacketStream::new();
        stream.push(&a[..2]);
        assert!(stream.next_packet().unwrap().is_none());
        stream.push(&a[2..]);
        assert_eq!(
            stream.next_packet().unwrap().unwrap().packet_type(),
            PacketGameType::ServerFull
        );
    }
    #[test]
    fn first_ten_stable() {
        assert_eq!(PacketGameType::ServerFull.as_u8(), 0);
        assert_eq!(PacketGameType::ClientJoin.as_u8(), 2);
        assert_eq!(PacketGameType::ServerShutdown.as_u8(), 9);
    }
}
