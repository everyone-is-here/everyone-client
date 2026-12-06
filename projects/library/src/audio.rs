// The cpal output stream owns an audio thread and is intentionally leaked:
// `cpal::Stream` is not consistently `Send` across backends, so there is nowhere
// to keep it that the mod could safely drop. The microphone is different: a
// dedicated owner thread creates and drops its stream on demand, so selecting a
// device or disabling voice never leaks a capture stream.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use anyhow::{Result, anyhow};
use cpal::{
    Device, SampleFormat, Stream, StreamConfig, SupportedStreamConfigRange,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::client::{Client, FRAME_SAMPLES, SAMPLE_RATE};
use crate::spatial::{self, SpatialConfig};
use crate::voice::{HRTF_BLOCK, HRTF_BLOCK_LEN, HRTF_INTERPOLATION_STEPS};

/// Commands accepted by the microphone owner thread.
enum MicCommand {
    Select(usize),
    Stop,
}

/// Microphone devices and selection, shared between the overlay and the owner
/// thread. The thread re-enumerates devices and picks by index, so no `Device`
/// handle ever crosses threads.
pub struct MicManager {
    names: Mutex<Vec<String>>,
    selected: AtomicUsize,
    active: AtomicBool,
    tx: Mutex<Option<Sender<MicCommand>>>,
}

impl MicManager {
    pub fn new() -> Self {
        Self {
            names: Mutex::new(Vec::new()),
            selected: AtomicUsize::new(usize::MAX),
            active: AtomicBool::new(false),
            tx: Mutex::new(None),
        }
    }

    pub fn names(&self) -> Vec<String> {
        crate::voice::lock(&self.names).clone()
    }

    pub fn selected(&self) -> usize {
        self.selected.load(Ordering::Acquire)
    }

    pub fn set_initial_index(&self, index: usize) {
        self.selected.store(index, Ordering::Release);
    }

    pub fn select(&self, index: usize) {
        if index >= crate::voice::lock(&self.names).len() {
            return;
        }
        self.selected.store(index, Ordering::Release);
        if self.active.load(Ordering::Acquire) {
            self.send(MicCommand::Select(index));
        }
    }

    pub fn set_active(&self, active: bool) {
        self.active.store(active, Ordering::Release);
        if active {
            self.send(MicCommand::Select(self.selected()));
        } else {
            self.send(MicCommand::Stop);
        }
    }

    fn send(&self, command: MicCommand) {
        if let Some(tx) = crate::voice::lock(&self.tx).as_ref() {
            let _ = tx.send(command);
        }
    }
}

impl Default for MicManager {
    fn default() -> Self {
        Self::new()
    }
}

pub fn start(client: Arc<Client>) -> Result<()> {
    let host = cpal::default_host();

    let output_device = host
        .default_output_device()
        .ok_or_else(|| anyhow!("no default output device available"))?;
    let output_config = pick_config(output_device.supported_output_configs()?, 2)
        .ok_or_else(|| anyhow!("no 48 kHz float output config available"))?;

    log::info!(
        "Voice output: {} channel(s) @ {} Hz",
        output_config.channels,
        output_config.sample_rate
    );

    let output_stream = build_output_stream(&output_device, output_config, Arc::clone(&client))?;
    output_stream.play()?;
    std::mem::forget(output_stream);

    start_mic_manager(host, client);
    Ok(())
}

fn start_mic_manager(host: cpal::Host, client: Arc<Client>) {
    log_input_devices(&host);

    let default_name = host.default_input_device().map(|device| device.to_string());
    let devices = usable_input_devices(&host);

    if devices.is_empty() {
        log::warn!("No microphone devices found");
    }

    // The default device is always placed first, so it is selected out of the box.
    let default_index = default_name
        .as_ref()
        .and_then(|name| devices.iter().position(|(candidate, _)| candidate == name))
        .unwrap_or(0);
    let saved_index = client.mic.selected.load(Ordering::Acquire);
    let selected_index = if saved_index < devices.len() {
        saved_index
    } else {
        default_index
    };
    client.mic.selected.store(selected_index, Ordering::Release);
    log::info!(
        "Microphone selected: {} ({selected_index})",
        default_name.as_deref().unwrap_or("none")
    );

    let names: Vec<String> = devices
        .into_iter()
        .map(|(name, _)| name)
        .inspect(|name| log::info!("Microphone option: {name}"))
        .collect();
    *crate::voice::lock(&client.mic.names) = names;

    let (tx, rx) = std::sync::mpsc::channel();
    *crate::voice::lock(&client.mic.tx) = Some(tx);

    std::thread::spawn(move || mic_thread(&host, client, rx));
}

fn log_input_devices(host: &cpal::Host) {
    let Ok(devices) = host.input_devices() else {
        log::warn!("Failed to enumerate input devices");
        return;
    };

    for (index, device) in devices.enumerate() {
        let description = device.description();
        let name = description
            .as_ref()
            .map(|description| description.name())
            .unwrap_or("<unknown>");
        let driver = description
            .as_ref()
            .ok()
            .and_then(|description| description.driver())
            .unwrap_or("<none>");
        log::info!("Input device {index}: {name:?} (driver {driver:?})");
    }
}

fn mic_thread(host: &cpal::Host, client: Arc<Client>, rx: Receiver<MicCommand>) {
    let mut stream: Option<Stream> = None;

    while let Ok(command) = rx.recv() {
        // Dropping the previous stream releases the old device.
        drop(stream.take());

        let index = match command {
            MicCommand::Stop => continue,
            MicCommand::Select(index) => index,
        };

        match build_input_for_index(host, index, Arc::clone(&client)) {
            Ok(input) => match input.play() {
                Ok(()) => stream = Some(input),
                Err(error) => log::warn!("Failed to start microphone: {error:#}"),
            },
            Err(error) => log::warn!("Everyone microphone unavailable: {error:#}"),
        }
    }
}

fn build_input_for_index(host: &cpal::Host, index: usize, client: Arc<Client>) -> Result<Stream> {
    let device = usable_input_devices(host)
        .into_iter()
        .nth(index)
        .map(|(_, device)| device)
        .ok_or_else(|| anyhow!("input device {index} not found"))?;
    let config = pick_config(device.supported_input_configs()?, 1)
        .ok_or_else(|| anyhow!("no 48 kHz float input config available"))?;

    log::info!(
        "Voice input: {} channel(s) @ {} Hz",
        config.channels,
        config.sample_rate
    );

    build_input_stream(&device, config, client)
}

/// Input devices a user can pick from: the system default first, then one entry
/// per real device. ALSA lists the same card once per plugin and channel layout
/// and adds virtual devices, which we filter out so the list matches a desktop
/// sound panel. Both the overlay and the owner thread use this, keeping indices
/// aligned.
fn usable_input_devices(host: &cpal::Host) -> Vec<(String, Device)> {
    let mut result: Vec<(String, Device)> = Vec::new();

    if let Some(device) = host.default_input_device() {
        push_unique_device(&mut result, device);
    }

    let Ok(devices) = host.input_devices() else {
        return result;
    };
    let devices: Vec<Device> = devices.collect();

    // ALSA generates one `sysdefault:CARD=` entry per physical card. Prefer
    // those: they collapse the dozens of per-plugin duplicates into one row per
    // device, which is the list a desktop sound panel shows.
    let mut found_card_default = false;
    for device in &devices {
        if is_alsa_card_default(device) {
            found_card_default = true;
            push_unique_device(&mut result, device.clone());
        }
    }

    // Other platforms (or ALSA setups without card defaults): list every
    // distinct device, dropping the virtual/plugin ones.
    if !found_card_default {
        for device in devices {
            if !is_pseudo_input_device(&device) {
                push_unique_device(&mut result, device);
            }
        }
    }

    result
}

fn is_alsa_card_default(device: &Device) -> bool {
    #[cfg(target_os = "linux")]
    {
        let description = device.description();
        let driver = description
            .as_ref()
            .ok()
            .and_then(|description| description.driver())
            .unwrap_or_default();

        driver.starts_with("sysdefault:CARD=")
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = device;
        false
    }
}

fn push_unique_device(result: &mut Vec<(String, Device)>, device: Device) {
    let name = device.to_string();
    if name.is_empty() || result.iter().any(|(candidate, _)| candidate == &name) {
        return;
    }
    result.push((name, device));
}

/// ALSA exposes one entry per plugin and channel layout for the same hardware,
/// plus a pile of virtual devices. Match on the ALSA driver identifier (the PCM
/// name) rather than the human-readable description, which is where the plugin
/// names actually live.
fn is_pseudo_input_device(device: &Device) -> bool {
    let description = device.description();
    let name = description
        .as_ref()
        .map(|description| description.name().to_ascii_lowercase())
        .unwrap_or_default();

    if is_virtual_device_name(&name) {
        return true;
    }

    #[cfg(target_os = "linux")]
    {
        let driver = description
            .as_ref()
            .ok()
            .and_then(|description| description.driver())
            .unwrap_or_default();

        const IGNORED: &[&str] = &[
            "null",
            "sysdefault",
            "pipewire",
            "default",
            "pulse",
            "jack",
            "oss",
            "dmix",
            "dsnoop",
            "samplerate",
            "speexrate",
            "upmix",
            "vdownmix",
            "modem",
            "phoneline",
        ];

        IGNORED.contains(&driver) || driver.starts_with("surround")
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Loopback and monitor sources (PipeWire monitors, Wine's "Monitor of …",
/// Windows "Stereo Mix") are listed as inputs but cannot capture a microphone.
fn is_virtual_device_name(name: &str) -> bool {
    name.contains("monitor of")
        || name.contains("stereo mix")
        || name.contains("what u hear")
        || name.contains("wave out mix")
        || name.contains("loopback")
}

// Prefer stereo output: mono would collapse stereo panning.
fn pick_config(
    configs: impl Iterator<Item = SupportedStreamConfigRange>,
    preferred_channels: u16,
) -> Option<StreamConfig> {
    let mut fallback = None;

    for config in configs {
        if config.sample_format() != SampleFormat::F32 {
            continue;
        }

        let Some(supported) = config.try_with_sample_rate(SAMPLE_RATE) else {
            continue;
        };

        let stream_config = StreamConfig::from(supported);
        if stream_config.channels == preferred_channels {
            return Some(stream_config);
        }

        if fallback.is_none() {
            fallback = Some(stream_config);
        }
    }

    fallback
}

fn build_input_stream(
    device: &Device,
    config: StreamConfig,
    client: Arc<Client>,
) -> Result<Stream> {
    let channels = usize::from(config.channels).max(1);
    let divisor = f32::from(config.channels.max(1));

    let stream = device.build_input_stream(
        config,
        move |data: &[f32], _| {
            if !client.is_voice_enabled() || client.is_mic_muted() {
                return;
            }

            let mut buffer = crate::voice::lock(&client.mic_buffer);

            for frame in data.chunks(channels) {
                let sum: f32 = frame.iter().sum();
                buffer.push(sum / divisor);
            }

            // If the encoder thread stalls, drop the oldest audio instead of
            // growing forever.
            let max_buffered = FRAME_SAMPLES * 100;
            if buffer.len() > max_buffered {
                let excess = buffer.len() - max_buffered;
                buffer.drain(0..excess);
            }
        },
        |error| log::error!("Input stream error: {error}"),
        None,
    )?;

    Ok(stream)
}

fn build_output_stream(
    device: &Device,
    config: StreamConfig,
    client: Arc<Client>,
) -> Result<Stream> {
    let channels = usize::from(config.channels).max(1);
    let spatial_config = SpatialConfig::default();
    let mut processor = build_hrtf_processor()?;

    let stream = device.build_output_stream(
        config,
        move |data: &mut [f32], _| {
            let listener = client.local.listener_transform().unwrap_or_default();
            mix_network(
                data,
                channels,
                &client.remote_sources,
                client.is_voice_enabled(),
                listener,
                spatial_config,
                &mut processor,
            );
        },
        |error| log::error!("Output stream error: {error}"),
        None,
    )?;

    Ok(stream)
}

/// Builds the HRTF renderer from the bundled sphere. A failure here is fatal to
/// voice audio on purpose: there is no panning fallback.
fn build_hrtf_processor() -> Result<hrtf::HrtfProcessor> {
    let bytes = include_bytes!("../assets/IRC_1002_C.bin");
    let sphere = hrtf::HrirSphere::new(&bytes[..], SAMPLE_RATE)
        .map_err(|error| anyhow!("failed to load HRTF sphere: {error:?}"))?;

    Ok(hrtf::HrtfProcessor::new(
        sphere,
        HRTF_INTERPOLATION_STEPS,
        HRTF_BLOCK_LEN,
    ))
}

#[allow(clippy::significant_drop_tightening)]
fn mix_network(
    data: &mut [f32],
    channels: usize,
    remote_sources: &crate::voice::RemoteSources,
    enabled: bool,
    listener: spatial::Transform,
    config: SpatialConfig,
    processor: &mut hrtf::HrtfProcessor,
) {
    if !enabled {
        data.fill(0.0);
        return;
    }

    let frames = data.len() / channels;
    let mut sources = crate::voice::lock(remote_sources);

    for source in sources.values_mut() {
        render_hrtf(source, listener, &config, frames, processor);
    }

    for frame in data.chunks_mut(channels) {
        let mut left = 0.0;
        let mut right = 0.0;

        for source in sources.values_mut() {
            if let Some((source_left, source_right)) = source.output.pop_front() {
                left += source_left;
                right += source_right;
            }
        }

        write_stereo(frame, channels, left, right);
    }
}

/// Renders HRTF blocks until enough stereo frames are queued. The `prev_*`
/// history stays on the source so overlap-save convolution remains continuous.
fn render_hrtf(
    source: &mut crate::voice::RemoteSource,
    listener: spatial::Transform,
    config: &SpatialConfig,
    needed: usize,
    processor: &mut hrtf::HrtfProcessor,
) {
    while source.output.len() < needed && source.samples.len() >= HRTF_BLOCK {
        let vector = spatial::head_relative(listener, source.position);
        let gain = spatial::distance_gain(spatial::distance(listener, source.position), config);

        let crate::voice::RemoteSource {
            samples,
            output,
            hrtf,
            ..
        } = source;

        hrtf.input.clear();
        hrtf.input.extend(samples.drain(..HRTF_BLOCK));
        hrtf.block.fill((0.0, 0.0));

        // On the first block there is no history to interpolate from, so seed
        // it with the current values to avoid an audible direction/gain sweep.
        let prev_vector = if hrtf.started {
            hrtf.prev_vector
        } else {
            hrtf::Vec3::new(vector[0], vector[1], vector[2])
        };
        let prev_gain = if hrtf.started { hrtf.prev_gain } else { gain };

        processor.process_samples(hrtf::HrtfContext {
            source: &hrtf.input,
            output: &mut hrtf.block,
            new_sample_vector: hrtf::Vec3::new(vector[0], vector[1], vector[2]),
            prev_sample_vector: prev_vector,
            prev_left_samples: &mut hrtf.prev_left,
            prev_right_samples: &mut hrtf.prev_right,
            prev_distance_gain: prev_gain,
            new_distance_gain: gain,
        });

        hrtf.prev_vector = hrtf::Vec3::new(vector[0], vector[1], vector[2]);
        hrtf.prev_gain = gain;
        hrtf.started = true;
        output.extend(hrtf.block.iter().copied());
    }
}

fn write_stereo(frame: &mut [f32], channels: usize, left: f32, right: f32) {
    if channels == 1 {
        frame[0] = ((left + right) * 0.5).clamp(-1.0, 1.0);
    } else {
        frame[0] = left.clamp(-1.0, 1.0);
        frame[1] = right.clamp(-1.0, 1.0);
        for silent in frame.iter_mut().skip(2) {
            *silent = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn impulse_energy(processor: &mut hrtf::HrtfProcessor, direction: [f32; 3]) -> (f32, f32) {
        let mut input = vec![0.0_f32; HRTF_BLOCK];
        input[600] = 1.0;
        let mut block = vec![(0.0_f32, 0.0_f32); HRTF_BLOCK];
        let mut prev_left = Vec::new();
        let mut prev_right = Vec::new();

        processor.process_samples(hrtf::HrtfContext {
            source: &input,
            output: &mut block,
            new_sample_vector: hrtf::Vec3::new(direction[0], direction[1], direction[2]),
            prev_sample_vector: hrtf::Vec3::new(direction[0], direction[1], direction[2]),
            prev_left_samples: &mut prev_left,
            prev_right_samples: &mut prev_right,
            prev_distance_gain: 1.0,
            new_distance_gain: 1.0,
        });

        block.iter().fold((0.0, 0.0), |(left, right), (a, b)| {
            (left + a * a, right + b * b)
        })
    }

    /// Locks in the head-frame sign convention: a source on the listener's right
    /// must light up the right ear. This is easy to invert, so it is worth a test
    /// that runs the real bundled sphere.
    #[test]
    fn hrtf_pans_a_right_source_to_the_right_ear() {
        let listener = spatial::Transform::default();

        for (source, expected_right_louder) in [([2.0, 0.0, 0.0], true), ([-2.0, 0.0, 0.0], false)]
        {
            let mut processor = build_hrtf_processor().expect("bundled HRTF sphere loads");
            let direction = spatial::head_relative(listener, source);
            let (left, right) = impulse_energy(&mut processor, direction);
            assert_eq!(
                right > left,
                expected_right_louder,
                "source {source:?} produced L={left} R={right}"
            );
        }
    }
}
