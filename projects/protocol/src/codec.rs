use anyhow::{Result, anyhow, bail};

use crate::{
    MAX_MESSAGE_SIZE,
    message_types::{Bool3, MessageType, Quaternion, Vector3},
    payloads::{MessageDecode, MessageEncode},
};

use super::payloads::{
    CollectibleTouchedPayload, CommandPayload, NoteCreatePayload, PlayerInfoRequestPayload,
    PlayerJoinPayload, PlayerUpdatePayload,
};

pub struct IncomingMessage<'a> {
    bytes: &'a [u8],
    count: usize,
    pub message_type: MessageType,
}

impl<'a> IncomingMessage<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self> {
        let mut msg = Self {
            bytes,
            count: 0,
            message_type: MessageType::PlayerJoin,
        };
        let message_type_raw = msg.read_i32()?;
        let message_type = MessageType::try_from(message_type_raw)
            .map_err(|_| anyhow!("invalid message type: {message_type_raw}"))?;
        msg.message_type = message_type;
        Ok(msg)
    }

    pub fn read_string(&mut self) -> Result<String> {
        let len = self.read_i32()?;
        if len < 0 {
            bail!("message read out of bounds");
        }
        let len = len as usize;
        if self.count + len > self.bytes.len() {
            bail!("message read out of bounds");
        }
        let slice = &self.bytes[self.count..self.count + len];
        self.count += len;
        String::from_utf8(slice.to_vec()).map_err(|_| anyhow!("invalid utf8 in message"))
    }

    pub fn read_i32(&mut self) -> Result<i32> {
        if self.count + 4 > self.bytes.len() {
            bail!("message read out of bounds");
        }
        let value = ((self.bytes[self.count] as i32) << 24)
            | ((self.bytes[self.count + 1] as i32) << 16)
            | ((self.bytes[self.count + 2] as i32) << 8)
            | (self.bytes[self.count + 3] as i32);
        self.count += 4;
        Ok(value)
    }

    pub fn read_bool(&mut self) -> Result<bool> {
        if self.count + 1 > self.bytes.len() {
            bail!("message read out of bounds");
        }
        let value = self.bytes[self.count] != 0;
        self.count += 1;
        Ok(value)
    }

    pub fn read_f32(&mut self) -> Result<f32> {
        let bits = self.read_i32()? as u32;
        Ok(f32::from_bits(bits))
    }

    pub fn read_vector3(&mut self) -> Result<Vector3> {
        Ok(Vector3 {
            x: self.read_f32()?,
            y: self.read_f32()?,
            z: self.read_f32()?,
        })
    }

    pub fn read_quaternion(&mut self) -> Result<Quaternion> {
        Ok(Quaternion {
            x: self.read_f32()?,
            y: self.read_f32()?,
            z: self.read_f32()?,
            w: self.read_f32()?,
        })
    }

    pub fn read_bool3(&mut self) -> Result<Bool3> {
        Ok(Bool3 {
            x: self.read_bool()?,
            y: self.read_bool()?,
            z: self.read_bool()?,
        })
    }

    pub fn read_payload<T: MessageDecode>(&mut self) -> Result<T> {
        if self.message_type != T::TYPE {
            bail!(
                "message type mismatch: expected {:?}, got {:?}",
                T::TYPE,
                self.message_type
            );
        }
        T::decode_body(self)
    }

    pub fn read_player_join(&mut self) -> Result<PlayerJoinPayload> {
        self.read_payload::<PlayerJoinPayload>()
    }

    pub fn read_player_update(&mut self) -> Result<PlayerUpdatePayload> {
        self.read_payload::<PlayerUpdatePayload>()
    }

    pub fn read_player_info_request(&mut self) -> Result<PlayerInfoRequestPayload> {
        self.read_payload::<PlayerInfoRequestPayload>()
    }

    pub fn read_note_create(&mut self) -> Result<NoteCreatePayload> {
        self.read_payload::<NoteCreatePayload>()
    }

    pub fn read_command(&mut self) -> Result<CommandPayload> {
        self.read_payload::<CommandPayload>()
    }

    pub fn read_collectible_touched(&mut self) -> Result<CollectibleTouchedPayload> {
        self.read_payload::<CollectibleTouchedPayload>()
    }
}

pub struct OutgoingMessage {
    bytes: [u8; MAX_MESSAGE_SIZE],
    count: usize,
}

impl OutgoingMessage {
    pub fn start(message_type: MessageType) -> Result<Self> {
        let mut msg = Self {
            bytes: [0; MAX_MESSAGE_SIZE],
            count: 0,
        };
        msg.add_i32(message_type as i32)?;
        Ok(msg)
    }

    fn ensure_capacity(&self, add_count: usize) -> Result<()> {
        if self.count + add_count > MAX_MESSAGE_SIZE {
            bail!("message exceeds max size");
        }
        Ok(())
    }

    pub fn add_string(&mut self, value: &str) -> Result<()> {
        let bytes = value.as_bytes();
        self.ensure_capacity(4 + bytes.len())?;
        self.add_i32(bytes.len() as i32)?;
        let end = self.count + bytes.len();
        self.bytes[self.count..end].copy_from_slice(bytes);
        self.count = end;
        Ok(())
    }

    pub fn add_i32(&mut self, value: i32) -> Result<()> {
        self.ensure_capacity(4)?;
        self.bytes[self.count] = (value >> 24) as u8;
        self.bytes[self.count + 1] = (value >> 16) as u8;
        self.bytes[self.count + 2] = (value >> 8) as u8;
        self.bytes[self.count + 3] = value as u8;
        self.count += 4;
        Ok(())
    }

    pub fn add_f32(&mut self, value: f32) -> Result<()> {
        self.add_i32(value.to_bits() as i32)
    }

    pub fn add_bool(&mut self, value: bool) -> Result<()> {
        self.ensure_capacity(1)?;
        self.bytes[self.count] = if value { 1 } else { 0 };
        self.count += 1;
        Ok(())
    }

    pub fn add_vector3(&mut self, value: Vector3) -> Result<()> {
        self.add_f32(value.x)?;
        self.add_f32(value.y)?;
        self.add_f32(value.z)?;
        Ok(())
    }

    pub fn add_quaternion(&mut self, value: Quaternion) -> Result<()> {
        self.add_f32(value.x)?;
        self.add_f32(value.y)?;
        self.add_f32(value.z)?;
        self.add_f32(value.w)?;
        Ok(())
    }

    pub fn add_bool3(&mut self, value: Bool3) -> Result<()> {
        self.add_bool(value.x)?;
        self.add_bool(value.y)?;
        self.add_bool(value.z)?;
        Ok(())
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.count]
    }

    pub fn from_payload<T: MessageEncode>(payload: &T) -> Result<Self> {
        payload.to_outgoing_message()
    }
}
