use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use everyone_protocol::MAX_MESSAGE_SIZE;
use everyone_protocol::codec::{IncomingMessage, OutgoingMessage};
use everyone_protocol::message_types::{
    EveryoneCommand, MessageType, NoticeSeverity, PlayerColors, PlayerFeature, Vector3,
};
use everyone_protocol::payloads::{
    ChatBroadcastPayload, CollectibleNearbyPayload, CommandPayload, JoinAcceptedPayload,
    JoinPayload, NoteBroadcastPayload, PlayerInfoPayload, PlayerUpdateBroadcastPayload,
    PlayerUpdatePayload,
};

use crate::client::{Client, SystemMessageKind};
use crate::config;
use crate::events::Event;
use crate::rai_pal;

const RETRY_INTERVAL: Duration = Duration::from_secs(2);
const SEND_INTERVAL: Duration = Duration::from_millis(100);
const READ_POLL_INTERVAL: Duration = Duration::from_millis(50);

#[cfg(feature = "overlay")]
const CONNECTED_TEXT: &str = "connected";
#[cfg(feature = "overlay")]
const AUTH_FAILED_TEXT: &str = "Authentication failed. Keep Rai Pal open, and make sure you're signed in within the app. Retrying...";

#[cfg(feature = "overlay")]
fn report_status(client: &Client, text: &str, kind: SystemMessageKind, _connected: bool) {
    client.add_system_chat(text, kind);
}

#[cfg(feature = "overlay")]
fn report_connecting(client: &Client) {
    report_status(
        client,
        &format!("connecting to {} ...", client.config.server()),
        SystemMessageKind::Info,
        false,
    );
}

pub fn spawn(client: Arc<Client>) {
    thread::spawn(move || {
        while !client.is_shutdown() {
            match run_session(&client) {
                Ok(()) => {}
                Err(err) => log::warn!("Everyone network error: {err:#}. Reconnecting..."),
            }

            if client.status.is_connected() {
                client.status.set_connected(false);
                client.clear_players();
                client.clear_notes();
                client.clear_collectibles();
                client.set_local_info(Vec::new());
                client.set_local_pet_count(0);
                client.clear_chat();
                client.events.push(Event::disconnected());
                #[cfg(feature = "overlay")]
                report_connecting(&client);
            }

            if client.is_shutdown() {
                return;
            }

            while client.is_fatal() && !client.is_shutdown() {
                thread::sleep(Duration::from_millis(50));
            }

            sleep_interruptible(&client, RETRY_INTERVAL);
        }
    });
}

fn run_session(client: &Arc<Client>) -> Result<()> {
    let _ = client.take_reconnect_request();

    #[cfg(feature = "overlay")]
    report_connecting(client);

    // Any failure here means we could not authenticate with Rai Pal, whether it
    // is not running, not listening, or not signed in.
    let token = match rai_pal::fetch_token(&client.config) {
        Ok(token) => token,
        Err(err) => {
            #[cfg(feature = "overlay")]
            report_status(client, AUTH_FAILED_TEXT, SystemMessageKind::Error, false);
            return Err(err);
        }
    };

    let address = client.config.server_socket_addr()?;

    let mut stream = TcpStream::connect_timeout(&address, config::CONNECT_TIMEOUT)
        .with_context(|| format!("failed to connect to {}", client.config.server()))?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(READ_POLL_INTERVAL))?;
    stream.set_write_timeout(Some(config::IO_TIMEOUT))?;

    let base_scale = client.local.base_scale();
    let colors = crate::user_colors::get();
    send_player_join(
        &mut stream,
        &client.config.game_name,
        base_scale,
        &token,
        colors,
    )?;

    log::info!("Connected to Everyone server at {}", client.config.server());
    client.status.set_connected(true);
    client.events.push(Event::connected());
    #[cfg(feature = "overlay")]
    report_status(client, CONNECTED_TEXT, SystemMessageKind::Success, true);

    let mut read_buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let connected_server = client.config.server();
    let mut last_update = Instant::now()
        .checked_sub(SEND_INTERVAL)
        .unwrap_or_else(Instant::now);

    loop {
        if client.is_shutdown() {
            return Ok(());
        }

        if client.take_reconnect_request() {
            log::info!("Reconnect requested; reconnecting");
            return Ok(());
        }

        let current_server = client.config.server();
        if current_server != connected_server {
            log::info!(
                "Server settings changed from {connected_server} to {current_server}; reconnecting"
            );
            return Ok(());
        }

        if client.local.base_scale() != base_scale {
            log::info!("Base scale changed; reconnecting");
            return Ok(());
        }

        if last_update.elapsed() >= SEND_INTERVAL {
            send_local_update(&mut stream, client)?;
            last_update = Instant::now();
        }

        for message in client.take_outgoing() {
            write_frame(&mut stream, &message)?;
        }

        match stream.read(&mut chunk) {
            Ok(0) => return Ok(()),
            Ok(count) => {
                if let Some(bytes) = chunk.get(..count) {
                    read_buffer.extend_from_slice(bytes);
                }
                process_frames(client, &mut read_buffer)?;
            }
            Err(err) if matches!(err.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(err) => return Err(err.into()),
        }
    }
}

fn process_frames(client: &Arc<Client>, read_buffer: &mut Vec<u8>) -> Result<()> {
    loop {
        if read_buffer.len() < 4 {
            return Ok(());
        }

        let length = i32::from_be_bytes(read_buffer[0..4].try_into().expect("4 bytes"));
        if length <= 0 || length as usize > MAX_MESSAGE_SIZE {
            bail!("invalid frame length {length}");
        }

        let total = 4 + length as usize;
        if read_buffer.len() < total {
            return Ok(());
        }

        let frame = read_buffer[4..total].to_vec();
        read_buffer.drain(0..total);

        if let Err(err) = dispatch(client, &frame) {
            log::warn!("Failed to handle server message: {err:#}");
        }
    }
}

fn dispatch(client: &Arc<Client>, frame: &[u8]) -> Result<()> {
    let mut incoming = IncomingMessage::new(frame)?;

    match incoming.message_type {
        MessageType::JoinAccepted => {
            let payload = incoming.read_payload::<JoinAcceptedPayload>()?;
            client.set_self_player_id(payload.player_id);
        }
        MessageType::PlayerInfo => {
            let payload = incoming.read_payload::<PlayerInfoPayload>()?;
            if payload.player_id == client.self_player_id() {
                crate::user_colors::set(payload.colors);
                client.set_features(payload.features);
                client.set_local_info(payload.collected);
                client.set_self_name(payload.player_name);
                if !payload.features.allows(PlayerFeature::Voice) {
                    client.set_voice_enabled(false);
                }
            } else {
                if client.set_player_info(
                    payload.player_id,
                    payload.player_name,
                    payload.features,
                    payload.collected,
                    payload.colors,
                ) {
                    client.events.push(Event::player_join(payload.player_id));
                }
            }
        }
        MessageType::PlayerUpdate => {
            let payload = incoming.read_payload::<PlayerUpdateBroadcastPayload>()?;

            if payload.player_id >= 0
                && client.local.has_scene()
                && payload.scene != client.local.scene()
            {
                return Ok(());
            }

            let position = rescale_position(
                payload.position,
                payload.base_scale,
                client.local.base_scale(),
            );
            client.set_player(
                payload.player_id,
                position,
                payload.rotation,
                payload.origin,
                payload.scale_signs,
            );

            client.events.push(Event::player_update(
                payload.player_id,
                payload.scene,
                payload.origin,
                client.player_pet_count(payload.player_id),
                payload.scale_signs,
                position,
                payload.rotation,
            ));
        }
        MessageType::Note => {
            let payload = incoming.read_payload::<NoteBroadcastPayload>()?;
            log::info!(
                "Received note from {} (origin {}, position {:.1},{:.1},{:.1}) for scene {}",
                payload.player_name,
                payload.origin,
                payload.position.x,
                payload.position.y,
                payload.position.z,
                client.local.scene()
            );
            let text = if payload.player_name.is_empty() {
                payload.text.clone()
            } else {
                format!("{}: {}", payload.player_name, payload.text)
            };
            let position = rescale_position(
                payload.position,
                payload.base_scale,
                client.local.base_scale(),
            );
            client.add_note(position, payload.origin, text);
            client.events.push(Event::note(position, payload.origin));
        }
        MessageType::Chat => {
            let payload = incoming.read_payload::<ChatBroadcastPayload>()?;
            client.add_chat(payload.player_name, payload.text);
        }
        MessageType::CollectibleNearby => {
            let payload = incoming.read_payload::<CollectibleNearbyPayload>()?;
            let position = rescale_position(
                payload.position,
                payload.base_scale,
                client.local.base_scale(),
            );
            client.set_collectible(payload.collectible_id, position, payload.origin);
            client.events.push(Event::collectible_nearby(
                payload.collectible_id,
                position,
                payload.origin,
            ));
        }
        MessageType::Command => {
            let payload = incoming.read_payload::<CommandPayload>()?;
            match payload.command {
                EveryoneCommand::SpawnPlayer => client.debug_spawn_player(),
                EveryoneCommand::Record => client.debug_toggle_record(),
                _ => {}
            }
        }
        MessageType::Notice => {
            let payload = incoming.read_notice()?;
            let kind = match payload.severity {
                NoticeSeverity::Info => SystemMessageKind::Info,
                NoticeSeverity::Error => SystemMessageKind::Error,
                NoticeSeverity::Success => SystemMessageKind::Success,
            };
            if payload.fatal {
                client.set_fatal();
            }
            log::info!("Server notice for {:?}: {}", payload.action, payload.text);
            client.add_system_chat(&payload.text, kind);
        }
        other => {
            return Err(anyhow!("unexpected message type {other:?}"));
        }
    }

    Ok(())
}

fn rescale_position(
    position: everyone_protocol::message_types::Vector3,
    source_scale: f32,
    local_scale: f32,
) -> everyone_protocol::message_types::Vector3 {
    let factor = valid_scale(source_scale) / valid_scale(local_scale);
    Vector3 {
        x: position.x * factor,
        y: position.y * factor,
        z: position.z * factor,
    }
}

fn valid_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

fn send_player_join(
    stream: &mut TcpStream,
    game_name: &str,
    base_scale: f32,
    token: &str,
    colors: PlayerColors,
) -> Result<()> {
    let message = OutgoingMessage::from_payload(&JoinPayload {
        game_name: game_name.to_string(),
        base_scale,
        oauth_token: token.to_string(),
        client_version: crate::VERSION.to_string(),
        colors,
    })?;
    write_frame(stream, message.as_slice())
}

fn send_local_update(stream: &mut TcpStream, client: &Arc<Client>) -> Result<()> {
    if !client.local.has_transform() {
        return Ok(());
    }

    let message = OutgoingMessage::from_payload(&PlayerUpdatePayload {
        scene: client.local.scene(),
        position: client.local.position(),
        rotation: client.local.rotation(),
        scale_signs: client.local.scale_signs(),
        origin: client.local.origin(),
    })?;
    write_frame(stream, message.as_slice())
}

fn write_frame(stream: &mut TcpStream, message: &[u8]) -> Result<()> {
    let header = (message.len() as i32).to_be_bytes();
    stream.write_all(&header)?;
    stream.write_all(message)?;
    Ok(())
}

fn sleep_interruptible(client: &Arc<Client>, duration: Duration) {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline
        && !client.is_shutdown()
        && !client.has_reconnect_request()
    {
        thread::sleep(Duration::from_millis(50));
    }
}
