use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const WHISPER_SAMPLE_RATE: u32 = 16_000;
const SPEECH_RMS_MINIMUM: f32 = 0.012;
const SPEECH_PEAK_MINIMUM: f32 = 0.04;
const TRAILING_SILENCE_RMS_MAXIMUM: f32 = 0.005;
const TRAILING_SILENCE_WINDOW_SECONDS: f32 = 0.02;
const SPEECH_TAIL_KEPT_SECONDS: f32 = 0.3;
const PRE_ROLL_SECONDS: f32 = 1.0;

pub struct ActiveRecording {
    _keep_capturing: CaptureSession,
    samples: Arc<Mutex<Vec<f32>>>,
    sample_rate: u32,
    channels: u16,
}

enum CaptureSession {
    ListeningMicrophone(Arc<Mutex<PreRollCapture>>),
    #[cfg(windows)]
    Wasapi(crate::win_capture::WasapiCapture),
}

pub struct ListeningMicrophone {
    _stream: cpal::Stream,
    capture: Arc<Mutex<PreRollCapture>>,
    stream_failed: Arc<AtomicBool>,
    requested_device_name: Option<String>,
    sample_rate: u32,
    channels: u16,
}

struct PreRollCapture {
    pre_roll: VecDeque<f32>,
    pre_roll_capacity: usize,
    recording: Option<Arc<Mutex<Vec<f32>>>>,
}

impl PreRollCapture {
    fn holding_at_most(pre_roll_capacity: usize) -> Self {
        Self {
            pre_roll: VecDeque::with_capacity(pre_roll_capacity),
            pre_roll_capacity,
            recording: None,
        }
    }

    fn append_captured_samples(&mut self, data: impl IntoIterator<Item = f32>) {
        if let Some(recording) = &self.recording {
            if let Ok(mut samples) = recording.lock() {
                samples.extend(data);
            }
            return;
        }
        self.pre_roll.extend(data);
        let excess = self.pre_roll.len().saturating_sub(self.pre_roll_capacity);
        self.pre_roll.drain(..excess);
    }

    fn begin_recording_seeded_with_the_pre_roll(&mut self) -> Arc<Mutex<Vec<f32>>> {
        let seeded: Vec<f32> = self.pre_roll.drain(..).collect();
        let samples = Arc::new(Mutex::new(seeded));
        self.recording = Some(samples.clone());
        samples
    }

    fn end_recording_and_start_a_fresh_pre_roll(&mut self) {
        self.recording = None;
        self.pre_roll.clear();
    }
}

fn pre_roll_capacity_in_samples(sample_rate: u32, channels: u16) -> usize {
    (sample_rate as f32 * PRE_ROLL_SECONDS) as usize * channels.max(1) as usize
}

pub fn list_input_device_names() -> Result<Vec<String>> {
    let host = cpal::default_host();
    let mut names = Vec::new();
    for device in host.input_devices()? {
        if let Ok(name) = device.name() {
            names.push(name);
        }
    }
    Ok(names)
}

fn select_input_device(preferred_device_name: Option<&str>) -> Result<cpal::Device> {
    let host = cpal::default_host();
    if let Some(wanted) = preferred_device_name {
        for device in host.input_devices()? {
            if device.name().map(|name| name == wanted).unwrap_or(false) {
                return Ok(device);
            }
        }
    }
    host.default_input_device()
        .ok_or_else(|| anyhow!("no default input device found"))
}

pub fn recording_error_looks_like_a_closed_microphone(error: &impl std::fmt::Display) -> bool {
    let text = error.to_string().to_ascii_lowercase();
    text.contains("coreaudio")
        || text.contains("backend-specific")
        || text.contains("no default input")
        || text.contains("not authorized")
        || text.contains("access denied")
        || text.contains("microphone")
}

pub fn message_for_a_failed_recording(error: &impl std::fmt::Display) -> String {
    let text = error.to_string();
    write_audio_log(&format!("recording failed: {text}"));
    let lowered = text.to_ascii_lowercase();
    if lowered.contains("no default input") {
        "No microphone was found. Plug one in, or pick a different device.".to_string()
    } else if recording_error_looks_like_a_closed_microphone(&text) {
        "Rustle could not use the microphone. Enable it in Microphone settings, then try again."
            .to_string()
    } else {
        "Rustle could not start recording.".to_string()
    }
}

pub fn open_listening_microphone_if_access_is_already_allowed(
    preferred_device_name: Option<&str>,
) -> Option<ListeningMicrophone> {
    #[cfg(target_os = "macos")]
    {
        if !crate::mac_mic::microphone_access_is_granted() {
            return None;
        }
    }
    #[cfg(windows)]
    {
        let _ = preferred_device_name;
        None
    }
    #[cfg(not(windows))]
    {
        match open_listening_microphone_trying_the_default_if_needed(preferred_device_name) {
            Ok(listening) => Some(listening),
            Err(error) => {
                write_audio_log(&format!(
                    "listening microphone did not open at startup: {error}"
                ));
                None
            }
        }
    }
}

pub fn start_recording(
    listening: &mut Option<ListeningMicrophone>,
    preferred_device_name: Option<&str>,
) -> Result<ActiveRecording> {
    #[cfg(target_os = "macos")]
    {
        if crate::mac_mic::microphone_access_was_refused() {
            return Err(anyhow!(
                "Rustle could not use the microphone. Enable it in Microphone settings, then try again."
            ));
        }
        if crate::mac_mic::microphone_access_still_needs_a_prompt() {
            crate::mac_mic::prompt_for_microphone_access();
        }
    }
    #[cfg(windows)]
    {
        match crate::win_capture::start_wasapi_capture(preferred_device_name) {
            Ok((keep_capturing, samples, sample_rate, channels)) => {
                crate::win_capture::write_capture_log(&format!(
                    "wasapi recording rate={sample_rate} channels={channels}"
                ));
                return Ok(ActiveRecording {
                    _keep_capturing: CaptureSession::Wasapi(keep_capturing),
                    samples,
                    sample_rate,
                    channels,
                });
            }
            Err(error) => crate::win_capture::write_capture_log(&format!(
                "wasapi capture failed; using cpal: {error}"
            )),
        }
    }
    let still_suitable = listening
        .as_ref()
        .is_some_and(|microphone| microphone.still_suits(preferred_device_name));
    if !still_suitable {
        *listening = None;
        *listening = Some(open_listening_microphone_trying_the_default_if_needed(
            preferred_device_name,
        )?);
    }
    let microphone = listening
        .as_ref()
        .ok_or_else(|| anyhow!("the listening microphone did not open"))?;
    Ok(microphone.begin_recording_with_the_pre_roll())
}

impl ListeningMicrophone {
    fn still_suits(&self, preferred_device_name: Option<&str>) -> bool {
        !self.stream_failed.load(Ordering::SeqCst)
            && self.requested_device_name.as_deref() == preferred_device_name
    }

    fn begin_recording_with_the_pre_roll(&self) -> ActiveRecording {
        let samples = match self.capture.lock() {
            Ok(mut capture) => capture.begin_recording_seeded_with_the_pre_roll(),
            Err(poisoned) => poisoned
                .into_inner()
                .begin_recording_seeded_with_the_pre_roll(),
        };
        let pre_roll_samples = samples.lock().map(|seeded| seeded.len()).unwrap_or(0);
        write_audio_log(&format!(
            "recording with pre-roll seconds={:.2}",
            pre_roll_samples as f32 / (self.sample_rate as f32 * self.channels.max(1) as f32)
        ));
        ActiveRecording {
            _keep_capturing: CaptureSession::ListeningMicrophone(self.capture.clone()),
            samples,
            sample_rate: self.sample_rate,
            channels: self.channels,
        }
    }
}

fn open_listening_microphone_trying_the_default_if_needed(
    preferred_device_name: Option<&str>,
) -> Result<ListeningMicrophone> {
    match open_listening_microphone(preferred_device_name, preferred_device_name) {
        Ok(listening) => Ok(listening),
        Err(error) => {
            write_audio_log(&format!(
                "recording on the chosen microphone failed: {error}"
            ));
            if preferred_device_name.is_none() {
                return Err(error);
            }
            write_audio_log("trying the system default microphone");
            open_listening_microphone(None, preferred_device_name).map_err(|default_error| {
                write_audio_log(&format!(
                    "recording on the default microphone failed: {default_error}"
                ));
                default_error
            })
        }
    }
}

fn open_listening_microphone(
    device_name_to_open: Option<&str>,
    requested_device_name: Option<&str>,
) -> Result<ListeningMicrophone> {
    let device = select_input_device(device_name_to_open)?;
    let device_name = device.name().unwrap_or_else(|_| "unknown".to_string());
    let supported = device.default_input_config()?;

    let sample_rate = supported.sample_rate().0;
    let channels = supported.channels();
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();

    let capture = Arc::new(Mutex::new(PreRollCapture::holding_at_most(
        pre_roll_capacity_in_samples(sample_rate, channels),
    )));
    let sink = capture.clone();
    let stream_failed = Arc::new(AtomicBool::new(false));
    let failure_flag = stream_failed.clone();
    let report_stream_error = move |error| {
        failure_flag.store(true, Ordering::SeqCst);
        let message = format!("audio stream error: {error}");
        eprintln!("{message}");
        write_audio_log(&message);
    };

    let stream = match sample_format {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &config,
            move |data: &[f32], _| append_captured_samples(&sink, data.iter().copied()),
            report_stream_error,
            None,
        )?,
        cpal::SampleFormat::I16 => device.build_input_stream(
            &config,
            move |data: &[i16], _| {
                append_captured_samples(
                    &sink,
                    data.iter().map(|sample| *sample as f32 / i16::MAX as f32),
                );
            },
            report_stream_error,
            None,
        )?,
        cpal::SampleFormat::I32 => device.build_input_stream(
            &config,
            move |data: &[i32], _| {
                append_captured_samples(
                    &sink,
                    data.iter().map(|sample| *sample as f32 / i32::MAX as f32),
                );
            },
            report_stream_error,
            None,
        )?,
        cpal::SampleFormat::U16 => device.build_input_stream(
            &config,
            move |data: &[u16], _| {
                append_captured_samples(
                    &sink,
                    data.iter()
                        .map(|sample| (*sample as f32 / u16::MAX as f32) * 2.0 - 1.0),
                );
            },
            report_stream_error,
            None,
        )?,
        other => return Err(anyhow!("unsupported sample format: {other:?}")),
    };

    stream.play()?;
    write_audio_log(&format!(
        "cpal listening microphone opened device={device_name:?} rate={sample_rate} channels={channels} format={sample_format:?} pre_roll_seconds={PRE_ROLL_SECONDS}"
    ));
    Ok(ListeningMicrophone {
        _stream: stream,
        capture,
        stream_failed,
        requested_device_name: requested_device_name.map(str::to_string),
        sample_rate,
        channels,
    })
}

fn append_captured_samples(sink: &Mutex<PreRollCapture>, data: impl IntoIterator<Item = f32>) {
    if let Ok(mut capture) = sink.lock() {
        capture.append_captured_samples(data);
    }
}

fn write_audio_log(message: &str) {
    let Ok(directory) = crate::config::rustle_directory() else {
        return;
    };
    let path = directory.join("engine.log");
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| {
            use std::io::Write;
            writeln!(file, "{stamp} {message}")
        });
}

impl ActiveRecording {
    pub fn samples_handle(&self) -> Arc<Mutex<Vec<f32>>> {
        self.samples.clone()
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }
}

pub fn stop_recording(active: ActiveRecording) -> (Vec<f32>, u32, u16) {
    let ActiveRecording {
        _keep_capturing,
        samples,
        sample_rate,
        channels,
    } = active;
    match _keep_capturing {
        CaptureSession::ListeningMicrophone(capture) => match capture.lock() {
            Ok(mut capture) => capture.end_recording_and_start_a_fresh_pre_roll(),
            Err(poisoned) => poisoned
                .into_inner()
                .end_recording_and_start_a_fresh_pre_roll(),
        },
        #[cfg(windows)]
        CaptureSession::Wasapi(keep_capturing) => drop(keep_capturing),
    }
    let captured = match samples.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    };
    (captured, sample_rate, channels)
}

pub fn root_mean_square_amplitude(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_of_squares: f32 = samples.iter().map(|sample| sample * sample).sum();
    (sum_of_squares / samples.len() as f32).sqrt()
}

pub fn clip_is_quieter_than_speech(samples: &[f32]) -> bool {
    root_mean_square_amplitude(samples) < SPEECH_RMS_MINIMUM
}

pub fn clip_has_a_speech_peak(samples: &[f32]) -> bool {
    samples
        .iter()
        .any(|sample| sample.abs() >= SPEECH_PEAK_MINIMUM)
}

pub fn clip_has_sustained_speech(samples: &[f32], sample_rate: u32) -> bool {
    let minimum_spoken_samples = (sample_rate as usize) / 2;
    samples
        .iter()
        .filter(|sample| sample.abs() >= SPEECH_PEAK_MINIMUM)
        .count()
        >= minimum_spoken_samples
}

pub fn trim_quiet_edges(samples: &[f32]) -> &[f32] {
    trim_trailing_silence(samples, WHISPER_SAMPLE_RATE)
}

pub fn trim_trailing_silence(samples: &[f32], sample_rate: u32) -> &[f32] {
    let window_length = ((sample_rate as f32 * TRAILING_SILENCE_WINDOW_SECONDS) as usize).max(1);
    let Some(last_voiced_window) = samples
        .chunks(window_length)
        .rposition(|window| root_mean_square_amplitude(window) >= TRAILING_SILENCE_RMS_MAXIMUM)
    else {
        return samples;
    };
    let end_of_last_voiced_window = (last_voiced_window + 1) * window_length;
    let kept_tail = (sample_rate as f32 * SPEECH_TAIL_KEPT_SECONDS) as usize;
    let end = end_of_last_voiced_window
        .saturating_add(kept_tail)
        .min(samples.len());
    &samples[..end]
}

pub fn downmix_to_mono(interleaved_samples: &[f32], channels: u16) -> Vec<f32> {
    if channels <= 1 {
        return interleaved_samples.to_vec();
    }
    let channel_count = channels as usize;
    interleaved_samples
        .chunks(channel_count)
        .map(|frame| frame.iter().sum::<f32>() / channel_count as f32)
        .collect()
}

pub fn resample_linear(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate || input.is_empty() {
        return input.to_vec();
    }
    let ratio = to_rate as f64 / from_rate as f64;
    let output_length = ((input.len() as f64) * ratio) as usize;
    let last_index = input.len() - 1;
    (0..output_length)
        .map(|output_index| {
            let source_position = output_index as f64 / ratio;
            let lower_index = source_position.floor() as usize;
            let fraction = (source_position - lower_index as f64) as f32;
            let lower_sample = input[lower_index.min(last_index)];
            let upper_sample = input[(lower_index + 1).min(last_index)];
            lower_sample + (upper_sample - lower_sample) * fraction
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        clip_has_a_speech_peak, clip_is_quieter_than_speech, root_mean_square_amplitude,
        trim_quiet_edges, trim_trailing_silence, PreRollCapture, WHISPER_SAMPLE_RATE,
    };

    #[test]
    fn pre_roll_keeps_only_the_most_recent_samples() {
        let mut capture = PreRollCapture::holding_at_most(4);
        capture.append_captured_samples([1.0, 2.0, 3.0]);
        capture.append_captured_samples([4.0, 5.0, 6.0]);
        let recording = capture.begin_recording_seeded_with_the_pre_roll();
        assert_eq!(*recording.lock().unwrap(), vec![3.0, 4.0, 5.0, 6.0]);
    }

    #[test]
    fn a_recording_starts_with_the_pre_roll_and_keeps_everything_after_it() {
        let mut capture = PreRollCapture::holding_at_most(2);
        capture.append_captured_samples([1.0, 2.0, 3.0]);
        let recording = capture.begin_recording_seeded_with_the_pre_roll();
        capture.append_captured_samples([4.0, 5.0, 6.0, 7.0]);
        assert_eq!(
            *recording.lock().unwrap(),
            vec![2.0, 3.0, 4.0, 5.0, 6.0, 7.0]
        );
    }

    #[test]
    fn the_next_recording_does_not_reuse_audio_from_the_previous_one() {
        let mut capture = PreRollCapture::holding_at_most(4);
        capture.append_captured_samples([1.0, 2.0]);
        let first = capture.begin_recording_seeded_with_the_pre_roll();
        capture.append_captured_samples([3.0, 4.0]);
        capture.end_recording_and_start_a_fresh_pre_roll();
        capture.append_captured_samples([9.0]);
        let second = capture.begin_recording_seeded_with_the_pre_roll();
        assert_eq!(*first.lock().unwrap(), vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(*second.lock().unwrap(), vec![9.0]);
    }

    #[test]
    fn silence_is_quieter_than_speech() {
        let silence = [0.0f32; 1600];
        assert!(clip_is_quieter_than_speech(&silence));
        assert!(!clip_has_a_speech_peak(&silence));
        assert_eq!(root_mean_square_amplitude(&silence), 0.0);
    }

    #[test]
    fn a_short_word_still_has_a_speech_peak() {
        let mut clip = vec![0.0f32; 16000];
        for sample in &mut clip[8000..8600] {
            *sample = 0.2;
        }
        assert!(clip_has_a_speech_peak(&clip));
    }

    #[test]
    fn trim_quiet_edges_keeps_the_last_spoken_peak() {
        let mut clip = vec![0.0f32; WHISPER_SAMPLE_RATE as usize * 4];
        for sample in &mut clip[2000..2600] {
            *sample = 0.2;
        }
        let trimmed = trim_quiet_edges(&clip);
        assert!(trimmed.len() < clip.len());
        assert!(trimmed.iter().any(|sample| *sample == 0.2));
        assert_eq!(trimmed[0], 0.0);
        assert_eq!(trimmed[trimmed.len() - 1], 0.0);
    }

    #[test]
    fn trailing_silence_trim_keeps_the_start_of_the_clip() {
        let mut clip = vec![0.0f32; WHISPER_SAMPLE_RATE as usize * 3];
        for sample in &mut clip[1000..1600] {
            *sample = 0.2;
        }
        let trimmed = trim_trailing_silence(&clip, WHISPER_SAMPLE_RATE);
        assert_eq!(trimmed[0], 0.0);
        assert!(trimmed.len() > 1600);
        assert!(trimmed.len() < clip.len());
    }

    #[test]
    fn trailing_silence_trim_keeps_a_short_tail_after_quiet_speech_and_drops_room_noise() {
        let mut clip = vec![0.0005f32; WHISPER_SAMPLE_RATE as usize * 3];
        for sample in &mut clip[..WHISPER_SAMPLE_RATE as usize] {
            *sample = 0.02;
        }
        let trimmed = trim_trailing_silence(&clip, WHISPER_SAMPLE_RATE);
        let tail_seconds =
            (trimmed.len() - WHISPER_SAMPLE_RATE as usize) as f32 / WHISPER_SAMPLE_RATE as f32;
        assert!((0.25..=0.35).contains(&tail_seconds));
    }

    #[test]
    fn trailing_silence_trim_leaves_a_silent_clip_alone() {
        let clip = vec![0.0005f32; WHISPER_SAMPLE_RATE as usize];
        assert_eq!(
            trim_trailing_silence(&clip, WHISPER_SAMPLE_RATE).len(),
            clip.len()
        );
    }

    #[test]
    fn coreaudio_errors_are_treated_as_a_closed_microphone() {
        assert!(super::recording_error_looks_like_a_closed_microphone(
            &"A backend-specific error has occurred: An unknown error unknown to the coreaudio-rs API occurred"
        ));
        assert!(super::recording_error_looks_like_a_closed_microphone(
            &"Rustle could not use the microphone. Enable it in Microphone settings, then try again."
        ));
        assert!(!super::recording_error_looks_like_a_closed_microphone(
            &"unsupported sample format: F64"
        ));
    }

    #[test]
    fn a_missing_input_device_gets_a_plain_microphone_message() {
        assert_eq!(
            super::message_for_a_failed_recording(&"no default input device found"),
            "No microphone was found. Plug one in, or pick a different device."
        );
        assert_eq!(
            super::message_for_a_failed_recording(
                &"A backend-specific error has occurred: An unknown error unknown to the coreaudio-rs API occurred"
            ),
            "Rustle could not use the microphone. Enable it in Microphone settings, then try again."
        );
        assert_eq!(
            super::message_for_a_failed_recording(&"unsupported sample format: F64"),
            "Rustle could not start recording."
        );
    }
}
