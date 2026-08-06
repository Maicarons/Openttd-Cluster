//! Admin protocol (NETWORK_GAME_ADMIN_VERSION = 3).
//! Same framing as game packets: u16 LE size + u8 type + payload.

use bytes::{BufMut, Bytes, BytesMut};
use otc_constants::{NETWORK_GAME_ADMIN_VERSION, PACKET_HEADER_BYTES, PACKET_SIZE_BYTES, TCP_MTU};
use thiserror::Error;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketAdminType {
    AdminJoin = 0,
    AdminQuit = 1,
    AdminUpdateFrequency = 2,
    AdminPoll = 3,
    AdminChat = 4,
    AdminRcon = 5,
    AdminGamescript = 6,
    AdminPing = 7,
    AdminExternalChat = 8,
    ServerFull = 100,
    ServerBanned = 101,
    ServerError = 102,
    ServerProtocol = 103,
    ServerWelcome = 104,
    ServerNewGame = 105,
    ServerShutdown = 106,
    ServerDate = 107,
    ServerClientJoin = 108,
    ServerClientInfo = 109,
    ServerClientUpdate = 110,
    ServerClientQuit = 111,
    ServerClientError = 112,
    ServerCompanyNew = 113,
    ServerCompanyInfo = 114,
    ServerCompanyUpdate = 115,
    ServerCompanyRemove = 116,
    ServerCompanyEconomy = 117,
    ServerCompanyStats = 118,
    ServerChat = 119,
    ServerRcon = 120,
    ServerConsole = 121,
    ServerCmdNames = 122,
    ServerCmdLogging = 123,
    ServerGamescript = 124,
    ServerRconEnd = 125,
    ServerPong = 126,
}

impl PacketAdminType {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::AdminJoin),
            1 => Some(Self::AdminQuit),
            2 => Some(Self::AdminUpdateFrequency),
            3 => Some(Self::AdminPoll),
            4 => Some(Self::AdminChat),
            5 => Some(Self::AdminRcon),
            6 => Some(Self::AdminGamescript),
            7 => Some(Self::AdminPing),
            8 => Some(Self::AdminExternalChat),
            100 => Some(Self::ServerFull),
            101 => Some(Self::ServerBanned),
            102 => Some(Self::ServerError),
            103 => Some(Self::ServerProtocol),
            104 => Some(Self::ServerWelcome),
            105 => Some(Self::ServerNewGame),
            106 => Some(Self::ServerShutdown),
            120 => Some(Self::ServerRcon),
            125 => Some(Self::ServerRconEnd),
            126 => Some(Self::ServerPong),
            _ => None,
        }
    }
    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

#[derive(Debug, Error)]
pub enum AdminCodecError {
    #[error("short buffer")]
    Short,
    #[error("invalid size {0}")]
    InvalidSize(usize),
    #[error("unknown type {0}")]
    Unknown(u8),
    #[error("too large")]
    TooLarge,
}

#[derive(Debug)]
pub struct AdminPacketBuilder {
    buf: BytesMut,
}

impl AdminPacketBuilder {
    pub fn new(ty: PacketAdminType) -> Self {
        let mut buf = BytesMut::with_capacity(256);
        buf.put_u16_le(0);
        buf.put_u8(ty.as_u8());
        Self { buf }
    }
    pub fn send_u8(&mut self, v: u8) {
        self.buf.put_u8(v);
    }
    pub fn send_u16(&mut self, v: u16) {
        self.buf.put_u16_le(v);
    }
    pub fn send_u32(&mut self, v: u32) {
        self.buf.put_u32_le(v);
    }
    pub fn send_string(&mut self, s: &str) {
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.put_u8(0);
    }
    pub fn finish(mut self) -> Result<Bytes, AdminCodecError> {
        let size = self.buf.len();
        if !((PACKET_HEADER_BYTES..=TCP_MTU).contains(&size)) {
            return Err(AdminCodecError::InvalidSize(size));
        }
        self.buf[0] = (size & 0xff) as u8;
        self.buf[1] = ((size >> 8) & 0xff) as u8;
        Ok(self.buf.freeze())
    }
}

#[derive(Debug)]
pub struct AdminPacketView {
    data: Bytes,
    pos: usize,
    ty: PacketAdminType,
}

impl AdminPacketView {
    pub fn try_parse(src: &[u8]) -> Result<Option<(Self, usize)>, AdminCodecError> {
        if src.len() < PACKET_SIZE_BYTES {
            return Ok(None);
        }
        let size = u16::from_le_bytes([src[0], src[1]]) as usize;
        if !((PACKET_HEADER_BYTES..=TCP_MTU).contains(&size)) {
            return Err(AdminCodecError::InvalidSize(size));
        }
        if src.len() < size {
            return Ok(None);
        }
        let ty = PacketAdminType::from_u8(src[2]).ok_or(AdminCodecError::Unknown(src[2]))?;
        Ok(Some((
            Self {
                data: Bytes::copy_from_slice(&src[..size]),
                pos: PACKET_HEADER_BYTES,
                ty,
            },
            size,
        )))
    }
    pub fn packet_type(&self) -> PacketAdminType {
        self.ty
    }
    pub fn recv_u8(&mut self) -> Result<u8, AdminCodecError> {
        if self.pos >= self.data.len() {
            return Err(AdminCodecError::Short);
        }
        let v = self.data[self.pos];
        self.pos += 1;
        Ok(v)
    }
    pub fn recv_string(&mut self) -> Result<String, AdminCodecError> {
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
        Err(AdminCodecError::Short)
    }
}

/// ServerProtocol greeting: version byte.
pub fn build_server_protocol() -> Result<Bytes, AdminCodecError> {
    let mut p = AdminPacketBuilder::new(PacketAdminType::ServerProtocol);
    p.send_u8(NETWORK_GAME_ADMIN_VERSION);
    p.finish()
}

pub fn build_server_welcome(server_name: &str, revision: &str) -> Result<Bytes, AdminCodecError> {
    let mut p = AdminPacketBuilder::new(PacketAdminType::ServerWelcome);
    p.send_string(server_name);
    p.send_string(revision);
    p.finish()
}

pub fn build_rcon_result(colour: u16, result: &str) -> Result<Bytes, AdminCodecError> {
    let mut p = AdminPacketBuilder::new(PacketAdminType::ServerRcon);
    p.send_u16(colour);
    p.send_string(result);
    p.finish()
}

pub fn build_rcon_end(command: &str) -> Result<Bytes, AdminCodecError> {
    let mut p = AdminPacketBuilder::new(PacketAdminType::ServerRconEnd);
    p.send_string(command);
    p.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protocol_version() {
        let raw = build_server_protocol().unwrap();
        let (mut v, _) = AdminPacketView::try_parse(&raw).unwrap().unwrap();
        assert_eq!(v.packet_type(), PacketAdminType::ServerProtocol);
        assert_eq!(v.recv_u8().unwrap(), NETWORK_GAME_ADMIN_VERSION);
    }
}
