use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const CLIPS_KEPT_FOR_REPLAY: usize = 20;
const CLIP_SAMPLE_RATE: u32 = 16_000;

pub fn clip_name_for_now() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    format!("{millis}.wav")
}

pub fn save_whisper_clip_in_the_background(clip_name: String, whisper_audio: Vec<f32>) {
    std::thread::spawn(move || {
        let Ok(rustle_directory) = crate::config::rustle_directory() else {
            return;
        };
        let clips_directory = rustle_directory.join("clips");
        if fs::create_dir_all(&clips_directory).is_err() {
            return;
        }
        let _ = write_mono_16_bit_wav(&clips_directory.join(clip_name), &whisper_audio);
        delete_all_but_the_newest_clips(&clips_directory, CLIPS_KEPT_FOR_REPLAY);
    });
}

pub fn wav_bytes_for_mono_16_bit(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_length = (samples.len() * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + data_length as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_length).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_length.to_le_bytes());
    for sample in samples {
        let scaled = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        bytes.extend_from_slice(&scaled.to_le_bytes());
    }
    bytes
}

pub fn mono_samples_from_16_bit_wav(bytes: &[u8]) -> Option<Vec<f32>> {
    let data_start = bytes.windows(4).position(|window| window == b"data")? + 8;
    Some(
        bytes
            .get(data_start..)?
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]) as f32 / i16::MAX as f32)
            .collect(),
    )
}

fn write_mono_16_bit_wav(path: &Path, samples: &[f32]) -> std::io::Result<()> {
    fs::File::create(path)?.write_all(&wav_bytes_for_mono_16_bit(samples, CLIP_SAMPLE_RATE))
}

fn delete_all_but_the_newest_clips(clips_directory: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(clips_directory) else {
        return;
    };
    let mut clips: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "wav"))
        .collect();
    clips.sort();
    let surplus = clips.len().saturating_sub(keep);
    for old_clip in clips.into_iter().take(surplus) {
        let _ = fs::remove_file(old_clip);
    }
}

#[cfg(test)]
mod tests {
    use super::{mono_samples_from_16_bit_wav, wav_bytes_for_mono_16_bit};

    #[test]
    fn a_clip_written_as_wav_reads_back_as_the_same_samples() {
        let samples = vec![0.0, 0.5, -0.5, 1.0, -1.0];
        let bytes = wav_bytes_for_mono_16_bit(&samples, 16_000);
        assert_eq!(bytes.len(), 44 + samples.len() * 2);
        let read_back = mono_samples_from_16_bit_wav(&bytes).unwrap();
        for (original, round_tripped) in samples.iter().zip(read_back.iter()) {
            assert!((original - round_tripped).abs() < 0.001);
        }
    }
}
