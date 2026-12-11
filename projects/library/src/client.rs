use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use everyone_protocol::codec::OutgoingMessage;
use everyone_protocol::message_types::{
    Bool3, EveryoneCommand, PlayerFeature, PlayerFeatures, Quaternion, Vector3,
};
use everyone_protocol::payloads::{ChatCreatePayload, CommandPayload};

use crate::config::Config;
use crate::debug::DebugState;
use crate::events::{Event, EventQueue};
use crate::local::LocalState;
use crate::network;
use crate::settings::Settings;
use crate::spatial::{quaternion_multiply, rotate_vector};
#[cfg(feature = "audio")]
use crate::voice;

pub const SAMPLE_RATE: u32 = 48_000;
pub const FRAME_SAMPLES: usize = 960;

pub const MAX_QUEUED_SAMPLES: usize = FRAME_SAMPLES * 25;
pub const OPUS_MAX_PACKET_SIZE: usize = 4_000;

pub struct Status {
    connected: AtomicBool,
}

impl Status {
    pub const fn new() -> Self {
        Self {
            connected: AtomicBool::new(false),
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    pub fn set_connected(&self, value: bool) {
        self.connected.store(value, Ordering::Release);
    }
}

impl Default for Status {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone)]
pub struct PlayerRender {
    pub id: i32,
    pub position: Vector3,
    pub rotation: Quaternion,
    pub name: String,
    pub origin: i32,
    pub scale_signs: Bool3,
    pub pet_count: u32,
    pub collected: HashSet<i32>,
    pub render_position: [f32; 3],
    pub render_rotation: [f32; 4],
    pub seeded: bool,
    pub idle: f32,
}

#[derive(Clone)]
pub struct NoteRender {
    pub position: Vector3,
    pub origin: i32,
    pub text: String,
}

#[derive(Clone, Copy)]
pub struct OriginTransform {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
}

impl OriginTransform {
    pub const IDENTITY: Self = Self {
        position: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
    };

    pub fn local_to_world(&self, position: [f32; 3], rotation: [f32; 4]) -> ([f32; 3], [f32; 4]) {
        let offset = rotate_vector(self.rotation, position);
        (
            [
                self.position[0] + offset[0],
                self.position[1] + offset[1],
                self.position[2] + offset[2],
            ],
            quaternion_multiply(self.rotation, rotation),
        )
    }

    pub fn world_to_local(&self, position: [f32; 3], rotation: [f32; 4]) -> ([f32; 3], [f32; 4]) {
        let [x, y, z, w] = self.rotation;
        let inverse = [-x, -y, -z, w];
        let offset = rotate_vector(
            inverse,
            [
                position[0] - self.position[0],
                position[1] - self.position[1],
                position[2] - self.position[2],
            ],
        );
        (offset, quaternion_multiply(inverse, rotation))
    }

    pub fn relative_to(
        &self,
        other: Self,
        position: [f32; 3],
        rotation: [f32; 4],
    ) -> ([f32; 3], [f32; 4]) {
        let (world_position, world_rotation) = self.local_to_world(position, rotation);
        other.world_to_local(world_position, world_rotation)
    }
}

#[derive(Clone, Copy)]
pub struct CollectibleRender {
    pub id: i32,
    pub position: Vector3,
    pub origin: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SystemMessageKind {
    Info,
    Error,
    Success,
}

#[derive(Clone)]
pub struct ChatRender {
    pub player_name: String,
    pub text: String,
    pub received_at: Instant,
    pub is_self: bool,
    pub system: Option<SystemMessageKind>,
}

#[derive(Clone, Copy)]
pub struct PetRender {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
}

const MAX_NOTES: usize = 256;
const MAX_CHAT_MESSAGES: usize = 64;
const SYSTEM_CHAT_NAME: &str = "Everyone";

pub fn pet_count_for(features: PlayerFeatures) -> u32 {
    let mut count = if features.allows(PlayerFeature::RewardHigh) {
        3
    } else if features.allows(PlayerFeature::RewardLow) {
        1
    } else {
        0
    };
    if features.allows(PlayerFeature::CollectibleCollector) {
        count += 1;
    }
    count.min(everyone_protocol::MAX_PETS as u32)
}

pub struct Client {
    pub config: Config,
    pub settings: Mutex<Settings>,
    pub local: LocalState,
    pub events: EventQueue,
    pub status: Status,
    pub mic_buffer: std::sync::Mutex<Vec<f32>>,
    pub outgoing: Mutex<VecDeque<Vec<u8>>>,
    pub players: Mutex<HashMap<i32, PlayerRender>>,
    pub pets: Mutex<HashMap<i32, Vec<PetRender>>>,
    pub self_player_id: AtomicI32,
    pub self_name: Mutex<String>,
    pub local_pet_count: AtomicU32,
    pub local_features: AtomicU32,
    pub local_collected: Mutex<HashSet<i32>>,
    pub notes: Mutex<Vec<NoteRender>>,
    pub collectibles: Mutex<HashMap<i32, CollectibleRender>>,
    pub origins: Mutex<HashMap<i32, OriginTransform>>,
    pub chat: Mutex<VecDeque<ChatRender>>,
    pub render_clock: Mutex<Instant>,
    my_config_poll: Mutex<Instant>,
    pub(crate) debug: Mutex<DebugState>,
    #[cfg(feature = "audio")]
    pub remote_sources: voice::RemoteSources,
    #[cfg(feature = "audio")]
    pub(crate) voice_enabled: AtomicBool,
    #[cfg(feature = "audio")]
    pub(crate) voice_mic_muted: AtomicBool,
    #[cfg(feature = "audio")]
    pub(crate) voice_noise_suppression: AtomicBool,
    #[cfg(feature = "audio")]
    pub(crate) voice_thread_running: AtomicBool,
    #[cfg(feature = "audio")]
    pub(crate) voice_audio_started: AtomicBool,
    #[cfg(feature = "audio")]
    pub(crate) mic: crate::audio::MicManager,
    fatal: AtomicBool,
    shutdown: AtomicBool,
}

impl Client {
    pub fn start(config: Config) -> Arc<Self> {
        let settings = crate::settings::get();
        let global_settings = crate::global_settings::get();
        let client = Arc::new(Self {
            config,
            settings: Mutex::new(settings),
            local: LocalState::new(),
            events: EventQueue::default(),
            status: Status::new(),
            mic_buffer: std::sync::Mutex::new(Vec::new()),
            outgoing: Mutex::new(VecDeque::new()),
            players: Mutex::new(HashMap::new()),
            pets: Mutex::new(HashMap::new()),
            self_player_id: AtomicI32::new(-1),
            self_name: Mutex::new(String::new()),
            local_pet_count: AtomicU32::new(0),
            local_features: AtomicU32::new(0),
            local_collected: Mutex::new(HashSet::new()),
            notes: Mutex::new(Vec::new()),
            collectibles: Mutex::new(HashMap::new()),
            origins: Mutex::new(HashMap::new()),
            chat: Mutex::new(VecDeque::new()),
            render_clock: Mutex::new(Instant::now()),
            my_config_poll: Mutex::new(Instant::now()),
            debug: Mutex::new(DebugState::new()),
            #[cfg(feature = "audio")]
            remote_sources: voice::remote_sources(),
            #[cfg(feature = "audio")]
            voice_enabled: AtomicBool::new(global_settings.voice.enabled),
            #[cfg(feature = "audio")]
            voice_mic_muted: AtomicBool::new(global_settings.voice.mute_mic),
            #[cfg(feature = "audio")]
            voice_noise_suppression: AtomicBool::new(global_settings.voice.noise_suppression),
            #[cfg(feature = "audio")]
            voice_thread_running: AtomicBool::new(false),
            #[cfg(feature = "audio")]
            voice_audio_started: AtomicBool::new(false),
            #[cfg(feature = "audio")]
            mic: crate::audio::MicManager::new(),
            fatal: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
        });

        client.local.set_base_scale(client.settings().base_scale);
        client
            .local
            .set_listener_source(global_settings.voice.listener.overlay_value());

        #[cfg(feature = "audio")]
        {
            client
                .mic
                .set_initial_index(global_settings.voice.mic_index);
            client.set_mic_muted(global_settings.voice.mute_mic);
            client.set_noise_suppression(global_settings.voice.noise_suppression);
        }

        network::spawn(Arc::clone(&client));

        #[cfg(feature = "overlay")]
        {
            crate::overlay::start(Arc::clone(&client));
        }

        crate::mcp::init(Arc::clone(&client));

        #[cfg(feature = "audio")]
        client.set_voice_enabled(global_settings.voice.enabled);

        client
    }

    pub fn settings(&self) -> Settings {
        self.settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn reload_settings(&self) -> Result<()> {
        let settings = crate::settings::reload_remote(&self.config)?;
        self.apply_settings(settings);
        Ok(())
    }

    pub fn use_config(&self, id: &str) -> Result<()> {
        let settings = crate::settings::use_config(id)?;
        self.apply_settings(settings);
        Ok(())
    }

    pub fn copy_to_my_config(&self, id: &str) -> Result<()> {
        let settings = crate::settings::copy_to_my_config(id)?;
        if crate::settings::selected_config_id().as_deref() == Some(crate::settings::MY_CONFIG_ID) {
            self.apply_settings(settings);
        } else {
            #[cfg(feature = "overlay")]
            {
                crate::overlay::refresh_configs();
                crate::overlay::refresh_config_values();
            }
        }
        Ok(())
    }

    pub fn write_my_config_json(&self, text: &str) -> Result<Settings> {
        let settings = crate::settings::write_my_config_json(text)?;
        let shared_text = serde_json::to_string_pretty(&settings)?;
        if let Err(error) = crate::rai_pal::write_shared_file(
            &self.config,
            crate::global_settings::MOD_ID,
            "my-config.json",
            &shared_text,
        ) {
            log::warn!("Failed to write my-config.json through Rai Pal: {error:#}");
        }
        if crate::settings::selected_config_id().as_deref() == Some(crate::settings::MY_CONFIG_ID) {
            self.apply_settings(settings.clone());
        } else {
            #[cfg(feature = "overlay")]
            crate::overlay::refresh_config_values();
        }
        Ok(settings)
    }

    pub fn edit_my_config(
        &self,
        base_scale: f32,
        position_offset: [f32; 3],
        euler_angles_offset: [f32; 3],
    ) -> Result<()> {
        let mut settings = crate::settings::my_config()?;
        settings.base_scale = base_scale;
        settings.remote_player.position_offset = position_offset;
        settings.remote_player.euler_angles_offset = euler_angles_offset;
        let text = serde_json::to_string_pretty(&settings)?;
        let my_selected =
            crate::settings::selected_config_id().as_deref() == Some(crate::settings::MY_CONFIG_ID);
        self.write_my_config_json(&text)?;
        if !my_selected {
            self.use_config(crate::settings::MY_CONFIG_ID)?;
        }
        Ok(())
    }

    pub fn delete_config(&self, id: &str) -> Result<()> {
        crate::settings::delete_config(&self.config, id)?;
        self.refresh_configs()
    }

    pub fn upload_config(&self, id: &str) -> Result<()> {
        let settings = crate::settings::upload_config(&self.config, id)?;
        self.apply_settings(settings);
        Ok(())
    }

    pub fn refresh_configs(&self) -> Result<()> {
        if let Some(settings) = crate::settings::refresh(&self.config)? {
            self.apply_settings(settings);
        } else {
            #[cfg(feature = "overlay")]
            crate::overlay::refresh_configs();
        }
        Ok(())
    }

    fn apply_settings(&self, settings: Settings) {
        self.local.set_base_scale(settings.base_scale);
        *self
            .settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = settings;
        self.events.push(Event::settings_reloaded());
        #[cfg(feature = "overlay")]
        {
            crate::overlay::refresh_configs();
            crate::overlay::refresh_config_values();
        }
    }

    pub fn is_shutdown(&self) -> bool {
        self.shutdown.load(Ordering::Acquire)
    }

    pub fn is_fatal(&self) -> bool {
        self.fatal.load(Ordering::Acquire)
    }

    pub fn set_fatal(&self) {
        self.fatal.store(true, Ordering::Release);
    }

    pub fn poll_event(&self) -> Option<Event> {
        self.events.pop()
    }

    pub fn is_connected(&self) -> bool {
        self.status.is_connected()
    }

    pub fn send_chat(&self, text: &str) -> Result<()> {
        if text.is_empty() || text.len() > everyone_protocol::MAX_CHAT_LENGTH {
            return Ok(());
        }
        let message = OutgoingMessage::from_payload(&ChatCreatePayload {
            text: text.to_string(),
        })?;
        push_message(self, message);
        Ok(())
    }

    pub fn send_command(&self, command: EveryoneCommand, argument: &str) -> Result<()> {
        let message = OutgoingMessage::from_payload(&CommandPayload {
            command,
            argument: argument.to_string(),
        })?;
        push_message(self, message);
        Ok(())
    }

    pub fn set_player(
        &self,
        player_id: i32,
        position: Vector3,
        rotation: Quaternion,
        origin: i32,
        scale_signs: Bool3,
    ) {
        let mut players = self
            .players
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match players.get_mut(&player_id) {
            Some(player) => {
                player.position = position;
                player.rotation = rotation;
                player.origin = origin;
                player.scale_signs = scale_signs;
                player.idle = 0.0;
            }
            None => {
                players.insert(
                    player_id,
                    PlayerRender {
                        id: player_id,
                        position,
                        rotation,
                        name: String::new(),
                        origin,
                        scale_signs,
                        pet_count: 0,
                        collected: HashSet::new(),
                        render_position: [position.x, position.y, position.z],
                        render_rotation: [rotation.x, rotation.y, rotation.z, rotation.w],
                        seeded: false,
                        idle: 0.0,
                    },
                );
            }
        }
    }

    pub fn set_player_info(
        &self,
        player_id: i32,
        name: String,
        features: PlayerFeatures,
        collected: Vec<i32>,
    ) -> bool {
        let pet_count = pet_count_for(features);
        let collected: HashSet<i32> = collected.into_iter().collect();
        let mut players = self
            .players
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match players.get_mut(&player_id) {
            Some(player) => {
                player.name = name;
                player.pet_count = pet_count;
                player.collected = collected;
                false
            }
            None => {
                players.insert(
                    player_id,
                    PlayerRender {
                        id: player_id,
                        position: Vector3::default(),
                        rotation: Quaternion::default(),
                        name,
                        origin: 0,
                        scale_signs: Bool3::default(),
                        pet_count,
                        collected,
                        render_position: [0.0; 3],
                        render_rotation: [0.0, 0.0, 0.0, 1.0],
                        seeded: false,
                        idle: 0.0,
                    },
                );
                true
            }
        }
    }

    pub fn player_pet_count(&self, player_id: i32) -> u32 {
        self.players
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&player_id)
            .map_or(0, |player| player.pet_count)
    }

    pub fn set_local_scene(&self, scene: i32, origin: i32, scale_signs: Bool3) {
        let changed = self.local.has_scene() && self.local.scene() != scene;
        self.local.set_scene(scene, origin, scale_signs);
        if changed {
            self.clear_players();
            self.clear_notes();
            self.clear_collectibles();
            self.set_local_pet_count(0);
            self.local_collected
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clear();
        }
    }

    pub fn advance_render(&self) {
        self.poll_my_config();
        crate::render::advance(self);
    }

    fn poll_my_config(&self) {
        if crate::settings::selected_config_id().as_deref() != Some(crate::settings::MY_CONFIG_ID) {
            return;
        }
        {
            let mut last = self
                .my_config_poll
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if last.elapsed() < Duration::from_secs(1) {
                return;
            }
            *last = Instant::now();
        }
        match crate::settings::reload_my_config_if_changed() {
            Ok(Some(settings)) => self.apply_settings(settings),
            Ok(None) => {}
            Err(error) => log::warn!("Failed to reload my config: {error:#}"),
        }
    }

    pub fn remove_player(&self, player_id: i32) {
        self.players
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&player_id);
    }

    pub fn clear_players(&self) {
        self.players
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        self.clear_pets();
    }

    pub fn clear_pets(&self) {
        self.pets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    pub fn self_player_id(&self) -> i32 {
        self.self_player_id.load(Ordering::Acquire)
    }

    pub fn set_self_player_id(&self, value: i32) {
        self.self_player_id.store(value, Ordering::Release);
    }

    pub fn self_name(&self) -> String {
        self.self_name
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn set_self_name(&self, name: String) {
        *self
            .self_name
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = name;
    }

    pub fn local_pet_count(&self) -> u32 {
        self.local_pet_count.load(Ordering::Acquire)
    }

    pub fn features(&self) -> PlayerFeatures {
        PlayerFeatures::from_bits(self.local_features.load(Ordering::Acquire))
    }

    pub fn set_features(&self, features: PlayerFeatures) {
        self.local_features
            .store(features.bits(), Ordering::Release);
        self.set_local_pet_count(pet_count_for(features));
        #[cfg(feature = "overlay")]
        crate::overlay::set_features(features.bits() as i32);
    }

    pub fn set_local_info(&self, collected: Vec<i32>) {
        let mut local_collected = self
            .local_collected
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        local_collected.clear();
        local_collected.extend(collected);
    }

    pub fn set_local_pet_count(&self, value: u32) {
        self.local_pet_count.store(value, Ordering::Release);
    }

    pub fn players(&self) -> Vec<PlayerRender> {
        self.players
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
            .cloned()
            .collect()
    }

    pub fn add_note(&self, position: Vector3, origin: i32, text: String) {
        let mut notes = self
            .notes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if notes.len() >= MAX_NOTES {
            notes.remove(0);
        }
        notes.push(NoteRender {
            position,
            origin,
            text,
        });
    }

    pub fn set_collectible(&self, id: i32, position: Vector3, origin: i32) {
        let mut collectibles = self
            .collectibles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match collectibles.get_mut(&id) {
            Some(collectible) => {
                collectible.position = position;
                collectible.origin = origin;
            }
            None => {
                collectibles.insert(
                    id,
                    CollectibleRender {
                        id,
                        position,
                        origin,
                    },
                );
            }
        }
    }

    pub fn clear_collectibles(&self) {
        self.collectibles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    pub fn collectibles(&self) -> Vec<CollectibleRender> {
        let local_collected = self
            .local_collected
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.collectibles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
            .filter(|collectible| !local_collected.contains(&collectible.id))
            .copied()
            .collect()
    }

    pub fn set_origin_transform(&self, id: i32, position: Vector3, rotation: Quaternion) {
        self.origins
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(
                id,
                OriginTransform {
                    position: [position.x, position.y, position.z],
                    rotation: [rotation.x, rotation.y, rotation.z, rotation.w],
                },
            );
    }

    pub fn clear_origins(&self) {
        self.origins
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    pub fn origin_transform(&self, id: i32) -> Option<OriginTransform> {
        self.origins
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&id)
            .copied()
    }

    pub fn clear_notes(&self) {
        self.notes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    pub fn notes(&self) -> Vec<NoteRender> {
        self.notes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn add_chat(&self, player_name: String, text: String, is_self: bool) {
        let mut chat = self
            .chat
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if chat.len() >= MAX_CHAT_MESSAGES {
            chat.pop_front();
        }
        chat.push_back(ChatRender {
            player_name,
            text,
            received_at: Instant::now(),
            is_self,
            system: None,
        });
    }

    pub fn add_system_chat(&self, text: &str, kind: SystemMessageKind) {
        let mut chat = self
            .chat
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if chat
            .iter()
            .filter(|message| message.system == Some(kind))
            .any(|message| message.text == text)
        {
            return;
        }
        if chat.len() >= MAX_CHAT_MESSAGES {
            chat.pop_front();
        }
        chat.push_back(ChatRender {
            player_name: SYSTEM_CHAT_NAME.to_string(),
            text: text.to_string(),
            received_at: Instant::now(),
            is_self: false,
            system: Some(kind),
        });
    }

    pub fn clear_chat(&self) {
        self.chat
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|message| message.system == Some(SystemMessageKind::Error));
    }

    pub fn clear_system_chat(&self) {
        self.chat
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|message| message.system.is_none());
    }

    pub fn chat(&self) -> Vec<ChatRender> {
        self.chat
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    pub fn take_outgoing(&self) -> Vec<Vec<u8>> {
        let mut queue = self
            .outgoing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        queue.drain(..).collect()
    }

    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::Release);
    }
}

fn push_message(client: &Client, message: OutgoingMessage) {
    let mut queue = client
        .outgoing
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // If the network is down, new input wins over stale.
    if queue.len() >= 256 {
        queue.pop_front();
    }
    queue.push_back(message.as_slice().to_vec());
}
