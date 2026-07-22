//! Network constants from OpenTTD src/network/core/config.h and network_type.h.

pub const NETWORK_DEFAULT_PORT: u16 = 3979;
pub const OTC_PROTOCOL_MAJOR: u16 = 0;
pub const JGRPP_NETWORK_REVISION: &str = "jgrpp-0.73.0";
pub const OTC_PROTOCOL_REVISION: &str = "otc-0.3.0";
pub const OTC_NETWORK_REVISION: &str = "openttd-jgrpp-0.73.0-otc-0.3.0";
pub const NETWORK_ADMIN_PORT: u16 = 3977;
pub const NETWORK_COORDINATOR_SERVER_PORT: u16 = 3976;
pub const NETWORK_CONTENT_SERVER_PORT: u16 = 3978;
pub const NETWORK_STUN_SERVER_PORT: u16 = 3975;
pub const NETWORK_TURN_SERVER_PORT: u16 = 3974;

pub const NETWORK_GAME_ADMIN_VERSION: u8 = 3;
pub const NETWORK_GAME_INFO_VERSION: u8 = 7;
pub const NETWORK_ERROR_WRONG_REVISION: u8 = 8;

pub const MAX_CLIENTS: u32 = 255;
pub const MAX_ADMINS: u32 = 16;

pub const TCP_MTU: usize = 32767;
pub const COMPAT_MTU: usize = 1460;
pub const UDP_MTU: usize = 1460;

pub const NETWORK_NAME_LENGTH: usize = 80;
pub const NETWORK_REVISION_LENGTH: usize = 33;
pub const NETWORK_PASSWORD_LENGTH: usize = 33;
pub const NETWORK_CLIENT_NAME_LENGTH: usize = 25;
pub const NETWORK_RCONCOMMAND_LENGTH: usize = 500;
pub const NETWORK_CHAT_LENGTH: usize = 900;
pub const NETWORK_MAX_GRF_COUNT: usize = 255;

pub const PACKET_SIZE_BYTES: usize = 2;
pub const PACKET_TYPE_BYTES: usize = 1;
pub const PACKET_HEADER_BYTES: usize = PACKET_SIZE_BYTES + PACKET_TYPE_BYTES;

pub fn is_supported_otc_revision(revision: &str) -> bool {
    let Some(version) = revision
        .strip_prefix("otc-")
        .or_else(|| revision.rsplit_once("-otc-").map(|(_, version)| version))
    else {
        return false;
    };

    let mut components = version.split('.');
    let Some(major) = components.next() else {
        return false;
    };
    let Some(minor) = components.next() else {
        return false;
    };
    let Some(patch) = components.next() else {
        return false;
    };

    components.next().is_none()
        && major
            .parse::<u16>()
            .is_ok_and(|major| major == OTC_PROTOCOL_MAJOR)
        && minor.parse::<u16>().is_ok()
        && patch.parse::<u16>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ports_match_upstream() {
        assert_eq!(NETWORK_DEFAULT_PORT, 3979);
        assert_eq!(NETWORK_ADMIN_PORT, 3977);
        assert_eq!(NETWORK_GAME_ADMIN_VERSION, 3);
    }

    #[test]
    fn accepts_supported_otc_revision() {
        assert_eq!(OTC_NETWORK_REVISION, "openttd-jgrpp-0.73.0-otc-0.3.0");
        assert!(is_supported_otc_revision("openttd-jgrpp-0.73.0-otc-0.3.0"));
        assert!(is_supported_otc_revision("otc-0.3.0"));
    }

    #[test]
    fn rejects_non_otc_or_different_major_revision() {
        assert!(!is_supported_otc_revision("jgrpp-0.73.0"));
        assert!(!is_supported_otc_revision("otc-1.0.0"));
        assert!(!is_supported_otc_revision("otc-0.bad.0"));
    }
}
