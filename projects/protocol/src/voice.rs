use crate::message_types::{Vector3, read_f32_be, write_f32_be};

pub const MAGIC_CLIENT: [u8; 4] = *b"EVVC";
pub const MAGIC_SERVER: [u8; 4] = *b"EVVS";
pub const VERSION: u8 = 1;

pub const KIND_HELLO: u8 = 0;
pub const KIND_AUDIO: u8 = 1;
pub const KIND_WELCOME: u8 = 0;

pub const HEADER_SIZE: usize = 8;
pub const HELLO_HEADER_SIZE: usize = HEADER_SIZE + 2;
pub const CLIENT_AUDIO_HEADER_SIZE: usize = HEADER_SIZE + 4 + 2;
pub const SERVER_AUDIO_HEADER_SIZE: usize = HEADER_SIZE + 4 + 4 + 3 * 4 + 2;

pub const MAX_OPUS_SIZE: usize = 1500;
pub const MAX_PACKET_SIZE: usize = 2048;

pub fn encode_hello(token: &str) -> Vec<u8> {
    let Ok(token_len) = u16::try_from(token.len()) else {
        return Vec::new();
    };

    let mut packet = Vec::with_capacity(HELLO_HEADER_SIZE + token.len());
    write_client_header(&mut packet, KIND_HELLO);
    packet.extend_from_slice(&token_len.to_be_bytes());
    packet.extend_from_slice(token.as_bytes());
    packet
}

pub fn encode_welcome(player_id: i32) -> Vec<u8> {
    let mut packet = Vec::with_capacity(HEADER_SIZE + 4);
    write_server_header(&mut packet, KIND_WELCOME);
    packet.extend_from_slice(&player_id.to_be_bytes());
    packet
}

pub fn encode_audio(sequence: u32, opus: &[u8]) -> Vec<u8> {
    let Ok(opus_len) = u16::try_from(opus.len()) else {
        return Vec::new();
    };

    let mut packet = Vec::with_capacity(CLIENT_AUDIO_HEADER_SIZE + opus.len());
    write_client_header(&mut packet, KIND_AUDIO);
    packet.extend_from_slice(&sequence.to_be_bytes());
    packet.extend_from_slice(&opus_len.to_be_bytes());
    packet.extend_from_slice(opus);
    packet
}

pub fn encode_server_audio(
    player_id: i32,
    sequence: u32,
    position: Vector3,
    opus: &[u8],
) -> Vec<u8> {
    let Ok(opus_len) = u16::try_from(opus.len()) else {
        return Vec::new();
    };

    let mut packet = Vec::with_capacity(SERVER_AUDIO_HEADER_SIZE + opus.len());
    write_server_header(&mut packet, KIND_AUDIO);
    packet.extend_from_slice(&player_id.to_be_bytes());
    packet.extend_from_slice(&sequence.to_be_bytes());
    write_f32_be(&mut packet, position.x);
    write_f32_be(&mut packet, position.y);
    write_f32_be(&mut packet, position.z);
    packet.extend_from_slice(&opus_len.to_be_bytes());
    packet.extend_from_slice(opus);
    packet
}

pub fn read_hello_token(data: &[u8]) -> Option<&str> {
    if data.len() < HELLO_HEADER_SIZE || !is_client_packet(data, KIND_HELLO) {
        return None;
    }
    let token_len = u16::from_be_bytes([data[HEADER_SIZE], data[HEADER_SIZE + 1]]) as usize;
    let end = HELLO_HEADER_SIZE.checked_add(token_len)?;
    if data.len() < end {
        return None;
    }
    std::str::from_utf8(&data[HELLO_HEADER_SIZE..end]).ok()
}

pub fn read_welcome(data: &[u8]) -> Option<i32> {
    if data.len() < HEADER_SIZE + 4 || !is_server_packet(data, KIND_WELCOME) {
        return None;
    }
    Some(i32::from_be_bytes(read_array::<4>(data, HEADER_SIZE)?))
}

pub fn read_audio_packet(data: &[u8]) -> Option<(u32, &[u8])> {
    if data.len() < CLIENT_AUDIO_HEADER_SIZE || !is_client_packet(data, KIND_AUDIO) {
        return None;
    }

    let sequence = u32::from_be_bytes(read_array::<4>(data, HEADER_SIZE)?);
    let opus_len = usize::from(u16::from_be_bytes(read_array::<2>(data, HEADER_SIZE + 4)?));
    if opus_len == 0 || opus_len > MAX_OPUS_SIZE {
        return None;
    }

    let end = CLIENT_AUDIO_HEADER_SIZE.checked_add(opus_len)?;
    if data.len() < end {
        return None;
    }

    Some((sequence, &data[CLIENT_AUDIO_HEADER_SIZE..end]))
}

pub fn read_server_audio(data: &[u8]) -> Option<(i32, Vector3, &[u8])> {
    if data.len() < SERVER_AUDIO_HEADER_SIZE || !is_server_packet(data, KIND_AUDIO) {
        return None;
    }

    let source_id = i32::from_be_bytes(read_array::<4>(data, HEADER_SIZE)?);
    let position = Vector3 {
        x: read_f32_be(data, HEADER_SIZE + 8)?,
        y: read_f32_be(data, HEADER_SIZE + 12)?,
        z: read_f32_be(data, HEADER_SIZE + 16)?,
    };
    let opus_len = usize::from(u16::from_be_bytes(read_array::<2>(data, HEADER_SIZE + 20)?));
    if opus_len == 0 || opus_len > MAX_OPUS_SIZE {
        return None;
    }

    let end = SERVER_AUDIO_HEADER_SIZE.checked_add(opus_len)?;
    if data.len() < end {
        return None;
    }

    Some((source_id, position, &data[SERVER_AUDIO_HEADER_SIZE..end]))
}

fn write_client_header(packet: &mut Vec<u8>, kind: u8) {
    packet.extend_from_slice(&MAGIC_CLIENT);
    packet.push(VERSION);
    packet.push(kind);
    packet.extend_from_slice(&[0, 0]);
}

fn write_server_header(packet: &mut Vec<u8>, kind: u8) {
    packet.extend_from_slice(&MAGIC_SERVER);
    packet.push(VERSION);
    packet.push(kind);
    packet.extend_from_slice(&[0, 0]);
}

fn is_client_packet(data: &[u8], kind: u8) -> bool {
    data.len() >= HEADER_SIZE && data[..4] == MAGIC_CLIENT && data[4] == VERSION && data[5] == kind
}

fn is_server_packet(data: &[u8], kind: u8) -> bool {
    data.len() >= HEADER_SIZE && data[..4] == MAGIC_SERVER && data[4] == VERSION && data[5] == kind
}

fn read_array<const COUNT: usize>(data: &[u8], offset: usize) -> Option<[u8; COUNT]> {
    let end = offset.checked_add(COUNT)?;
    let Ok(array) = data.get(offset..end)?.try_into() else {
        return None;
    };
    Some(array)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_roundtrip() {
        let packet = encode_hello("token-123");
        assert_eq!(&packet[..4], &MAGIC_CLIENT);
        assert_eq!(read_hello_token(&packet), Some("token-123"));
    }

    #[test]
    fn rejects_truncated_hello() {
        let mut packet = encode_hello("abc");
        packet.truncate(HELLO_HEADER_SIZE + 1);
        assert_eq!(read_hello_token(&packet), None);
    }

    #[test]
    fn audio_roundtrip() {
        let packet = encode_audio(7, &[1, 2, 3, 4]);
        assert_eq!(read_audio_packet(&packet), Some((7, &[1u8, 2, 3, 4][..])));
    }

    #[test]
    fn rejects_empty_opus() {
        assert!(read_audio_packet(&encode_audio(0, &[])).is_none());
    }

    #[test]
    fn rejects_truncated_audio() {
        let mut packet = encode_audio(1, &[1, 2, 3, 4]);
        packet.truncate(CLIENT_AUDIO_HEADER_SIZE + 1);
        assert!(read_audio_packet(&packet).is_none());
        assert!(read_audio_packet(&[0u8; 4]).is_none());
    }

    #[test]
    fn welcome_roundtrip() {
        let packet = encode_welcome(12345);
        assert_eq!(read_welcome(&packet), Some(12345));
        assert_eq!(read_welcome(&packet[..6]), None);
    }

    #[test]
    fn server_audio_roundtrip() {
        let position = Vector3 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };
        let packet = encode_server_audio(7, 0, position, &[4, 5, 6]);
        let Some((source_id, parsed, opus)) = read_server_audio(&packet) else {
            panic!("packet should parse");
        };
        assert_eq!(source_id, 7);
        assert!((parsed.x - 1.0).abs() < 1e-6);
        assert!((parsed.y - 2.0).abs() < 1e-6);
        assert!((parsed.z - 3.0).abs() < 1e-6);
        assert_eq!(opus, &[4, 5, 6]);
    }

    #[test]
    fn rejects_mismatched_packets() {
        assert!(read_hello_token(&encode_audio(1, &[1, 2, 3])).is_none());
        assert!(read_welcome(&encode_hello("abc")).is_none());
        assert!(read_server_audio(&encode_audio(1, &[1, 2, 3])).is_none());
        assert!(
            read_audio_packet(&encode_server_audio(1, 0, Vector3::default(), &[1, 2, 3])).is_none()
        );
    }
}
