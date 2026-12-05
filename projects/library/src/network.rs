use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use everyone_protocol::MAX_MESSAGE_SIZE;
use everyone_protocol::codec::{IncomingMessage, OutgoingMessage};
use everyone_protocol::message_types::{EveryoneCommand, MessageType, NoticeSeverity};
use everyone_protocol::payloads::{
    ChatBroadcastPayload, CollectibleNearbyPayload, CommandPayload, NoteBroadcastPayload,
    PlayerInfoRequestPayload, PlayerJoinBroadcastPayload, PlayerJoinPayload,
    PlayerUpdateBroadcastPayload, PlayerUpdatePayload,
};

use crate::client::{Client, SystemMessageKind};
use crate::config;
use crate::events::Event;
use crate::token;

const RETRY_INTERVAL: Duration = Duration::from_secs(2);
const SEND_INTERVAL: Duration = Duration::from_millis(100);
const READ_POLL_INTERVAL: Duration = Duration::from_millis(50);

#[cfg(feature = "overlay")]
const CONNECTING_TEXT: &str = "connecting...";
#[cfg(feature = "overlay")]
const CONNECTED_TEXT: &str = "connected";
#[cfg(feature = "overlay")]
const AUTH_FAILED_TEXT: &str = "Authentication failed. Keep Rai Pal open, and make sure you're signed in within the app. Retrying...";

#[cfg(feature = "overlay")]
fn report_status(client: &Client, text: &str, kind: SystemMessageKind, connected: bool) {
    client.add_system_chat(text, kind);
    crate::overlay::set_connected(connected);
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
                client.clear_chat();
                client.events.push(Event::disconnected());
                #[cfg(feature = "overlay")]
                {
                    crate::overlay::set_connected(false);
                    if !client.is_fatal() {
                        client.add_system_chat(CONNECTING_TEXT, SystemMessageKind::Info);
                    }
                }
            }

            if client.is_fatal() || client.is_shutdown() {
                return;
            }

            sleep_interruptible(&client, RETRY_INTERVAL);
        }
    });
}

fn run_session(client: &Arc<Client>) -> Result<()> {
    // Any failure here means we could not authenticate with Rai Pal, whether it
    // is not running, not listening, or not signed in.
    let token = match token::fetch(&client.config) {
        Ok(token) => token,
        Err(err) => {
            #[cfg(feature = "overlay")]
            report_status(&client, AUTH_FAILED_TEXT, SystemMessageKind::Error, false);
            return Err(err);
        }
    };

    #[cfg(feature = "overlay")]
    report_status(&client, CONNECTING_TEXT, SystemMessageKind::Info, false);

    let address = client.config.server_socket_addr()?;

    let mut stream = TcpStream::connect_timeout(&address, config::CONNECT_TIMEOUT)
        .with_context(|| format!("failed to connect to {}", client.config.server))?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(READ_POLL_INTERVAL))?;
    stream.set_write_timeout(Some(config::IO_TIMEOUT))?;

    send_player_join(&mut stream, &client.config.game_name, &token)?;

    log::info!("Connected to Everyone server at {}", client.config.server);
    client.status.set_connected(true);
    client.events.push(Event::connected());
    client.clear_system_chat();
    #[cfg(feature = "overlay")]
    report_status(&client, CONNECTED_TEXT, SystemMessageKind::Success, true);

    let mut known_names: HashMap<i32, Option<String>> = HashMap::new();
    let mut read_buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut last_update = Instant::now()
        .checked_sub(SEND_INTERVAL)
        .unwrap_or_else(Instant::now);

    loop {
        if client.is_shutdown() {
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
                process_frames(client, &mut stream, &mut known_names, &mut read_buffer)?;
            }
            Err(err) if matches!(err.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(err) => return Err(err.into()),
        }
    }
}

fn process_frames(
    client: &Arc<Client>,
    stream: &mut TcpStream,
    known_names: &mut HashMap<i32, Option<String>>,
    read_buffer: &mut Vec<u8>,
) -> Result<()> {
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

        if let Err(err) = dispatch(client, stream, known_names, &frame) {
            log::warn!("Failed to handle server message: {err:#}");
        }
    }
}

fn dispatch(
    client: &Arc<Client>,
    stream: &mut TcpStream,
    known_names: &mut HashMap<i32, Option<String>>,
    frame: &[u8],
) -> Result<()> {
    let mut incoming = IncomingMessage::new(frame)?;

    match incoming.message_type {
        MessageType::PlayerJoin => {
            let payload = incoming.read_payload::<PlayerJoinBroadcastPayload>()?;
            known_names.insert(payload.player_id, Some(payload.player_name.clone()));
            client.events.push(Event::player_join(payload.player_id));
        }
        MessageType::PlayerUpdate => {
            let payload = incoming.read_payload::<PlayerUpdateBroadcastPayload>()?;

            // The server broadcasts updates before we have a name; request it
            // once and skip updates until the join response resolves it.
            // `None` means "requested".
            let known = known_names.get(&payload.player_id).cloned().flatten();
            if payload.player_id >= 0 && known.is_none() {
                if let std::collections::hash_map::Entry::Vacant(e) =
                    known_names.entry(payload.player_id)
                {
                    e.insert(None);
                    request_player_info(stream, payload.player_id)?;
                }
                return Ok(());
            }

            if payload.player_id >= 0
                && client.local.has_scene()
                && payload.scene != client.local.scene()
            {
                return Ok(());
            }

            if payload.player_id == -1 {
                client.set_local_has_pet(payload.has_pet);
            } else {
                client.set_player(
                    payload.player_id,
                    known.clone().unwrap_or_default(),
                    payload.position,
                    payload.rotation,
                    payload.origin,
                    payload.scale_signs,
                    payload.has_pet,
                );
            }

            client.events.push(Event::player_update(
                payload.player_id,
                payload.scene,
                payload.origin,
                payload.has_pet,
                payload.scale_signs,
                payload.position,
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
            client.add_note(payload.position, payload.origin, text);
            client
                .events
                .push(Event::note(payload.position, payload.origin));
        }
        MessageType::Chat => {
            let payload = incoming.read_payload::<ChatBroadcastPayload>()?;
            client.add_chat(payload.player_name, payload.text, payload.is_self);
        }
        MessageType::CollectibleNearby => {
            let payload = incoming.read_payload::<CollectibleNearbyPayload>()?;
            client.set_collectible(payload.collectible_id, payload.position, payload.origin);
            client.events.push(Event::collectible_nearby(
                payload.collectible_id,
                payload.position,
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

fn send_player_join(stream: &mut TcpStream, game_name: &str, token: &str) -> Result<()> {
    let message = OutgoingMessage::from_payload(&PlayerJoinPayload {
        game_name: game_name.to_string(),
        oauth_token: token.to_string(),
        client_version: crate::VERSION.to_string(),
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

fn request_player_info(stream: &mut TcpStream, player_id: i32) -> Result<()> {
    let message = OutgoingMessage::from_payload(&PlayerInfoRequestPayload {
        other_player_id: player_id,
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
    while Instant::now() < deadline && !client.is_shutdown() {
        thread::sleep(Duration::from_millis(50));
    }
}
