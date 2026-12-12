use crate::transcript::{
    split_off_one_trailing_whisper_outro, without_trailing_broadcast_sign_off_sentences,
    without_trailing_youtube_caption_credits,
};

const VOICED_WINDOW_SECONDS: f32 = 0.02;
const VOICED_WINDOW_RMS_MINIMUM: f32 = 0.005;
const SPOKEN_ENDING_MINIMUM_VOICED_SECONDS: f32 = 0.1;
const SPOKEN_ENDING_MINIMUM_VOICED_FRACTION: f32 = 0.15;
const SHORTEST_ENDING_SPAN_SECONDS: f32 = 0.1;

#[derive(Clone, Debug, PartialEq)]
pub struct TimedWord {
    pub text: String,
    pub start_seconds: f32,
    pub end_seconds: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndingVerdict {
    SpokenOverVoice,
    InventedOverSilence,
    KeptWithoutReliableTimings,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EndingJudgement {
    pub ending: String,
    pub voiced_seconds: f32,
    pub voiced_fraction: f32,
    pub verdict: EndingVerdict,
}

#[derive(Clone, Debug, PartialEq)]
pub struct JudgedTranscript {
    pub text: String,
    pub judgements: Vec<EndingJudgement>,
}

pub fn without_whisper_endings_invented_over_silence(
    text: &str,
    words: &[TimedWord],
    audio: &[f32],
    sample_rate: u32,
) -> JudgedTranscript {
    let mut current = without_trailing_youtube_caption_credits(text.trim_end());
    let spoken_words: Vec<&TimedWord> = words
        .iter()
        .filter(|word| word_has_letters_or_digits(&word.text))
        .collect();
    let mut words_still_in_the_text = spoken_words.len();
    let mut judgements = Vec::new();
    while let Some((head, ending)) = split_off_one_trailing_whisper_outro(&current) {
        if head == current {
            break;
        }
        let ending_word_count = ending
            .split_whitespace()
            .filter(|word| word_has_letters_or_digits(word))
            .count();
        let judgement = judge_ending_against_the_audio(
            &ending,
            &spoken_words[..words_still_in_the_text],
            ending_word_count,
            audio,
            sample_rate,
        );
        let invented = judgement.verdict == EndingVerdict::InventedOverSilence;
        judgements.push(judgement);
        if !invented {
            break;
        }
        let without_sign_off = without_trailing_broadcast_sign_off_sentences(&head);
        words_still_in_the_text -= ending_word_count;
        words_still_in_the_text -= head
            .split_whitespace()
            .filter(|word| word_has_letters_or_digits(word))
            .count()
            - without_sign_off
                .split_whitespace()
                .filter(|word| word_has_letters_or_digits(word))
                .count();
        current = without_sign_off;
    }
    JudgedTranscript {
        text: current,
        judgements,
    }
}

pub fn voiced_seconds_in_the_clip(audio: &[f32], sample_rate: u32) -> f32 {
    voiced_seconds_between(
        audio,
        sample_rate,
        0.0,
        audio.len() as f32 / sample_rate as f32,
    )
}

fn judge_ending_against_the_audio(
    ending: &str,
    words_up_to_the_ending: &[&TimedWord],
    ending_word_count: usize,
    audio: &[f32],
    sample_rate: u32,
) -> EndingJudgement {
    let kept_without_reliable_timings = EndingJudgement {
        ending: ending.to_string(),
        voiced_seconds: 0.0,
        voiced_fraction: 0.0,
        verdict: EndingVerdict::KeptWithoutReliableTimings,
    };
    if ending_word_count == 0 || words_up_to_the_ending.len() <= ending_word_count {
        return kept_without_reliable_timings;
    }
    let first_ending_index = words_up_to_the_ending.len() - ending_word_count;
    let ending_words = &words_up_to_the_ending[first_ending_index..];
    if letters_and_digits_in_lowercase(
        &ending_words
            .iter()
            .map(|word| word.text.as_str())
            .collect::<String>(),
    ) != letters_and_digits_in_lowercase(ending)
    {
        return kept_without_reliable_timings;
    }
    let word_before_the_ending = words_up_to_the_ending[first_ending_index - 1];
    if word_before_the_ending.end_seconds <= word_before_the_ending.start_seconds {
        return kept_without_reliable_timings;
    }
    let start_seconds = ending_words[0].start_seconds;
    let end_seconds = ending_words[ending_words.len() - 1].end_seconds;
    let voiced_seconds = voiced_seconds_between(audio, sample_rate, start_seconds, end_seconds);
    let voiced_fraction =
        voiced_seconds / (end_seconds - start_seconds).max(SHORTEST_ENDING_SPAN_SECONDS);
    let verdict = if voiced_seconds >= SPOKEN_ENDING_MINIMUM_VOICED_SECONDS
        && voiced_fraction >= SPOKEN_ENDING_MINIMUM_VOICED_FRACTION
    {
        EndingVerdict::SpokenOverVoice
    } else {
        EndingVerdict::InventedOverSilence
    };
    EndingJudgement {
        ending: ending.to_string(),
        voiced_seconds,
        voiced_fraction,
        verdict,
    }
}

fn voiced_seconds_between(
    audio: &[f32],
    sample_rate: u32,
    start_seconds: f32,
    end_seconds: f32,
) -> f32 {
    let sample_index_at =
        |seconds: f32| ((seconds.max(0.0) * sample_rate as f32) as usize).min(audio.len());
    let start = sample_index_at(start_seconds);
    let end = sample_index_at(end_seconds).max(start);
    let window_length = ((sample_rate as f32 * VOICED_WINDOW_SECONDS) as usize).max(1);
    let voiced_windows = audio[start..end]
        .chunks(window_length)
        .filter(|window| window_root_mean_square(window) >= VOICED_WINDOW_RMS_MINIMUM)
        .count();
    voiced_windows as f32 * VOICED_WINDOW_SECONDS
}

fn window_root_mean_square(window: &[f32]) -> f32 {
    if window.is_empty() {
        return 0.0;
    }
    (window.iter().map(|sample| sample * sample).sum::<f32>() / window.len() as f32).sqrt()
}

fn word_has_letters_or_digits(word: &str) -> bool {
    word.chars().any(char::is_alphanumeric)
}

fn letters_and_digits_in_lowercase(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_SAMPLE_RATE: u32 = 16_000;

    fn audio_voiced_between(total_seconds: f32, voiced: &[(f32, f32)]) -> Vec<f32> {
        let length = (total_seconds * TEST_SAMPLE_RATE as f32) as usize;
        (0..length)
            .map(|index| {
                let seconds = index as f32 / TEST_SAMPLE_RATE as f32;
                if voiced
                    .iter()
                    .any(|(start, end)| seconds >= *start && seconds < *end)
                {
                    0.05 * (seconds * 2_000.0).sin()
                } else {
                    0.0
                }
            })
            .collect()
    }

    fn timed(text: &str, start_seconds: f32, end_seconds: f32) -> TimedWord {
        TimedWord {
            text: text.to_string(),
            start_seconds,
            end_seconds,
        }
    }

    fn words_for_success_then_thank_you(thank_start: f32, you_end: f32) -> Vec<TimedWord> {
        vec![
            timed("It's", 2.99, 3.31),
            timed("100%", 3.31, 4.12),
            timed("success.", 4.14, 4.98),
            timed("Thank", thank_start, thank_start + 0.2),
            timed("you.", thank_start + 0.23, you_end),
        ]
    }

    #[test]
    fn a_thank_you_said_over_the_voice_is_kept() {
        let audio = audio_voiced_between(5.7, &[(0.0, 4.98), (5.02, 5.5)]);
        let judged = without_whisper_endings_invented_over_silence(
            "It's 100% success. Thank you.",
            &words_for_success_then_thank_you(5.02, 5.55),
            &audio,
            TEST_SAMPLE_RATE,
        );
        assert_eq!(judged.text, "It's 100% success. Thank you.");
        assert_eq!(judged.judgements[0].verdict, EndingVerdict::SpokenOverVoice);
    }

    #[test]
    fn a_thank_you_invented_over_silence_is_removed() {
        let audio = audio_voiced_between(7.0, &[(0.0, 4.98)]);
        let judged = without_whisper_endings_invented_over_silence(
            "It's 100% success. Thank you.",
            &words_for_success_then_thank_you(5.0, 7.0),
            &audio,
            TEST_SAMPLE_RATE,
        );
        assert_eq!(judged.text, "It's 100% success.");
        assert_eq!(
            judged.judgements[0].verdict,
            EndingVerdict::InventedOverSilence
        );
    }

    #[test]
    fn a_thank_you_stretched_mostly_over_silence_is_removed() {
        let audio = audio_voiced_between(7.0, &[(0.0, 5.15)]);
        let judged = without_whisper_endings_invented_over_silence(
            "It's 100% success. Thank you.",
            &words_for_success_then_thank_you(5.0, 7.0),
            &audio,
            TEST_SAMPLE_RATE,
        );
        assert_eq!(judged.text, "It's 100% success.");
    }

    #[test]
    fn repeated_invented_endings_are_all_removed() {
        let audio = audio_voiced_between(9.0, &[(0.0, 4.98)]);
        let mut words = words_for_success_then_thank_you(5.0, 6.0);
        words.push(timed("Thank", 6.0, 7.0));
        words.push(timed("you.", 7.0, 9.0));
        let judged = without_whisper_endings_invented_over_silence(
            "It's 100% success. Thank you. Thank you.",
            &words,
            &audio,
            TEST_SAMPLE_RATE,
        );
        assert_eq!(judged.text, "It's 100% success.");
        assert_eq!(judged.judgements.len(), 2);
    }

    #[test]
    fn collapsed_timings_keep_the_ending() {
        let audio = audio_voiced_between(5.7, &[(0.0, 5.7)]);
        let words = vec![
            timed("100%", 5.69, 5.69),
            timed("success.", 5.69, 5.69),
            timed("Thank", 5.69, 5.69),
            timed("you.", 5.69, 5.69),
        ];
        let judged = without_whisper_endings_invented_over_silence(
            "100% success. Thank you.",
            &words,
            &audio,
            TEST_SAMPLE_RATE,
        );
        assert_eq!(judged.text, "100% success. Thank you.");
        assert_eq!(
            judged.judgements[0].verdict,
            EndingVerdict::KeptWithoutReliableTimings
        );
    }

    #[test]
    fn missing_or_mismatched_timings_keep_the_ending() {
        let audio = audio_voiced_between(5.7, &[]);
        let without_timings = without_whisper_endings_invented_over_silence(
            "Hello. Bye.",
            &[],
            &audio,
            TEST_SAMPLE_RATE,
        );
        assert_eq!(without_timings.text, "Hello. Bye.");
        let mismatched = without_whisper_endings_invented_over_silence(
            "Hello. Bye.",
            &[timed("Hello.", 0.0, 1.0), timed("Goodbye.", 1.0, 2.0)],
            &audio,
            TEST_SAMPLE_RATE,
        );
        assert_eq!(mismatched.text, "Hello. Bye.");
    }

    #[test]
    fn transcripts_without_an_outro_are_untouched() {
        let audio = audio_voiced_between(2.0, &[(0.0, 2.0)]);
        let judged = without_whisper_endings_invented_over_silence(
            "Please send the invoice.",
            &[],
            &audio,
            TEST_SAMPLE_RATE,
        );
        assert_eq!(judged.text, "Please send the invoice.");
        assert!(judged.judgements.is_empty());
    }
}
