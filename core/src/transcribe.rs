use anyhow::{anyhow, Result};

use crate::config::Correction;
use crate::spoken_endings::TimedWord;
use crate::transcript::is_nonspeech_annotation;
pub use crate::transcript::{
    final_pass_only_extends_the_spoken_words, final_pass_threw_away_the_spoken_words,
    transcript_has_punctuation_standing_in_for_a_word, transcript_is_a_whisper_blank_phrase,
    transcript_is_only_a_whisper_outro, transcript_is_only_thanks, without_trailing_whisper_outros,
};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

const WHISPER_RETRY_BEAM_SIZE: i32 = 5;
const WHISPER_TIMESTAMP_TICKS_PER_SECOND: f32 = 100.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimedTranscript {
    pub text: String,
    pub words: Vec<TimedWord>,
}

pub struct WhisperTranscriber {
    context: WhisperContext,
}

impl WhisperTranscriber {
    pub fn load_from_path(model_path: &str) -> Result<Self> {
        let context =
            WhisperContext::new_with_params(model_path, WhisperContextParameters::default())
                .map_err(|error| anyhow!("failed to load model at {model_path}: {error}"))?;
        Ok(Self { context })
    }

    pub fn transcribe_the_whole_clip(&self, audio: &[f32]) -> Result<String> {
        self.transcribe_the_live_clip_with_vocabulary(audio, &[])
    }

    pub fn transcribe_the_whole_clip_with_word_timings(
        &self,
        audio: &[f32],
    ) -> Result<TimedTranscript> {
        self.transcribe_with_word_timings(audio, SamplingStrategy::Greedy { best_of: 1 }, &[])
    }

    pub fn transcribe_the_whole_clip_with_beam_search_and_word_timings(
        &self,
        audio: &[f32],
    ) -> Result<TimedTranscript> {
        self.transcribe_with_word_timings(
            audio,
            SamplingStrategy::BeamSearch {
                beam_size: WHISPER_RETRY_BEAM_SIZE,
                patience: -1.0,
            },
            &[],
        )
    }

    pub fn transcribe_the_whole_clip_with_beam_search(&self, audio: &[f32]) -> Result<String> {
        self.transcribe_with_sampling_strategy(
            audio,
            SamplingStrategy::BeamSearch {
                beam_size: WHISPER_RETRY_BEAM_SIZE,
                patience: -1.0,
            },
            &[],
        )
    }

    pub fn transcribe_the_live_clip_with_vocabulary(
        &self,
        audio: &[f32],
        corrections: &[Correction],
    ) -> Result<String> {
        self.transcribe_with_sampling_strategy(
            audio,
            SamplingStrategy::Greedy { best_of: 1 },
            corrections,
        )
    }

    pub fn transcribe_the_finished_clip(&self, audio: &[f32]) -> Result<String> {
        self.transcribe_the_finished_clip_with_vocabulary(audio, &[])
    }

    pub fn transcribe_the_finished_clip_with_vocabulary(
        &self,
        audio: &[f32],
        corrections: &[Correction],
    ) -> Result<String> {
        self.transcribe_with_sampling_strategy(
            audio,
            SamplingStrategy::Greedy { best_of: 1 },
            corrections,
        )
    }

    fn transcribe_with_sampling_strategy(
        &self,
        audio: &[f32],
        sampling_strategy: SamplingStrategy,
        corrections: &[Correction],
    ) -> Result<String> {
        Ok(self
            .transcribe_with_word_timings(audio, sampling_strategy, corrections)?
            .text)
    }

    fn transcribe_with_word_timings(
        &self,
        audio: &[f32],
        sampling_strategy: SamplingStrategy,
        corrections: &[Correction],
    ) -> Result<TimedTranscript> {
        if audio.is_empty() {
            return Ok(TimedTranscript::default());
        }
        let mut state = self.context.create_state()?;

        let mut params = FullParams::new(sampling_strategy);
        params.set_language(Some("en"));
        params.set_print_progress(false);
        params.set_print_special(false);
        params.set_print_realtime(false);
        params.set_no_context(true);
        params.set_single_segment(false);
        params.set_suppress_blank(true);
        params.set_suppress_non_speech_tokens(true);
        params.set_token_timestamps(true);
        let prompt =
            build_transcription_prompt(crate::uk_english::prefers_british_english(), corrections);
        if !prompt.is_empty() {
            params.set_initial_prompt(&prompt);
        }

        state.full(params, audio)?;

        let segment_count = state.full_n_segments()?;
        let mut transcript = TimedTranscript::default();
        for segment_index in 0..segment_count {
            let segment = String::from_utf8_lossy(&state.full_get_segment_bytes(segment_index)?)
                .replace(char::REPLACEMENT_CHARACTER, "");
            if is_nonspeech_annotation(segment.trim()) {
                continue;
            }
            transcript.text.push_str(&segment);
            for token_index in 0..state.full_n_tokens(segment_index)? {
                let piece = state
                    .full_get_token_text_lossy(segment_index, token_index)?
                    .replace(char::REPLACEMENT_CHARACTER, "");
                if token_text_is_a_whisper_control_marker(&piece) {
                    continue;
                }
                let timing = state.full_get_token_data(segment_index, token_index)?;
                add_token_to_timed_words(
                    &mut transcript.words,
                    &piece,
                    timing.t0 as f32 / WHISPER_TIMESTAMP_TICKS_PER_SECOND,
                    timing.t1 as f32 / WHISPER_TIMESTAMP_TICKS_PER_SECOND,
                );
            }
        }
        Ok(transcript)
    }
}

fn token_text_is_a_whisper_control_marker(piece: &str) -> bool {
    piece.starts_with("[_") || piece.starts_with("<|")
}

fn add_token_to_timed_words(
    words: &mut Vec<TimedWord>,
    piece: &str,
    start_seconds: f32,
    end_seconds: f32,
) {
    let continues_the_previous_word = !piece.starts_with(char::is_whitespace);
    match words.last_mut() {
        Some(previous) if continues_the_previous_word => {
            previous.text.push_str(piece);
            previous.end_seconds = end_seconds;
        }
        _ => words.push(TimedWord {
            text: piece.trim().to_string(),
            start_seconds,
            end_seconds,
        }),
    }
}

fn build_transcription_prompt(british_english: bool, corrections: &[Correction]) -> String {
    let mut prompt = if british_english {
        "British English spelling.".to_string()
    } else {
        String::new()
    };
    let mut vocabulary = Vec::new();
    let mut character_count = prompt.chars().count();
    for correction in corrections.iter().rev() {
        let written = correction.written.trim();
        if written.is_empty() || vocabulary.contains(&written) {
            continue;
        }
        let added_characters = written.chars().count() + 2;
        if character_count + added_characters > 600 {
            continue;
        }
        vocabulary.push(written);
        character_count += added_characters;
    }
    if !vocabulary.is_empty() {
        if !prompt.is_empty() {
            prompt.push(' ');
        }
        prompt.push_str("Vocabulary: ");
        prompt.push_str(&vocabulary.join(", "));
        prompt.push('.');
    }
    prompt
}

#[cfg(test)]
mod tests {
    use super::build_transcription_prompt;
    use crate::config::Correction;

    #[test]
    fn recognition_vocabulary_uses_corrected_spellings_without_spoken_mishearings() {
        let prompt = build_transcription_prompt(
            true,
            &[Correction {
                spoken: "Shoo berry Ness".into(),
                written: "Shoeburyness".into(),
            }],
        );
        assert!(prompt.contains("British English spelling."));
        assert!(prompt.contains("Shoeburyness"));
        assert!(!prompt.contains("Shoo berry Ness"));
        assert_eq!(build_transcription_prompt(false, &[]), "");
    }

    #[test]
    fn recognition_vocabulary_prioritises_recent_corrections_with_a_bounded_prompt() {
        let mut corrections: Vec<_> = (0..100)
            .map(|index| Correction {
                spoken: index.to_string(),
                written: format!("Corrected name {index}"),
            })
            .collect();
        corrections.push(Correction {
            spoken: "latest".into(),
            written: "🦀 Shoeburyness".into(),
        });
        let prompt = build_transcription_prompt(false, &corrections);
        assert!(prompt.starts_with("Vocabulary: 🦀 Shoeburyness"));
        assert!(prompt.chars().count() < 620);
    }
}
