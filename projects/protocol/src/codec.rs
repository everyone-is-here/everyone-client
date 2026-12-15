use anyhow::{Result, anyhow, bail};

use crate::{
    MAX_MESSAGE_SIZE,
    message_types::{Bool3, MessageType, PlayerColor, PlayerColors, Quaternion, Vector3},
    payloads::{MessageDecode, MessageEncode},
};

use super::payloads::{CommandPayload, JoinPayload, NoticePayload, PlayerUpdatePayload};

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
            message_type: MessageType::Join,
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
        std::str::from_utf8(slice)
            .map(str::to_owned)
            .map_err(|_| anyhow!("invalid utf8 in message"))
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

    pub fn read_player_color(&mut self) -> Result<PlayerColor> {
        Ok(PlayerColor {
            r: self.read_f32()?,
            g: self.read_f32()?,
            b: self.read_f32()?,
        })
    }

    pub fn read_player_colors(&mut self) -> Result<PlayerColors> {
        Ok(PlayerColors {
            primary: self.read_player_color()?,
            secondary: self.read_player_color()?,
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

    pub fn read_join(&mut self) -> Result<JoinPayload> {
        self.read_payload::<JoinPayload>()
    }

    pub fn read_player_update(&mut self) -> Result<PlayerUpdatePayload> {
        self.read_payload::<PlayerUpdatePayload>()
    }

    pub fn read_command(&mut self) -> Result<CommandPayload> {
        self.read_payload::<CommandPayload>()
    }

    pub fn read_notice(&mut self) -> Result<NoticePayload> {
        self.read_payload::<NoticePayload>()
    }
}

pub struct OutgoingMessage {
    bytes: Vec<u8>,
}

impl OutgoingMessage {
    pub fn start(message_type: MessageType) -> Result<Self> {
        let mut msg = Self {
            bytes: Vec::with_capacity(64),
        };
        msg.add_i32(message_type as i32)?;
        Ok(msg)
    }

    fn ensure_capacity(&self, add_count: usize) -> Result<()> {
        if self.bytes.len() + add_count > MAX_MESSAGE_SIZE {
            bail!("message exceeds max size");
        }
        Ok(())
    }

    pub fn add_string(&mut self, value: &str) -> Result<()> {
        let bytes = value.as_bytes();
        self.ensure_capacity(4 + bytes.len())?;
        self.add_i32(bytes.len() as i32)?;
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    pub fn add_i32(&mut self, value: i32) -> Result<()> {
        self.ensure_capacity(4)?;
        self.bytes.extend_from_slice(&value.to_be_bytes());
        Ok(())
    }

    pub fn add_f32(&mut self, value: f32) -> Result<()> {
        self.add_i32(value.to_bits() as i32)
    }

    pub fn add_bool(&mut self, value: bool) -> Result<()> {
        self.ensure_capacity(1)?;
        self.bytes.push(u8::from(value));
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

    pub fn add_player_color(&mut self, color: PlayerColor) -> Result<()> {
        self.add_f32(color.r)?;
        self.add_f32(color.g)?;
        self.add_f32(color.b)?;
        Ok(())
    }

    pub fn add_player_colors(&mut self, colors: PlayerColors) -> Result<()> {
        self.add_player_color(colors.primary)?;
        self.add_player_color(colors.secondary)?;
        Ok(())
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    pub fn from_payload<T: MessageEncode>(payload: &T) -> Result<Self> {
        payload.to_outgoing_message()
    }
}
