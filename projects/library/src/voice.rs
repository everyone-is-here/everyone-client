use std::collections::{HashMap, VecDeque, hash_map::Entry};
use std::io::ErrorKind;
use std::net::UdpSocket;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use opus::{Channels, Decoder, Encoder};

use crate::client::{Client, FRAME_SAMPLES, MAX_QUEUED_SAMPLES, OPUS_MAX_PACKET_SIZE, SAMPLE_RATE};
use crate::rai_pal;

const HELLO_RETRY_INTERVAL: Duration = Duration::from_secs(2);
const RETRY_INTERVAL: Duration = Duration::from_secs(2);
const SOCKET_READ_TIMEOUT: Duration = Duration::from_millis(5);
const SOURCE_TIMEOUT: Duration = Duration::from_secs(2);

/// HRTF renders in fixed blocks of `interpolation_steps * block_len` samples per
/// call. 960 == FRAME_SAMPLES, so one incoming Opus frame is one HRTF block.
pub const HRTF_BLOCK_LEN: usize = 120;
pub const HRTF_INTERPOLATION_STEPS: usize = 8;
pub const HRTF_BLOCK: usize = HRTF_BLOCK_LEN * HRTF_INTERPOLATION_STEPS;

/// Per-source state for block-based HRTF rendering. The `prev_*` buffers must
/// persist across blocks: the renderer uses them for overlap-save convolution
/// continuity.
pub struct HrtfState {
    pub input: Vec<f32>,
    pub block: Vec<(f32, f32)>,
    pub prev_left: Vec<f32>,
    pub prev_right: Vec<f32>,
    pub prev_vector: hrtf::Vec3,
    pub prev_gain: f32,
    pub started: bool,
}

impl HrtfState {
    fn new() -> Self {
        Self {
            input: vec![0.0; HRTF_BLOCK],
            block: vec![(0.0, 0.0); HRTF_BLOCK],
            prev_left: Vec::new(),
            prev_right: Vec::new(),
            prev_vector: hrtf::Vec3::new(0.0, 0.0, 1.0),
            prev_gain: 1.0,
            started: false,
        }
    }
}

// Opus decoder state is per-stream, so each speaker owns one.
pub struct RemoteSource {
    pub decoder: Decoder,
    pub samples: VecDeque<f32>,
    pub position: [f32; 3],
    /// Stereo frames rendered for this source, consumed by the output callback.
    pub output: VecDeque<(f32, f32)>,
    pub hrtf: HrtfState,
    pub last_packet: Instant,
}

impl RemoteSource {
    fn new() -> Option<Self> {
        let Ok(decoder) = Decoder::new(SAMPLE_RATE, Channels::Mono) else {
            return None;
        };
        Some(Self {
            decoder,
            samples: VecDeque::new(),
            position: [0.0; 3],
            output: VecDeque::with_capacity(HRTF_BLOCK * 2),
            hrtf: HrtfState::new(),
            last_packet: Instant::now(),
        })
    }
}

pub type RemoteSources = Arc<Mutex<HashMap<i32, RemoteSource>>>;

pub fn remote_sources() -> RemoteSources {
    Arc::new(Mutex::new(HashMap::new()))
}

impl Client {
    /// Turns voice chat on or off. Nothing is started until the first enable.
    /// If audio cannot be opened (including a broken HRTF sphere) voice stays
    /// off rather than running without playback.
    pub fn set_voice_enabled(self: &Arc<Self>, enabled: bool) {
        if enabled && !self.ensure_voice_audio() {
            self.voice_enabled.store(false, Ordering::Release);
            return;
        }

        self.voice_enabled.store(enabled, Ordering::Release);

        if enabled {
            #[cfg(feature = "overlay")]
            crate::overlay::set_mic_devices(&self.mic.names(), self.mic.selected());
            self.mic.set_active(true);
            self.spawn_voice_if_needed();
        } else {
            self.mic.set_active(false);
            lock(&self.mic_buffer).clear();
            lock(&self.remote_sources).clear();
        }
    }

    /// Chooses which microphone to capture from. Applied immediately when voice
    /// is enabled; otherwise it is remembered for the next enable.
    pub fn set_mic_index(&self, index: usize) {
        self.mic.select(index);
    }

    /// Mutes only the microphone. Remote audio keeps playing.
    pub fn set_mic_muted(&self, muted: bool) {
        self.voice_mic_muted.store(muted, Ordering::Release);
        if muted {
            lock(&self.mic_buffer).clear();
        }
    }

    pub fn is_voice_enabled(&self) -> bool {
        self.voice_enabled.load(Ordering::Acquire)
    }

    pub fn is_mic_muted(&self) -> bool {
        self.voice_mic_muted.load(Ordering::Acquire)
    }

    /// Toggles RNNoise suppression of the outgoing microphone signal. Applies to
    /// frames captured after the change; the encoder state is untouched.
    pub fn set_noise_suppression(&self, enabled: bool) {
        self.voice_noise_suppression
            .store(enabled, Ordering::Release);
    }

    pub fn is_noise_suppression(&self) -> bool {
        self.voice_noise_suppression.load(Ordering::Acquire)
    }

    /// Opens the audio devices once, on first enable. cpal streams are leaked
    /// on purpose (see `audio.rs`), so they cannot be restarted after a stop.
    /// Returns whether audio is available; a failure is fatal to voice.
    fn ensure_voice_audio(self: &Arc<Self>) -> bool {
        if self.voice_audio_started.swap(true, Ordering::AcqRel) {
            return true;
        }

        if let Err(error) = crate::audio::start(Arc::clone(self)) {
            self.voice_audio_started.store(false, Ordering::Release);
            log::error!("Everyone audio unavailable, voice disabled: {error:#}");
            return false;
        }

        true
    }

    fn spawn_voice_if_needed(self: &Arc<Self>) {
        if self.voice_thread_running.swap(true, Ordering::AcqRel) {
            return;
        }

        let client = Arc::clone(self);
        thread::spawn(move || {
            while !client.is_shutdown() && client.is_voice_enabled() {
                if let Err(error) = run(&client) {
                    log::warn!("Everyone voice error: {error:#}. Reconnecting...");
                }

                // Back off before reconnecting, but stay responsive to a disable.
                let deadline = Instant::now() + RETRY_INTERVAL;
                while Instant::now() < deadline
                    && !client.is_shutdown()
                    && client.is_voice_enabled()
                {
                    thread::sleep(Duration::from_millis(50));
                }
            }

            client.voice_thread_running.store(false, Ordering::Release);

            // If it was re-enabled while this thread was exiting, a thread is
            // needed again; without this the enable would be lost.
            if client.is_voice_enabled() && !client.is_shutdown() {
                client.spawn_voice_if_needed();
            }
        });
    }
}

fn run(client: &Arc<Client>) -> Result<()> {
    let auth_token = rai_pal::fetch_token(&client.config)?;

    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.connect(client.config.server_socket_addr()?)?;
    socket.set_read_timeout(Some(SOCKET_READ_TIMEOUT))?;

    let Ok(mut encoder) = Encoder::new(SAMPLE_RATE, Channels::Mono, opus::Application::Voip) else {
        return Err(anyhow!("failed to create Opus encoder"));
    };
    let mut denoise = nnnoiseless::DenoiseState::new();

    log::info!("Connecting voice to {}", client.config.server());

    let mut opus_buffer = vec![0_u8; OPUS_MAX_PACKET_SIZE];
    let mut mic_frame = Vec::with_capacity(FRAME_SAMPLES);
    let mut welcomed = false;
    let mut last_hello: Option<Instant> = None;
    let mut sequence: u32 = 0;
    let connected_server = client.config.server();
    let mut buffer = [0_u8; everyone_protocol::voice::MAX_PACKET_SIZE];

    loop {
        if client.is_shutdown() || !client.is_voice_enabled() {
            return Ok(());
        }

        let current_server = client.config.server();
        if current_server != connected_server {
            log::info!(
                "Voice server settings changed from {connected_server} to {current_server}; reconnecting"
            );
            return Ok(());
        }

        let hello_due = last_hello.is_none_or(|sent| sent.elapsed() >= HELLO_RETRY_INTERVAL);
        if !welcomed && hello_due {
            socket.send(&everyone_protocol::voice::encode_hello(&auth_token))?;
            last_hello = Some(Instant::now());
        }

        match socket.recv(&mut buffer) {
            Ok(size) => {
                handle_server_packet(&client.remote_sources, &buffer[..size], &mut welcomed)
            }
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) => return Err(error.into()),
        }

        if welcomed && !client.is_mic_muted() && take_mic_frame(&client.mic_buffer, &mut mic_frame)
        {
            if client.is_noise_suppression() {
                denoise_frame(denoise.as_mut(), &mut mic_frame);
            }

            if let Ok(encoded_len) = encoder.encode_float(&mic_frame, &mut opus_buffer) {
                socket.send(&everyone_protocol::voice::encode_audio(
                    sequence,
                    &opus_buffer[..encoded_len],
                ))?;
                sequence = sequence.wrapping_add(1);
            }
        }

        expire_sources(&client.remote_sources);
    }
}

fn take_mic_frame(mic_buffer: &Mutex<Vec<f32>>, mic_frame: &mut Vec<f32>) -> bool {
    let mut buffer = lock(mic_buffer);
    if buffer.len() < FRAME_SAMPLES {
        return false;
    }

    mic_frame.clear();
    mic_frame.extend(buffer.drain(0..FRAME_SAMPLES));
    true
}

const DENOISE_FRAME: usize = nnnoiseless::DenoiseState::FRAME_SIZE;
// RNNoise expects samples in i16 range, not the usual [-1, 1] float range.
const DENOISE_SCALE: f32 = 32768.0;

/// Denoises one `FRAME_SAMPLES` (960) microphone frame in place. RNNoise works
/// on 480-sample (10 ms) windows, so the frame is processed in two passes.
fn denoise_frame(denoise: &mut nnnoiseless::DenoiseState<'static>, frame: &mut [f32]) {
    let mut input = [0.0_f32; DENOISE_FRAME];
    let mut output = [0.0_f32; DENOISE_FRAME];

    for chunk in frame.chunks_mut(DENOISE_FRAME) {
        if chunk.len() < DENOISE_FRAME {
            break;
        }

        for (scaled, sample) in input.iter_mut().zip(chunk.iter()) {
            *scaled = sample * DENOISE_SCALE;
        }

        denoise.process_frame(&mut output, &input);

        for (sample, processed) in chunk.iter_mut().zip(output.iter()) {
            *sample = processed / DENOISE_SCALE;
        }
    }
}

fn handle_server_packet(remote_sources: &RemoteSources, data: &[u8], welcomed: &mut bool) {
    if everyone_protocol::voice::read_welcome(data).is_some() {
        if !*welcomed {
            log::info!("Voice endpoint registered with server");
        }
        *welcomed = true;
        return;
    }

    if let Some((source_id, position, opus)) = everyone_protocol::voice::read_server_audio(data) {
        decode_into_sources(remote_sources, source_id, position, opus);
    }
}

#[allow(clippy::significant_drop_tightening)]
fn decode_into_sources(
    remote_sources: &RemoteSources,
    source_id: i32,
    position: everyone_protocol::message_types::Vector3,
    opus: &[u8],
) {
    let mut sources = lock(remote_sources);

    if let Entry::Vacant(entry) = sources.entry(source_id) {
        let Some(source) = RemoteSource::new() else {
            log::error!("Failed to create Opus decoder for remote speaker {source_id}");
            return;
        };
        entry.insert(source);
    }

    let Some(source) = sources.get_mut(&source_id) else {
        return;
    };

    source.position = [position.x, position.y, position.z];
    source.last_packet = Instant::now();

    let mut pcm = vec![0.0_f32; FRAME_SAMPLES];
    let Ok(decoded_len) = source.decoder.decode_float(opus, &mut pcm, false) else {
        return;
    };

    if source.samples.len() > MAX_QUEUED_SAMPLES {
        let excess = source.samples.len() - MAX_QUEUED_SAMPLES;
        source.samples.drain(0..excess);
    }
    source.samples.extend(pcm[..decoded_len].iter().copied());
}

fn expire_sources(remote_sources: &RemoteSources) {
    let now = Instant::now();
    let mut sources = lock(remote_sources);
    sources.retain(|_, source| now.duration_since(source.last_packet) < SOURCE_TIMEOUT);
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
