//! FerruME audio playback: bounded command queue, background decode/mixer, and
//! optional device output.

mod midi;
mod wav;

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

const DEFAULT_QUEUE_CAPACITY: usize = 64;
const MIX_RATE: u32 = 44_100;
const BLOCK_FRAMES: usize = 256;
const MAX_AUDIO_SECONDS: usize = 10 * 60;

/// Name of this crate.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Supported MIDP audio formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioFormat {
    /// Standard MIDI file, rendered by the built-in lightweight synthesizer.
    Midi,
    /// RIFF/WAVE PCM or IEEE float audio.
    Wav,
}

/// Result of a non-blocking mixer command submission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnqueueResult {
    /// Mixer accepted the command.
    Queued,
    /// Queue was full; newest command was discarded.
    DroppedNewest,
    /// Mixer has shut down.
    Stopped,
}

/// Snapshot of mixer counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MixerStats {
    /// Number of commands accepted by the bounded queue.
    pub accepted_commands: u64,
    /// Number of commands consumed by the mixer thread.
    pub processed_commands: u64,
    /// Number of newest commands discarded because the queue was full.
    pub dropped_commands: u64,
    /// Number of malformed or unsupported sources rejected by the worker.
    pub decode_errors: u64,
    /// Number of currently playing voices.
    pub active_voices: usize,
}

/// Cloneable, non-blocking command sender for VM native methods.
#[derive(Clone)]
pub struct MixerHandle {
    sender: SyncSender<AudioCommand>,
    stopped: Arc<AtomicBool>,
    counters: Arc<Counters>,
}

impl MixerHandle {
    /// Queue source bytes for playback. Decoding happens on the mixer thread.
    pub fn try_play(
        &self,
        player_id: u64,
        format: AudioFormat,
        data: impl Into<Arc<[u8]>>,
    ) -> EnqueueResult {
        self.try_send(AudioCommand::Play {
            player_id,
            format,
            data: data.into(),
        })
    }

    /// Queue a stop command for one player.
    pub fn try_stop(&self, player_id: u64) -> EnqueueResult {
        self.try_send(AudioCommand::Stop { player_id })
    }

    /// Queue a stop command for every player.
    pub fn try_stop_all(&self) -> EnqueueResult {
        self.try_send(AudioCommand::StopAll)
    }

    /// Read current mixer counters.
    #[must_use]
    pub fn stats(&self) -> MixerStats {
        self.counters.snapshot()
    }

    fn try_send(&self, command: AudioCommand) -> EnqueueResult {
        if self.stopped.load(Ordering::Acquire) {
            return EnqueueResult::Stopped;
        }

        match self.sender.try_send(command) {
            Ok(()) => {
                self.counters
                    .accepted_commands
                    .fetch_add(1, Ordering::Relaxed);
                EnqueueResult::Queued
            }
            Err(TrySendError::Full(_)) => {
                self.counters
                    .dropped_commands
                    .fetch_add(1, Ordering::Relaxed);
                EnqueueResult::DroppedNewest
            }
            Err(TrySendError::Disconnected(_)) => EnqueueResult::Stopped,
        }
    }
}

/// Background audio mixer. Commands never wait for queue space or decoding.
pub struct AudioMixer {
    handle: MixerHandle,
    stopped: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    output_stream: Option<cpal::Stream>,
    output_buffer: Option<OutputBuffer>,
    has_output: bool,
}

impl AudioMixer {
    /// Start mixer thread with a bounded queue of 64 commands.
    #[must_use]
    pub fn new() -> Self {
        Self::with_queue_capacity(DEFAULT_QUEUE_CAPACITY)
    }

    /// Start mixer thread with a custom bounded queue capacity.
    #[must_use]
    pub fn with_queue_capacity(queue_capacity: usize) -> Self {
        let counters = Arc::new(Counters::default());
        let stopped = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::sync_channel(queue_capacity.max(1));
        let output = open_output();
        let worker_buffer = output.as_ref().map(|output| output.buffer.clone());
        let sample_rate = output
            .as_ref()
            .map_or(MIX_RATE, |output| output.sample_rate);
        let worker_counters = counters.clone();
        let worker_stopped = stopped.clone();
        let worker = thread::Builder::new()
            .name("ferrume-audio-mixer".to_owned())
            .spawn(move || {
                mixer_thread(
                    receiver,
                    worker_buffer,
                    sample_rate,
                    worker_counters,
                    worker_stopped,
                );
            })
            .expect("failed to start FerruME audio mixer thread");
        let handle = MixerHandle {
            sender,
            stopped: stopped.clone(),
            counters,
        };

        match output {
            Some(output) => Self {
                handle,
                stopped,
                worker: Some(worker),
                output_stream: Some(output.stream),
                output_buffer: Some(output.buffer),
                has_output: true,
            },
            None => Self {
                handle,
                stopped,
                worker: Some(worker),
                output_stream: None,
                output_buffer: None,
                has_output: false,
            },
        }
    }

    /// Clone a sender for VM native methods.
    #[must_use]
    pub fn handle(&self) -> MixerHandle {
        self.handle.clone()
    }

    /// Whether a system output device opened successfully.
    #[must_use]
    pub fn has_output(&self) -> bool {
        self.has_output
    }

    /// Read current mixer counters.
    #[must_use]
    pub fn stats(&self) -> MixerStats {
        self.handle.stats()
    }

    /// Wait on the host thread until queued commands and active playback finish.
    /// This is for command-line hosts; VM native methods must use `MixerHandle`.
    pub fn wait_until_idle(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            let stats = self.stats();
            let output_empty = self.output_buffer.as_ref().is_none_or(|buffer| {
                buffer
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .is_empty()
            });
            if stats.accepted_commands == stats.processed_commands
                && stats.active_voices == 0
                && output_empty
            {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Default for AudioMixer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AudioMixer {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let _ = self.output_stream.take();
    }
}

#[derive(Default)]
struct Counters {
    accepted_commands: AtomicU64,
    processed_commands: AtomicU64,
    dropped_commands: AtomicU64,
    decode_errors: AtomicU64,
    active_voices: AtomicUsize,
}

impl Counters {
    fn snapshot(&self) -> MixerStats {
        MixerStats {
            accepted_commands: self.accepted_commands.load(Ordering::Relaxed),
            processed_commands: self.processed_commands.load(Ordering::Relaxed),
            dropped_commands: self.dropped_commands.load(Ordering::Relaxed),
            decode_errors: self.decode_errors.load(Ordering::Relaxed),
            active_voices: self.active_voices.load(Ordering::Relaxed),
        }
    }
}

enum AudioCommand {
    Play {
        player_id: u64,
        format: AudioFormat,
        data: Arc<[u8]>,
    },
    Stop {
        player_id: u64,
    },
    StopAll,
}

type StereoFrame = [f32; 2];
type OutputBuffer = Arc<Mutex<VecDeque<f32>>>;

struct Voice {
    frames: Vec<StereoFrame>,
    cursor: usize,
}

struct OutputDevice {
    stream: cpal::Stream,
    buffer: OutputBuffer,
    sample_rate: u32,
}

fn open_output() -> Option<OutputDevice> {
    let device = cpal::default_host().default_output_device()?;
    let supported = device.default_output_config().ok()?;
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let channels = usize::from(config.channels);
    let sample_rate = config.sample_rate;
    let buffer = Arc::new(Mutex::new(VecDeque::with_capacity(sample_rate as usize)));
    let stream = match sample_format {
        cpal::SampleFormat::F32 => {
            let callback_buffer = buffer.clone();
            device
                .build_output_stream(
                    config,
                    move |output: &mut [f32], _| {
                        write_output(output, channels, &callback_buffer, |sample| sample);
                    },
                    |_| {},
                    None,
                )
                .ok()?
        }
        cpal::SampleFormat::I16 => {
            let callback_buffer = buffer.clone();
            device
                .build_output_stream(
                    config,
                    move |output: &mut [i16], _| {
                        write_output(output, channels, &callback_buffer, |sample| {
                            (sample * f32::from(i16::MAX)) as i16
                        });
                    },
                    |_| {},
                    None,
                )
                .ok()?
        }
        cpal::SampleFormat::U16 => {
            let callback_buffer = buffer.clone();
            device
                .build_output_stream(
                    config,
                    move |output: &mut [u16], _| {
                        write_output(output, channels, &callback_buffer, |sample| {
                            ((sample * 0.5 + 0.5) * f32::from(u16::MAX)) as u16
                        });
                    },
                    |_| {},
                    None,
                )
                .ok()?
        }
        _ => return None,
    };
    stream.play().ok()?;

    Some(OutputDevice {
        stream,
        buffer,
        sample_rate,
    })
}

fn write_output<T: Copy + Default>(
    output: &mut [T],
    channels: usize,
    buffer: &OutputBuffer,
    convert: impl Fn(f32) -> T,
) {
    let mut samples = buffer
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for frame in output.chunks_mut(channels.max(1)) {
        let left = samples.pop_front().unwrap_or(0.0);
        let right = samples.pop_front().unwrap_or(left);
        let frame_channels = frame.len();
        for (channel, sample) in frame.iter_mut().enumerate() {
            let value = if frame_channels == 1 {
                (left + right) * 0.5
            } else {
                match channel {
                    0 => left,
                    1 => right,
                    _ => (left + right) * 0.5,
                }
            };
            *sample = convert(value);
        }
    }
}

fn mixer_thread(
    receiver: Receiver<AudioCommand>,
    output: Option<OutputBuffer>,
    sample_rate: u32,
    counters: Arc<Counters>,
    stopped: Arc<AtomicBool>,
) {
    let mut voices = BTreeMap::<u64, Voice>::new();
    let frame_period = Duration::from_secs_f64(BLOCK_FRAMES as f64 / f64::from(sample_rate));
    let max_buffered_samples = sample_rate as usize * 2;

    while !stopped.load(Ordering::Acquire) {
        let mut received = false;
        while let Ok(command) = receiver.try_recv() {
            received = true;
            apply_command(command, sample_rate, &mut voices, &counters);
            if stopped.load(Ordering::Acquire) || !voices.is_empty() {
                break;
            }
        }
        if stopped.load(Ordering::Acquire) {
            break;
        }

        if voices.is_empty() {
            if !received {
                match receiver.recv_timeout(Duration::from_millis(10)) {
                    Ok(command) => apply_command(command, sample_rate, &mut voices, &counters),
                    Err(mpsc::RecvTimeoutError::Timeout | mpsc::RecvTimeoutError::Disconnected) => {
                    }
                }
            }
            continue;
        }

        if let Some(buffer) = &output {
            let buffered = buffer
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .len();
            if buffered >= max_buffered_samples {
                thread::sleep(frame_period);
                continue;
            }
        }

        let block = mix_block(&mut voices, BLOCK_FRAMES);
        if let Some(buffer) = &output {
            let mut output = buffer
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for frame in &block {
                output.push_back(frame[0].clamp(-1.0, 1.0));
                output.push_back(frame[1].clamp(-1.0, 1.0));
            }
        }
        counters
            .active_voices
            .store(voices.len(), Ordering::Relaxed);
        thread::sleep(frame_period);
    }
}

fn apply_command(
    command: AudioCommand,
    sample_rate: u32,
    voices: &mut BTreeMap<u64, Voice>,
    counters: &Counters,
) {
    match command {
        AudioCommand::Play {
            player_id,
            format,
            data,
        } => match decode(format, &data, sample_rate) {
            Ok(frames) if !frames.is_empty() => {
                voices.insert(player_id, Voice { frames, cursor: 0 });
            }
            Ok(_) => {
                voices.remove(&player_id);
            }
            Err(()) => {
                counters.decode_errors.fetch_add(1, Ordering::Relaxed);
            }
        },
        AudioCommand::Stop { player_id } => {
            voices.remove(&player_id);
        }
        AudioCommand::StopAll => voices.clear(),
    }
    counters
        .active_voices
        .store(voices.len(), Ordering::Relaxed);
    counters.processed_commands.fetch_add(1, Ordering::Relaxed);
}

fn decode(format: AudioFormat, data: &[u8], sample_rate: u32) -> Result<Vec<StereoFrame>, ()> {
    match format {
        AudioFormat::Midi => midi::decode(data, sample_rate),
        AudioFormat::Wav => wav::decode(data, sample_rate),
    }
}

fn mix_block(voices: &mut BTreeMap<u64, Voice>, frame_count: usize) -> Vec<StereoFrame> {
    let mut output = vec![[0.0; 2]; frame_count];
    for voice in voices.values_mut() {
        let count = (voice.frames.len() - voice.cursor).min(frame_count);
        for (mixed, sample) in output
            .iter_mut()
            .zip(&voice.frames[voice.cursor..voice.cursor + count])
        {
            mixed[0] += sample[0];
            mixed[1] += sample[1];
        }
        voice.cursor += count;
    }
    voices.retain(|_, voice| voice.cursor < voice.frames.len());
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_wav() -> Vec<u8> {
        let pcm = [0u8, 64, 128, 192];
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36u32 + pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&44_100u32.to_le_bytes());
        wav.extend_from_slice(&44_100u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&8u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(&pcm);
        wav
    }

    fn tiny_midi() -> Vec<u8> {
        let track = [
            0x00, 0x90, 0x45, 0x60, // note on
            0x60, 0x80, 0x45, 0x00, // note off after 96 ticks
            0x00, 0xff, 0x2f, 0x00, // end of track
        ];
        let mut midi = b"MThd".to_vec();
        midi.extend_from_slice(&6u32.to_be_bytes());
        midi.extend_from_slice(&0u16.to_be_bytes());
        midi.extend_from_slice(&1u16.to_be_bytes());
        midi.extend_from_slice(&96u16.to_be_bytes());
        midi.extend_from_slice(b"MTrk");
        midi.extend_from_slice(&(track.len() as u32).to_be_bytes());
        midi.extend_from_slice(&track);
        midi
    }

    #[test]
    fn decodes_pcm_wave_and_midi_to_audio_frames() {
        let wav = wav::decode(&tiny_wav(), MIX_RATE).expect("valid WAVE");
        let midi = midi::decode(&tiny_midi(), MIX_RATE).expect("valid MIDI");
        assert_eq!(wav.len(), 4);
        assert!(!midi.is_empty());
        assert!(midi.iter().any(|frame| frame[0] != 0.0));
    }

    #[test]
    fn invalid_sources_are_rejected() {
        assert!(wav::decode(b"not a wave", MIX_RATE).is_err());
        assert!(midi::decode(b"not midi", MIX_RATE).is_err());
    }

    #[test]
    fn bounded_queue_drops_newest_command() {
        let (sender, _receiver) = mpsc::sync_channel(1);
        let counters = Arc::new(Counters::default());
        let handle = MixerHandle {
            sender,
            stopped: Arc::new(AtomicBool::new(false)),
            counters,
        };

        assert_eq!(
            handle.try_play(1, AudioFormat::Wav, tiny_wav()),
            EnqueueResult::Queued
        );
        assert_eq!(handle.try_stop(1), EnqueueResult::DroppedNewest);
        assert_eq!(handle.stats().dropped_commands, 1);
    }

    #[test]
    fn vm_facing_calls_use_nonblocking_queue_api() {
        let mixer = AudioMixer::with_queue_capacity(2);
        let handle = mixer.handle();
        assert_eq!(
            handle.try_play(1, AudioFormat::Midi, tiny_midi()),
            EnqueueResult::Queued
        );
        assert_eq!(handle.try_stop(1), EnqueueResult::Queued);
    }

    #[test]
    fn mono_output_consumes_stereo_frames_and_downmixes() {
        let buffer = Arc::new(Mutex::new(VecDeque::from([
            0.25_f32, 0.75_f32, -0.5_f32, 0.5_f32,
        ])));
        let mut output = [0.0_f32; 2];
        write_output(&mut output, 1, &buffer, |sample| sample);
        assert_eq!(output, [0.5, 0.0]);
        assert!(buffer.lock().expect("buffer lock").is_empty());
    }
}
