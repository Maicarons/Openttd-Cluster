//! Serialize/deserialize NetworkGameInfo matching refs/OpenTTD network_game_info.cpp (version 7).

use bytes::Bytes;
use otc_constants::{NETWORK_GAME_INFO_VERSION, OTC_NETWORK_REVISION};
use otc_proto_game::{CodecError, PacketBuilder, PacketGameType, PacketView};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrfIdent {
    pub grf_id: u32,
    pub md5: [u8; 16],
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkServerGameInfo {
    pub ticks_playing: u64,
    pub gamescript_version: i32,
    pub gamescript_name: String,
    pub grfs: Vec<GrfIdent>,
    pub calendar_date: u32,
    pub calendar_start: u32,
    pub companies_max: u8,
    pub companies_on: u8,
    pub server_name: String,
    pub server_revision: String,
    pub use_password: bool,
    pub clients_max: u8,
    pub clients_on: u8,
    pub spectators_on: u8,
    pub map_width: u16,
    pub map_height: u16,
    /// 0 temperate, 1 arctic, 2 tropic, 3 toyland
    pub landscape: u8,
    pub dedicated: bool,
    pub send_newgrf_names: bool,
}

impl Default for NetworkServerGameInfo {
    fn default() -> Self {
        Self {
            ticks_playing: 0,
            gamescript_version: -1,
            gamescript_name: String::new(),
            grfs: vec![],
            // OpenTTD epoch: day 0 = 1920-01-01. 10958 days == 1950-01-01 (30y, 8 leap days).
            calendar_date: 10958,
            calendar_start: 10958,
            companies_max: 15,
            companies_on: 0,
            server_name: "OpenTTD Cluster".into(),
            server_revision: OTC_NETWORK_REVISION.into(),
            use_password: false,
            clients_max: 25,
            clients_on: 0,
            spectators_on: 0,
            map_width: 256,
            map_height: 256,
            landscape: 0,
            dedicated: true,
            send_newgrf_names: false,
        }
    }
}

/// Serialize into a ServerGameInfo game packet body (including version).
pub fn serialize_game_info(info: &NetworkServerGameInfo) -> Result<Bytes, CodecError> {
    let mut p = PacketBuilder::with_limit(PacketGameType::ServerGameInfo, 32767);
    write_game_info_body(&mut p, info)?;
    p.finish()
}

pub fn write_game_info_body(
    p: &mut PacketBuilder,
    info: &NetworkServerGameInfo,
) -> Result<(), CodecError> {
    p.send_u8(NETWORK_GAME_INFO_VERSION)?;
    // v7
    p.send_u64(info.ticks_playing)?;
    // v6 NewGRF serialization type: 0 = GrfIdMd5, 1 = GrfIdMd5Name
    p.send_u8(if info.send_newgrf_names { 1 } else { 0 })?;
    // v5 gamescript
    p.send_u32(info.gamescript_version as u32)?;
    p.send_string(&info.gamescript_name)?;
    // v4 GRFs
    let count = info.grfs.len().min(255) as u8;
    p.send_u8(count)?;
    for grf in info.grfs.iter().take(count as usize) {
        p.send_u32(grf.grf_id)?;
        p.send_bytes(&grf.md5)?;
        if info.send_newgrf_names {
            p.send_string(grf.name.as_deref().unwrap_or(""))?;
        }
    }
    // v3 dates
    p.send_u32(info.calendar_date)?;
    p.send_u32(info.calendar_start)?;
    // v2 companies (+ historical max spectators field reused as clients_max in wire)
    p.send_u8(info.companies_max)?;
    p.send_u8(info.companies_on)?;
    p.send_u8(info.clients_max)?;
    // v1
    p.send_string(&info.server_name)?;
    p.send_string(&info.server_revision)?;
    p.send_bool(info.use_password)?;
    p.send_u8(info.clients_max)?;
    p.send_u8(info.clients_on)?;
    p.send_u8(info.spectators_on)?;
    p.send_u16(info.map_width)?;
    p.send_u16(info.map_height)?;
    p.send_u8(info.landscape)?;
    p.send_bool(info.dedicated)?;
    Ok(())
}

/// Parse a ServerGameInfo packet (type already stripped by PacketView).
pub fn deserialize_game_info(pkt: &mut PacketView) -> Result<NetworkServerGameInfo, CodecError> {
    let version = pkt.recv_u8()?;
    if version != NETWORK_GAME_INFO_VERSION {
        // still try to parse v7 layout only
    }
    let mut info = NetworkServerGameInfo::default();
    info.ticks_playing = pkt.recv_u64()?;
    let ser_type = pkt.recv_u8()?;
    info.send_newgrf_names = ser_type == 1;
    info.gamescript_version = pkt.recv_u32()? as i32;
    info.gamescript_name = pkt.recv_string()?;
    let count = pkt.recv_u8()? as usize;
    info.grfs.clear();
    for _ in 0..count {
        let grf_id = pkt.recv_u32()?;
        let md5_bytes = pkt.recv_bytes(16)?;
        let mut md5 = [0u8; 16];
        md5.copy_from_slice(&md5_bytes);
        let name = if info.send_newgrf_names {
            Some(pkt.recv_string()?)
        } else {
            None
        };
        info.grfs.push(GrfIdent { grf_id, md5, name });
    }
    info.calendar_date = pkt.recv_u32()?;
    info.calendar_start = pkt.recv_u32()?;
    info.companies_max = pkt.recv_u8()?;
    info.companies_on = pkt.recv_u8()?;
    let _legacy_spec_max = pkt.recv_u8()?;
    info.server_name = pkt.recv_string()?;
    info.server_revision = pkt.recv_string()?;
    info.use_password = pkt.recv_bool()?;
    info.clients_max = pkt.recv_u8()?;
    info.clients_on = pkt.recv_u8()?;
    info.spectators_on = pkt.recv_u8()?;
    info.map_width = pkt.recv_u16()?;
    info.map_height = pkt.recv_u16()?;
    info.landscape = pkt.recv_u8()?;
    info.dedicated = pkt.recv_bool()?;
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use otc_proto_game::PacketView;

    #[test]
    fn roundtrip_v7_empty_grf() {
        let mut info = NetworkServerGameInfo::default();
        info.server_name = "Test".into();
        info.clients_on = 3;
        info.map_width = 512;
        info.map_height = 512;
        let raw = serialize_game_info(&info).unwrap();
        let (mut pkt, _) = PacketView::try_parse(&raw).unwrap().unwrap();
        assert_eq!(pkt.packet_type(), PacketGameType::ServerGameInfo);
        let back = deserialize_game_info(&mut pkt).unwrap();
        assert_eq!(back.server_name, "Test");
        assert_eq!(back.clients_on, 3);
        assert_eq!(back.map_width, 512);
        assert_eq!(back.ticks_playing, 0);
        assert!(back.dedicated);
    }
}
