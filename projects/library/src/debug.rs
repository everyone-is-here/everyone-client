use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;

use everyone_protocol::message_types::{Bool3, PlayerFeatures, Quaternion, Vector3};

use crate::client::{Client, SystemMessageKind};
use crate::events::Event;
use crate::settings::native_dir;

const SAMPLE_INTERVAL: Duration = Duration::from_millis(100);
const FIRST_DEBUG_PLAYER_ID: i32 = everyone_protocol::TWIN_PLAYER_ID - 1;
const SCENE_DUMPS_FOLDER: &str = "scene-dumps";

const NAMES: &[&str] = &[
    "_nebula",
    "(φ o) Reiji Akaba's Ankles",
    "~rose",
    "12090113",
    "2walker2",
    "Acamaeda",
    "alek",
    "AlexDevs",
    "artificialparanoia",
    "artum",
    "Astien",
    "Atakku",
    "Book (Book) (Research Paper)",
    "Bunnie",
    "Can't Afford a Name",
    "Cheese Wiz",
    "cig2",
    "classic",
    "clay",
    "coderCleric",
    "Damián",
    "Echoes of the Shoe",
    "Echoes of the Turtle",
    "Echoes of the Wyrm",
    "Echoes of the Your Mom Lmao",
    "egwuregwu",
    "Ellie3",
    "Erroneous",
    "Fixxion's Lair",
    "Fusion Flux [She/Her]",
    "gpexio",
    "grimsalad",
    "Hawkbar",
    "hearth1an",
    "Idiot",
    "Insmoshable",
    "Jack Foxtrot",
    "JohnCorby",
    "Joooosh",
    "Kentin",
    "Komodo",
    "Krevace",
    "LaStringa",
    "Laundryjx",
    "LaXis315",
    "LikeMauro",
    "LivingFray",
    "LobyThePirate",
    "Locandachoco",
    "Locochoco",
    "Logan_Mobius",
    "Lord Lala",
    "loreexplorer",
    "Lorenzo Giuliani",
    "MegaPiggy",
    "Mikel Salazar",
    "mrmeep321",
    "mysterious medley man",
    "Ok?",
    "Oleg Skutte",
    "Outer Spacecorns",
    "Owen_013",
    "ParagonOrang",
    "Paw31",
    "PhantomGamers",
    "piggeywig2000",
    "PuFF",
    "Quantum \"Shpirleysack\" Blue",
    "Raicuparta",
    "Raoul1808 (Mew)",
    "Rello",
    "Samster68",
    "shuit",
    "Skyball [OpenDoors]",
    "Smaed",
    "Streetlights Behind the Trees",
    "Switch",
    "TacoTechnica",
    "TAImatem",
    "Tephirax",
    "tetraminus",
    "Titch",
    "Tlya",
    "Trifid",
    "TugsTugsTUGS",
    "Veez",
    "Vesper",
    "Vholy.IQ",
    "VlඞdIsSlඞv (physics enjoyer)",
    "xen 13",
];

#[derive(Clone, Copy)]
struct Sample {
    position: Vector3,
    rotation: Quaternion,
    origin: i32,
    scene: i32,
    base_scale: f32,
    scale_signs: [bool; 3],
}

struct DebugPlayer {
    id: i32,
    name: String,
    recording: bool,
    samples: Vec<Sample>,
    playback_index: usize,
    last_sample: Instant,
    current: Sample,
    last_origin: i32,
    last_scale_signs: [bool; 3],
}

pub struct DebugState {
    players: Vec<DebugPlayer>,
    live: Option<DebugPlayer>,
    render_local: bool,
    names: Vec<&'static str>,
    next_name: usize,
    next_id: i32,
}

impl DebugState {
    pub fn new() -> Self {
        let mut names = NAMES.to_vec();
        let mut seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0x9e37_79b9_7f4a_7c15, |duration| duration.as_nanos() as u64)
            | 1;
        for index in (1..names.len()).rev() {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let pick = (seed >> 33) as usize % (index + 1);
            names.swap(index, pick);
        }
        Self {
            players: Vec::new(),
            live: None,
            render_local: false,
            names,
            next_name: 0,
            next_id: FIRST_DEBUG_PLAYER_ID,
        }
    }

    pub(crate) fn recording(&self) -> bool {
        self.players.iter().any(|player| player.recording)
    }

    pub(crate) fn render_local(&self) -> bool {
        self.render_local
    }

    fn new_player(&mut self, recording: bool, sample: Sample) -> DebugPlayer {
        DebugPlayer {
            id: self.take_id(),
            name: self.take_name(),
            recording,
            samples: Vec::new(),
            playback_index: 0,
            last_sample: Instant::now(),
            current: sample,
            last_origin: sample.origin,
            last_scale_signs: sample.scale_signs,
        }
    }

    fn take_name(&mut self) -> String {
        let Some(name) = self.names.get(self.next_name) else {
            return String::new();
        };
        let name = (*name).to_string();
        self.next_name = (self.next_name + 1) % self.names.len();
        name
    }

    fn take_id(&mut self) -> i32 {
        let id = self.next_id;
        self.next_id -= 1;
        id
    }
}

impl Default for DebugState {
    fn default() -> Self {
        Self::new()
    }
}

impl Client {
    pub fn request_scene_dump(&self) {
        self.events.push(Event::scene_dump_request());
    }

    pub fn submit_scene_dump(&self, scene_name: &str, text: &str) {
        match write_scene_dump(scene_name, text) {
            Ok(path) => {
                log::info!("Scene dump written to {}", path.display());
                self.add_system_chat(
                    &format!(
                        "Scene dump written to {}/{}.",
                        SCENE_DUMPS_FOLDER,
                        path.file_name().unwrap_or_default().display()
                    ),
                    SystemMessageKind::Success,
                );
            }
            Err(error) => {
                log::error!("Failed to write scene dump: {error:#}");
                self.add_system_chat(
                    &format!("Failed to write scene dump: {error:#}"),
                    SystemMessageKind::Error,
                );
            }
        }
    }

    pub fn debug_spawn_player(&self) {
        if !self.local.has_transform() {
            return;
        }
        let sample = local_sample(self);
        let mut debug = lock(&self.debug);
        let player = debug.new_player(false, sample);
        let (id, name) = (player.id, player.name.clone());
        debug.players.push(player);
        spawn(self, &name, id, sample);
        log::info!("Spawned debug player {name}");
    }

    pub fn debug_start_record(&self) {
        if !self.local.has_transform() {
            return;
        }
        let sample = local_sample(self);
        let mut debug = lock(&self.debug);
        if debug.recording() {
            return;
        }
        let player = debug.new_player(true, sample);
        let (id, name) = (player.id, player.name.clone());
        debug.players.push(player);
        spawn(self, &name, id, sample);
        log::info!("Started recording {name}");
        drop(debug);
        refresh_debug_overlay(self);
    }

    pub fn debug_stop_record(&self) {
        let mut debug = lock(&self.debug);
        let Some(player) = debug.players.iter_mut().find(|player| player.recording) else {
            return;
        };
        player.recording = false;
        player.playback_index = 0;
        log::info!("Stopped recording {}", player.name);
        drop(debug);
        refresh_debug_overlay(self);
    }

    pub fn debug_toggle_record(&self) {
        if lock(&self.debug).recording() {
            self.debug_stop_record();
        } else {
            self.debug_start_record();
        }
    }

    pub fn set_render_local_player(&self, enabled: bool) {
        let mut debug = lock(&self.debug);
        if debug.render_local == enabled {
            return;
        }
        debug.render_local = enabled;
        let removed = if enabled {
            None
        } else {
            debug.live.take().map(|player| player.id)
        };
        drop(debug);
        if let Some(id) = removed {
            self.remove_player(id);
        }
        refresh_debug_overlay(self);
    }
}

fn refresh_debug_overlay(client: &Client) {
    #[cfg(feature = "overlay")]
    crate::overlay::refresh_debug(client);
}

pub(crate) fn advance(client: &Client) {
    let mut debug = lock(&client.debug);
    for player in &mut debug.players {
        advance_player(client, player);
    }

    if debug.render_local && client.local.has_transform() {
        let name = live_name(client);
        if debug.live.is_none() {
            let sample = local_sample(client);
            let mut player = debug.new_player(false, sample);
            player.name.clone_from(&name);
            let (id, player_name) = (player.id, player.name.clone());
            debug.live = Some(player);
            spawn(client, &player_name, id, sample);
        }
        if let Some(live) = &mut debug.live {
            live.name = name;
            live.current = local_sample(client);
            advance_player(client, live);
        }
    }
}

fn live_name(client: &Client) -> String {
    let name = client.self_name();
    if name.is_empty() {
        "Player".to_string()
    } else {
        name
    }
}

fn advance_player(client: &Client, player: &mut DebugPlayer) {
    if player.recording {
        if player.last_sample.elapsed() >= SAMPLE_INTERVAL {
            player.last_sample = Instant::now();
            player.samples.push(local_sample(client));
        }
    } else if !player.samples.is_empty() && player.last_sample.elapsed() >= SAMPLE_INTERVAL {
        player.last_sample = Instant::now();
        if player.playback_index >= player.samples.len() {
            player.playback_index = 0;
        }
        player.current = player.samples[player.playback_index];
        player.playback_index += 1;
    }

    let sample = player.current;
    let position = rescale_position(client, sample.position, sample.base_scale);
    let was_present = client
        .players
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains_key(&player.id);
    client.set_player(
        player.id,
        position,
        sample.rotation,
        sample.origin,
        Bool3 {
            x: sample.scale_signs[0],
            y: sample.scale_signs[1],
            z: sample.scale_signs[2],
        },
    );
    client.set_player_info(
        player.id,
        player.name.clone(),
        PlayerFeatures::default(),
        Vec::new(),
    );
    if !was_present
        || sample.origin != player.last_origin
        || sample.scale_signs != player.last_scale_signs
    {
        player.last_origin = sample.origin;
        player.last_scale_signs = sample.scale_signs;
        push_placement(client, player.id, position, sample);
    }
}

fn spawn(client: &Client, name: &str, id: i32, sample: Sample) {
    let position = rescale_position(client, sample.position, sample.base_scale);
    client.set_player(
        id,
        position,
        sample.rotation,
        sample.origin,
        Bool3 {
            x: sample.scale_signs[0],
            y: sample.scale_signs[1],
            z: sample.scale_signs[2],
        },
    );
    client.set_player_info(id, name.to_string(), PlayerFeatures::default(), Vec::new());
    push_placement(client, id, position, sample);
}

fn push_placement(client: &Client, id: i32, position: Vector3, sample: Sample) {
    client.events.push(Event::player_update(
        id,
        sample.scene,
        sample.origin,
        0,
        Bool3 {
            x: sample.scale_signs[0],
            y: sample.scale_signs[1],
            z: sample.scale_signs[2],
        },
        position,
        sample.rotation,
    ));
}

fn local_sample(client: &Client) -> Sample {
    let signs = client.local.scale_signs();
    Sample {
        position: client.local.position(),
        rotation: client.local.rotation(),
        origin: client.local.origin(),
        scene: client.local.scene(),
        base_scale: client.local.base_scale(),
        scale_signs: [signs.x, signs.y, signs.z],
    }
}

fn rescale_position(client: &Client, position: Vector3, source_scale: f32) -> Vector3 {
    let factor = source_scale / client.local.base_scale();
    Vector3 {
        x: position.x * factor,
        y: position.y * factor,
        z: position.z * factor,
    }
}

fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn write_scene_dump(scene_name: &str, text: &str) -> Result<PathBuf> {
    let directory = native_dir()?.join(SCENE_DUMPS_FOLDER);
    fs::create_dir_all(&directory)?;
    let path = directory.join(format!("{}.txt", scene_file_name(scene_name)));
    fs::write(&path, text)?;
    Ok(path)
}

fn scene_file_name(scene_name: &str) -> String {
    let mut name: String = scene_name
        .trim()
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(
                    character,
                    '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
                )
            {
                '_'
            } else {
                character
            }
        })
        .collect();
    name = name.trim_matches([' ', '.']).to_string();
    name = name.chars().take(120).collect();
    if name.is_empty() {
        "scene".to_string()
    } else {
        name
    }
}
