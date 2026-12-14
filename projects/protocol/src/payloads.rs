use anyhow::{Result, anyhow};

use crate::codec::{IncomingMessage, OutgoingMessage};
use crate::message_types::{
    Bool3, ClientAction, EveryoneCommand, MessageType, NoticeSeverity, PlayerColors, PlayerFeatures,
    Quaternion, Vector3,
};

pub trait MessageDecode: Sized {
    const TYPE: MessageType;
    fn decode_body(message: &mut IncomingMessage<'_>) -> Result<Self>;
}

pub trait MessageEncode {
    const TYPE: MessageType;
    fn encode_body(&self, message: &mut OutgoingMessage) -> Result<()>;

    fn to_outgoing_message(&self) -> Result<OutgoingMessage> {
        let mut message = OutgoingMessage::start(Self::TYPE)?;
        self.encode_body(&mut message)?;
        Ok(message)
    }
}

#[derive(Debug, Clone)]
pub struct NoticePayload {
    pub severity: NoticeSeverity,
    pub action: ClientAction,
    pub text: String,
    pub fatal: bool,
}

impl MessageDecode for NoticePayload {
    const TYPE: MessageType = MessageType::Notice;

    fn decode_body(message: &mut IncomingMessage<'_>) -> Result<Self> {
        let severity = message.read_i32()?;
        let severity = NoticeSeverity::try_from(severity)
            .map_err(|_| anyhow!("invalid notice severity {severity}"))?;
        let action = message.read_i32()?;
        let action = ClientAction::try_from(action)
            .map_err(|_| anyhow!("invalid notice action {action}"))?;
        Ok(Self {
            severity,
            action,
            text: message.read_string()?,
            fatal: message.read_bool()?,
        })
    }
}

impl MessageEncode for NoticePayload {
    const TYPE: MessageType = MessageType::Notice;

    fn encode_body(&self, message: &mut OutgoingMessage) -> Result<()> {
        message.add_i32(self.severity as i32)?;
        message.add_i32(self.action as i32)?;
        message.add_string(&self.text)?;
        message.add_bool(self.fatal)
    }
}

#[derive(Debug, Clone)]
pub struct JoinPayload {
    pub game_name: String,
    pub base_scale: f32,
    pub oauth_token: String,
    pub client_version: String,
    pub colors: PlayerColors,
}

impl MessageDecode for JoinPayload {
    const TYPE: MessageType = MessageType::Join;

    fn decode_body(message: &mut IncomingMessage<'_>) -> Result<Self> {
        Ok(Self {
            game_name: message.read_string()?,
            base_scale: message.read_f32()?,
            oauth_token: message.read_string()?,
            client_version: message.read_string()?,
            colors: message.read_player_colors()?,
        })
    }
}

impl MessageEncode for JoinPayload {
    const TYPE: MessageType = MessageType::Join;

    fn encode_body(&self, message: &mut OutgoingMessage) -> Result<()> {
        message.add_string(&self.game_name)?;
        message.add_f32(self.base_scale)?;
        message.add_string(&self.oauth_token)?;
        message.add_string(&self.client_version)?;
        message.add_player_colors(self.colors)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PlayerUpdatePayload {
    pub scene: i32,
    pub position: Vector3,
    pub rotation: Quaternion,
    pub scale_signs: Bool3,
    pub origin: i32,
}

impl MessageDecode for PlayerUpdatePayload {
    const TYPE: MessageType = MessageType::PlayerUpdate;

    fn decode_body(message: &mut IncomingMessage<'_>) -> Result<Self> {
        Ok(Self {
            scene: message.read_i32()?,
            position: message.read_vector3()?,
            rotation: message.read_quaternion()?,
            scale_signs: message.read_bool3()?,
            origin: message.read_i32()?,
        })
    }
}

impl MessageEncode for PlayerUpdatePayload {
    const TYPE: MessageType = MessageType::PlayerUpdate;

    fn encode_body(&self, message: &mut OutgoingMessage) -> Result<()> {
        message.add_i32(self.scene)?;
        message.add_vector3(self.position)?;
        message.add_quaternion(self.rotation)?;
        message.add_bool3(self.scale_signs)?;
        message.add_i32(self.origin)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct JoinAcceptedPayload {
    pub player_id: i32,
}

impl MessageDecode for JoinAcceptedPayload {
    const TYPE: MessageType = MessageType::JoinAccepted;

    fn decode_body(message: &mut IncomingMessage<'_>) -> Result<Self> {
        Ok(Self {
            player_id: message.read_i32()?,
        })
    }
}

impl MessageEncode for JoinAcceptedPayload {
    const TYPE: MessageType = MessageType::JoinAccepted;

    fn encode_body(&self, message: &mut OutgoingMessage) -> Result<()> {
        message.add_i32(self.player_id)
    }
}

#[derive(Debug, Clone)]
pub struct PlayerInfoPayload {
    pub player_id: i32,
    pub player_name: String,
    pub features: PlayerFeatures,
    pub collected: Vec<i32>,
    pub colors: PlayerColors,
}

impl MessageDecode for PlayerInfoPayload {
    const TYPE: MessageType = MessageType::PlayerInfo;

    fn decode_body(message: &mut IncomingMessage<'_>) -> Result<Self> {
        let player_id = message.read_i32()?;
        let player_name = message.read_string()?;
        let features = PlayerFeatures::from_bits(message.read_i32()? as u32);
        let count = message.read_i32()?;
        if count < 0 {
            return Err(anyhow!("invalid collected count {count}"));
        }
        let mut collected = Vec::new();
        for _ in 0..count {
            collected.push(message.read_i32()?);
        }
        Ok(Self {
            player_id,
            player_name,
            features,
            collected,
            colors: message.read_player_colors()?,
        })
    }
}

impl MessageEncode for PlayerInfoPayload {
    const TYPE: MessageType = MessageType::PlayerInfo;

    fn encode_body(&self, message: &mut OutgoingMessage) -> Result<()> {
        message.add_i32(self.player_id)?;
        message.add_string(&self.player_name)?;
        message.add_i32(self.features.bits() as i32)?;
        message.add_i32(self.collected.len() as i32)?;
        for collectible_id in &self.collected {
            message.add_i32(*collectible_id)?;
        }
        message.add_player_colors(self.colors)?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct ChatCreatePayload {
    pub text: String,
}

impl MessageDecode for ChatCreatePayload {
    const TYPE: MessageType = MessageType::Chat;

    fn decode_body(message: &mut IncomingMessage<'_>) -> Result<Self> {
        Ok(Self {
            text: message.read_string()?,
        })
    }
}

impl MessageEncode for ChatCreatePayload {
    const TYPE: MessageType = MessageType::Chat;

    fn encode_body(&self, message: &mut OutgoingMessage) -> Result<()> {
        message.add_string(&self.text)
    }
}

#[derive(Debug, Clone)]
pub struct ChatBroadcastPayload {
    pub player_name: String,
    pub text: String,
    pub is_self: bool,
}

impl MessageEncode for ChatBroadcastPayload {
    const TYPE: MessageType = MessageType::Chat;

    fn encode_body(&self, message: &mut OutgoingMessage) -> Result<()> {
        message.add_string(&self.player_name)?;
        message.add_string(&self.text)?;
        message.add_bool(self.is_self)?;
        Ok(())
    }
}

impl MessageDecode for ChatBroadcastPayload {
    const TYPE: MessageType = MessageType::Chat;

    fn decode_body(message: &mut IncomingMessage<'_>) -> Result<Self> {
        Ok(Self {
            player_name: message.read_string()?,
            text: message.read_string()?,
            is_self: message.read_bool()?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct CommandPayload {
    pub command: EveryoneCommand,
    pub argument: String,
}

impl MessageDecode for CommandPayload {
    const TYPE: MessageType = MessageType::Command;

    fn decode_body(message: &mut IncomingMessage<'_>) -> Result<Self> {
        let value = message.read_i32()?;
        let command =
            EveryoneCommand::try_from(value).map_err(|_| anyhow!("invalid command id {value}"))?;
        Ok(Self {
            command,
            argument: message.read_string()?,
        })
    }
}

impl MessageEncode for CommandPayload {
    const TYPE: MessageType = MessageType::Command;

    fn encode_body(&self, message: &mut OutgoingMessage) -> Result<()> {
        message.add_i32(self.command as i32)?;
        message.add_string(&self.argument)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PlayerUpdateBroadcastPayload {
    pub player_id: i32,
    pub scene: i32,
    pub base_scale: f32,
    pub position: Vector3,
    pub rotation: Quaternion,
    pub scale_signs: Bool3,
    pub origin: i32,
}

impl MessageEncode for PlayerUpdateBroadcastPayload {
    const TYPE: MessageType = MessageType::PlayerUpdate;

    fn encode_body(&self, message: &mut OutgoingMessage) -> Result<()> {
        message.add_i32(self.player_id)?;
        message.add_i32(self.scene)?;
        message.add_f32(self.base_scale)?;
        message.add_vector3(self.position)?;
        message.add_quaternion(self.rotation)?;
        message.add_bool3(self.scale_signs)?;
        message.add_i32(self.origin)?;
        Ok(())
    }
}

impl MessageDecode for PlayerUpdateBroadcastPayload {
    const TYPE: MessageType = MessageType::PlayerUpdate;

    fn decode_body(message: &mut IncomingMessage<'_>) -> Result<Self> {
        Ok(Self {
            player_id: message.read_i32()?,
            scene: message.read_i32()?,
            base_scale: message.read_f32()?,
            position: message.read_vector3()?,
            rotation: message.read_quaternion()?,
            scale_signs: message.read_bool3()?,
            origin: message.read_i32()?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct NoteBroadcastPayload {
    pub player_name: String,
    pub position: Vector3,
    pub base_scale: f32,
    pub text: String,
    pub origin: i32,
}

impl MessageEncode for NoteBroadcastPayload {
    const TYPE: MessageType = MessageType::Note;

    fn encode_body(&self, message: &mut OutgoingMessage) -> Result<()> {
        message.add_string(&self.player_name)?;
        message.add_vector3(self.position)?;
        message.add_f32(self.base_scale)?;
        message.add_string(&self.text)?;
        message.add_i32(self.origin)?;
        Ok(())
    }
}

impl MessageDecode for NoteBroadcastPayload {
    const TYPE: MessageType = MessageType::Note;

    fn decode_body(message: &mut IncomingMessage<'_>) -> Result<Self> {
        Ok(Self {
            player_name: message.read_string()?,
            position: message.read_vector3()?,
            base_scale: message.read_f32()?,
            text: message.read_string()?,
            origin: message.read_i32()?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct CollectibleNearbyPayload {
    pub player_name: String,
    pub collectible_id: i32,
    pub position: Vector3,
    pub base_scale: f32,
    pub origin: i32,
}

impl MessageEncode for CollectibleNearbyPayload {
    const TYPE: MessageType = MessageType::CollectibleNearby;

    fn encode_body(&self, message: &mut OutgoingMessage) -> Result<()> {
        message.add_string(&self.player_name)?;
        message.add_i32(self.collectible_id)?;
        message.add_vector3(self.position)?;
        message.add_f32(self.base_scale)?;
        message.add_i32(self.origin)?;
        Ok(())
    }
}

impl MessageDecode for CollectibleNearbyPayload {
    const TYPE: MessageType = MessageType::CollectibleNearby;

    fn decode_body(message: &mut IncomingMessage<'_>) -> Result<Self> {
        Ok(Self {
            player_name: message.read_string()?,
            collectible_id: message.read_i32()?,
            position: message.read_vector3()?,
            base_scale: message.read_f32()?,
            origin: message.read_i32()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notice_round_trip() {
        let payload = NoticePayload {
            severity: NoticeSeverity::Error,
            action: ClientAction::Command,
            text: "something went wrong".to_string(),
            fatal: true,
        };

        let message = payload.to_outgoing_message().expect("encode notice");
        let mut incoming = IncomingMessage::new(message.as_slice()).expect("parse notice");
        let decoded = incoming.read_notice().expect("decode notice");

        assert_eq!(decoded.severity, payload.severity);
        assert_eq!(decoded.action, payload.action);
        assert_eq!(decoded.text, payload.text);
        assert_eq!(decoded.fatal, payload.fatal);
    }
}
