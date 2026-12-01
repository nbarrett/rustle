use crate::config::{apply_corrections, Correction};
use crate::uk_english::apply_uk_spellings;

pub fn is_nonspeech_annotation(segment: &str) -> bool {
    (segment.starts_with('[') && segment.ends_with(']'))
        || (segment.starts_with('(') && segment.ends_with(')'))
}

const WHISPER_OUTRO_PHRASES: &[&str] = &[
    "thank you very much",
    "thank you so much",
    "thank you thank you",
    "thanks so much",
    "thanks a lot",
    "thanks thanks",
    "thank you",
    "thanks",
    "see you next week",
    "see you next time",
    "see you later",
    "see you soon",
    "see ya later",
    "see ya soon",
    "good bye",
    "goodbye",
    "bye bye",
    "okay bye",
    "ok bye",
    "take care",
    "see you",
    "see ya",
    "cheers",
    "okay",
    "cya",
    "bye",
    "ok",
    "i am sorry",
    "i m sorry",
    "sorry",
];

pub fn transcript_is_only_thanks(text: &str) -> bool {
    matches!(
        normalised_transcript_words(text).as_str(),
        "thank you"
            | "thanks"
            | "thank you so much"
            | "thanks so much"
            | "thank you very much"
            | "thanks a lot"
            | "thank you thank you"
            | "thanks thanks"
    )
}

fn transcript_is_only_a_whisper_farewell(text: &str) -> bool {
    matches!(
        normalised_transcript_words(text).as_str(),
        "bye"
            | "goodbye"
            | "good bye"
            | "bye bye"
            | "see you"
            | "see ya"
            | "see ya later"
            | "see ya soon"
            | "cya"
            | "see you soon"
            | "see you later"
            | "see you next week"
            | "see you next time"
            | "take care"
            | "cheers"
            | "ok"
            | "okay"
            | "ok bye"
            | "okay bye"
    )
}

fn transcript_is_only_a_whisper_apology(text: &str) -> bool {
    matches!(
        normalised_transcript_words(text).as_str(),
        "sorry" | "i m sorry" | "i am sorry"
    )
}

fn words_are_only_whisper_outro_phrases(words: &str) -> bool {
    let mut remaining = words.trim();
    if remaining.is_empty() {
        return false;
    }
    while !remaining.is_empty() {
        let matched = WHISPER_OUTRO_PHRASES.iter().find(|phrase| {
            remaining == **phrase
                || remaining
                    .strip_prefix(*phrase)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        });
        let Some(phrase) = matched else {
            return false;
        };
        remaining = remaining[phrase.len()..].trim_start();
    }
    true
}

pub fn transcript_is_only_a_whisper_outro(text: &str) -> bool {
    transcript_is_only_thanks(text)
        || transcript_is_only_a_whisper_farewell(text)
        || transcript_is_only_a_whisper_apology(text)
        || words_are_only_whisper_outro_phrases(&normalised_transcript_words(text))
}

pub fn final_pass_threw_away_the_spoken_words(live: &str, spoken: &str) -> bool {
    let live_words = normalised_transcript_words(live);
    let spoken_words = normalised_transcript_words(spoken);
    if live_words.is_empty() {
        return false;
    }
    if spoken_words.is_empty() {
        return true;
    }
    if transcript_is_a_whisper_blank_phrase(spoken) {
        return true;
    }
    if transcript_is_only_a_whisper_outro(spoken) && spoken_words != live_words {
        return true;
    }
    live_words.starts_with(&spoken_words) && live_words.len() > spoken_words.len()
}

pub fn final_pass_only_extends_the_spoken_words(live: &str, spoken: &str) -> bool {
    let live_words = normalised_transcript_words(live);
    let spoken_words = normalised_transcript_words(spoken);
    !live_words.is_empty()
        && spoken_words.starts_with(&live_words)
        && spoken_words.len() >= live_words.len()
}

fn strip_one_trailing_whisper_outro(text: &str) -> Option<String> {
    let without_end_marks = text.trim_end_matches(|character: char| {
        matches!(character, '.' | '!' | '?' | ',' | ';' | ':') || character.is_whitespace()
    });
    let boundary =
        without_end_marks.rfind(|character: char| matches!(character, '.' | '!' | '?'))?;
    let tail = without_end_marks[boundary + 1..].trim();
    if tail.is_empty() || !transcript_is_a_trailing_whisper_outro(tail) {
        return None;
    }
    let head = without_end_marks[..=boundary].trim_end();
    if head.is_empty() {
        return None;
    }
    Some(without_a_period_stacked_on_another_end_mark(head))
}

fn without_a_period_stacked_on_another_end_mark(text: &str) -> String {
    let trimmed = text.trim_end();
    if let Some(without_period) = trimmed.strip_suffix('.') {
        if without_period.ends_with('?') || without_period.ends_with('!') {
            return without_period.trim_end().to_string();
        }
    }
    trimmed.to_string()
}

pub fn transcript_is_a_trailing_whisper_outro(text: &str) -> bool {
    transcript_is_only_a_whisper_outro(text)
        || transcript_is_a_whisper_blank_phrase(text)
        || trailing_outro_has_a_leading_digit(&normalised_transcript_words(text))
}

fn trailing_outro_has_a_leading_digit(words: &str) -> bool {
    let mut parts = words.split_ascii_whitespace();
    let Some(first) = parts.next() else {
        return false;
    };
    if first.len() != 1 || !first.chars().all(|character| character.is_ascii_digit()) {
        return false;
    }
    let rest: String = parts.collect::<Vec<_>>().join(" ");
    words_are_only_whisper_outro_phrases(&rest)
}

pub fn live_preview_only_adds_a_whisper_outro(previous: &str, next: &str) -> bool {
    let previous_words = normalised_transcript_words(previous);
    let next_words = normalised_transcript_words(next);
    if previous_words.is_empty() || !next_words.starts_with(&previous_words) {
        return false;
    }
    let extra = next_words
        .strip_prefix(&previous_words)
        .map(str::trim)
        .unwrap_or("");
    !extra.is_empty() && transcript_is_a_trailing_whisper_outro(extra)
}

fn without_trailing_youtube_caption_credits(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    const MARKERS: &[&str] = &[
        "subtitles by",
        "thanks for watching",
        "thank you for watching",
        "please subscribe",
        "like and subscribe",
    ];
    let mut cut_at = None;
    for marker in MARKERS {
        if let Some(index) = lower.find(marker) {
            cut_at = Some(cut_at.map_or(index, |current: usize| current.min(index)));
        }
    }
    let Some(index) = cut_at else {
        return text.to_string();
    };
    if index == 0 {
        return text.to_string();
    }
    text[..index].trim_end().to_string()
}

pub fn without_trailing_whisper_outros(text: &str) -> String {
    let mut current = without_trailing_youtube_caption_credits(text.trim_end());
    loop {
        let stripped = strip_one_trailing_whisper_outro(&current)
            .or_else(|| strip_one_title_case_trailing_whisper_outro(&current));
        let Some(next) = stripped else {
            break;
        };
        if next == current {
            break;
        }
        current = next;
    }
    current
}

fn strip_one_title_case_trailing_whisper_outro(text: &str) -> Option<String> {
    let trimmed = text.trim_end_matches(|character: char| {
        matches!(character, '.' | '!' | '?' | ',' | ';' | ':') || character.is_whitespace()
    });
    if trimmed.is_empty() {
        return None;
    }
    let lower = normalised_transcript_words(trimmed);
    let phrase = WHISPER_OUTRO_PHRASES.iter().copied().find(|candidate| {
        !outro_needs_a_sentence_boundary_to_strip(candidate)
            && (lower == *candidate
                || lower
                    .strip_suffix(candidate)
                    .is_some_and(|rest| rest.is_empty() || rest.ends_with(' ')))
    })?;
    if lower == phrase {
        return None;
    }
    let span = trailing_source_matching_normalised_phrase(trimmed, phrase)?;
    if !span_starts_in_title_case(span) {
        return None;
    }
    let head = trimmed[..trimmed.len() - span.len()]
        .trim_end_matches(|character: char| character == ',' || character.is_whitespace());
    if head.is_empty() {
        return None;
    }
    Some(head.to_string())
}

fn outro_needs_a_sentence_boundary_to_strip(phrase: &str) -> bool {
    matches!(
        phrase,
        "ok" | "okay" | "cheers" | "take care" | "i am sorry" | "i m sorry" | "sorry"
    )
}

fn trailing_source_matching_normalised_phrase<'a>(text: &'a str, phrase: &str) -> Option<&'a str> {
    let phrase_word_count = phrase.split_ascii_whitespace().count();
    let mut word_count = 0usize;
    let mut span_start = text.len();
    let mut in_word = false;
    for (index, character) in text.char_indices().rev() {
        if character.is_ascii_alphanumeric() {
            span_start = index;
            in_word = true;
        } else if in_word {
            word_count += 1;
            in_word = false;
            if word_count == phrase_word_count {
                break;
            }
        }
    }
    if in_word {
        word_count += 1;
    }
    if word_count != phrase_word_count {
        return None;
    }
    let span = &text[span_start..];
    if normalised_transcript_words(span) == phrase {
        Some(span)
    } else {
        None
    }
}

fn span_starts_in_title_case(span: &str) -> bool {
    let mut letters = span.chars().filter(|character| character.is_alphabetic());
    let Some(first) = letters.next() else {
        return false;
    };
    if !first.is_uppercase() {
        return false;
    }
    let rest_are_uppercase = letters.clone().all(|character| character.is_uppercase());
    let letter_count = 1 + letters.count();
    !(letter_count > 1 && rest_are_uppercase)
}

pub fn transcript_has_punctuation_standing_in_for_a_word(text: &str) -> bool {
    text.split_whitespace().any(token_is_only_punctuation)
}

pub fn without_stray_punctuation_after_a_finished_sentence(text: &str) -> String {
    let mut tokens: Vec<&str> = text.split_whitespace().collect();
    let mut stray_count = 0;
    while tokens.len() > stray_count + 1
        && token_is_only_punctuation(tokens[tokens.len() - 1 - stray_count])
    {
        stray_count += 1;
    }
    if stray_count == 0 {
        return text.to_string();
    }
    let last_word = tokens[tokens.len() - 1 - stray_count];
    if !last_word.ends_with(['.', '?', '!']) {
        return text.to_string();
    }
    tokens.truncate(tokens.len() - stray_count);
    tokens.join(" ")
}

fn token_is_only_punctuation(token: &str) -> bool {
    token
        .chars()
        .all(|character| matches!(character, '.' | ',' | '?' | '!' | ';' | ':'))
}

pub fn transcript_is_a_whisper_blank_phrase(text: &str) -> bool {
    let normalised = normalised_transcript_words(text);
    if normalised.is_empty() {
        return text.trim().is_empty();
    }
    matches!(
        normalised.as_str(),
        "thanks for watching"
            | "thank you for watching"
            | "thanks for watching please subscribe"
            | "thank you for watching please subscribe"
            | "please subscribe"
            | "like and subscribe"
            | "thanks for listening"
            | "thank you for listening"
            | "the end"
            | "music"
            | "applause"
            | "silence"
            | "subtitle"
            | "subtitles"
    ) || normalised.starts_with("thanks for watching")
        || normalised.starts_with("thank you for watching")
        || normalised.starts_with("subtitles by")
}

fn normalised_transcript_words(text: &str) -> String {
    let mut words = Vec::new();
    let mut current = String::new();
    for character in text.chars() {
        if character.is_ascii_alphanumeric() {
            current.push(character.to_ascii_lowercase());
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words.join(" ")
}

pub fn without_whisper_silence_ellipses(text: &str) -> String {
    let mut current = text.replace('…', "...");
    while current.contains("...") {
        current = current.replace("...", " ");
    }
    current.split_whitespace().collect::<Vec<_>>().join(" ")
}

const MOST_WORDS_WHISPER_INVENTS_BEFORE_THE_SPEECH: usize = 3;
const LIVE_WORDS_USED_TO_FIND_WHERE_THE_SPEECH_STARTS: usize = 3;

fn word_without_case_or_punctuation(word: &str) -> String {
    word.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn without_words_whisper_invented_before_the_live_text(beam: &str, heard: &str) -> String {
    let live_opening: Vec<String> = heard
        .split_whitespace()
        .map(word_without_case_or_punctuation)
        .filter(|word| !word.is_empty())
        .take(LIVE_WORDS_USED_TO_FIND_WHERE_THE_SPEECH_STARTS)
        .collect();
    let beam_words: Vec<&str> = beam.split_whitespace().collect();
    if live_opening.is_empty() {
        return beam_words.join(" ");
    }
    let speech_starts_at = (0..=MOST_WORDS_WHISPER_INVENTS_BEFORE_THE_SPEECH).find(|&start| {
        beam_words.len() >= start + live_opening.len()
            && beam_words[start..start + live_opening.len()]
                .iter()
                .map(|word| word_without_case_or_punctuation(word))
                .eq(live_opening.iter().cloned())
    });
    beam_words[speech_starts_at.unwrap_or(0)..].join(" ")
}

pub fn without_leading_whisper_punctuation(text: &str) -> String {
    let mut remaining = text.trim_start();
    while let Some(first) = remaining.chars().next() {
        let starts_a_decimal = first == '.'
            && remaining[1..]
                .chars()
                .next()
                .is_some_and(|next| next.is_ascii_digit());
        if starts_a_decimal || !matches!(first, '.' | ',' | ';' | ':' | '!' | '?') {
            break;
        }
        remaining = remaining[first.len_utf8()..].trim_start();
    }
    remaining.to_string()
}

pub fn transcript_ready_for_the_clipboard(
    raw_transcript: &str,
    corrections: &[Correction],
    prefers_british_spelling: bool,
) -> Option<String> {
    let trimmed_source = raw_transcript.trim();
    let regional = if prefers_british_spelling {
        apply_uk_spellings(trimmed_source)
    } else {
        trimmed_source.to_string()
    };
    let corrected = apply_corrections(&regional, corrections);
    let without_hallucinations = without_trailing_whisper_outros(corrected.trim());
    let spoken = without_leading_whisper_punctuation(&without_whisper_silence_ellipses(
        without_hallucinations.trim(),
    ));
    if spoken.is_empty() || transcript_is_a_whisper_blank_phrase(&spoken) {
        return None;
    }
    Some(spoken.to_string())
}

#[cfg(test)]
mod tests {
    use super::{
        final_pass_only_extends_the_spoken_words, final_pass_threw_away_the_spoken_words,
        live_preview_only_adds_a_whisper_outro, normalised_transcript_words,
        transcript_has_punctuation_standing_in_for_a_word, transcript_is_a_whisper_blank_phrase,
        transcript_is_only_a_whisper_outro, transcript_ready_for_the_clipboard,
        without_leading_whisper_punctuation, without_stray_punctuation_after_a_finished_sentence,
        without_trailing_whisper_outros, without_whisper_silence_ellipses,
        without_words_whisper_invented_before_the_live_text,
    };
    use crate::config::Correction;

    fn rustle_correction() -> Vec<Correction> {
        vec![Correction {
            spoken: "russell".to_string(),
            written: "Rustle".to_string(),
        }]
    }

    #[test]
    fn a_word_beam_invented_before_the_live_text_is_dropped() {
        assert_eq!(
            without_words_whisper_invented_before_the_live_text(
                "Woo! I'm still getting odd words popped in that I didn't say.",
                "I'm still getting odd words"
            ),
            "I'm still getting odd words popped in that I didn't say."
        );
        assert_eq!(
            without_words_whisper_invented_before_the_live_text(
                "💀 Find the session that did this.",
                "Find the session"
            ),
            "Find the session that did this."
        );
    }

    #[test]
    fn beam_text_past_a_stalled_live_preview_is_kept() {
        assert_eq!(
            without_words_whisper_invented_before_the_live_text(
                "energy. Dev 2 staging is a restoration. But then I ran the import.",
                "Dev 2 staging is a restoration. But then I"
            ),
            "Dev 2 staging is a restoration. But then I ran the import."
        );
    }

    #[test]
    fn beam_text_is_kept_whole_when_it_already_starts_with_the_live_text_or_nothing_matches() {
        assert_eq!(
            without_words_whisper_invented_before_the_live_text(
                "I want to volunteer.",
                "I want to ."
            ),
            "I want to volunteer."
        );
        assert_eq!(
            without_words_whisper_invented_before_the_live_text("Volunteer.", ""),
            "Volunteer."
        );
        assert_eq!(
            without_words_whisper_invented_before_the_live_text(
                "Something else entirely.",
                "No overlap here"
            ),
            "Something else entirely."
        );
    }

    #[test]
    fn clipboard_pass_applies_corrections() {
        assert_eq!(
            transcript_ready_for_the_clipboard("russell works well.", &rustle_correction(), false),
            Some("Rustle works well.".to_string())
        );
    }

    #[test]
    fn clipboard_pass_applies_british_spelling_only_when_asked() {
        assert_eq!(
            transcript_ready_for_the_clipboard("Please summarize this.", &[], true),
            Some("Please summarise this.".to_string())
        );
        assert_eq!(
            transcript_ready_for_the_clipboard("Please summarize this.", &[], false),
            Some("Please summarize this.".to_string())
        );
    }

    #[test]
    fn clipboard_pass_speaks_punctuation() {
        assert_eq!(
            transcript_ready_for_the_clipboard("left bracket 87 right bracket", &[], false),
            Some("(87)".to_string())
        );
    }

    #[test]
    fn clipboard_pass_drops_whisper_hallucinations() {
        assert_eq!(
            transcript_ready_for_the_clipboard("Thanks for watching!", &[], false),
            None
        );
        assert_eq!(transcript_ready_for_the_clipboard("   ", &[], false), None);
    }

    #[test]
    fn clipboard_pass_strips_a_trailing_thank_you() {
        assert_eq!(
            transcript_ready_for_the_clipboard("Book the walk for Tuesday. Thank you.", &[], false),
            Some("Book the walk for Tuesday.".to_string())
        );
        assert_eq!(
            transcript_ready_for_the_clipboard(
                "putting this on the end Subtitles by the Amara.org community",
                &[],
                false
            ),
            Some("putting this on the end".to_string())
        );
    }

    #[test]
    fn youtube_credit_lines_are_blank_phrases() {
        assert!(transcript_is_a_whisper_blank_phrase("Thanks for watching!"));
        assert!(transcript_is_a_whisper_blank_phrase("Please subscribe"));
        assert!(transcript_is_a_whisper_blank_phrase(""));
        assert!(transcript_is_a_whisper_blank_phrase("   "));
        assert!(!transcript_is_a_whisper_blank_phrase("Thank you."));
        assert!(!transcript_is_a_whisper_blank_phrase("thanks"));
        assert!(!transcript_is_a_whisper_blank_phrase(
            "hold the function key"
        ));
        assert!(!transcript_is_a_whisper_blank_phrase("(, )."));
        assert!(!transcript_is_a_whisper_blank_phrase("?"));
    }

    #[test]
    fn normalised_transcript_drops_punctuation() {
        assert_eq!(normalised_transcript_words("Thank you."), "thank you");
    }

    #[test]
    fn a_trailing_thank_you_sentence_is_stripped_without_live_speech() {
        assert_eq!(
            without_trailing_whisper_outros("See what I mean about the thank you ?. Thank you."),
            "See what I mean about the thank you ?"
        );
        assert_eq!(
            without_trailing_whisper_outros("Hello. Thank you."),
            "Hello."
        );
        assert_eq!(
            without_trailing_whisper_outros("Please send the invoice, thank you"),
            "Please send the invoice, thank you"
        );
        assert_eq!(without_trailing_whisper_outros("Thank you."), "Thank you.");
        assert_eq!(without_trailing_whisper_outros("I'm sorry."), "I'm sorry.");
        assert_eq!(
            without_trailing_whisper_outros("That's all. Thanks for watching."),
            "That's all."
        );
        assert_eq!(
            without_trailing_whisper_outros(
                "Rustle has gone slowly. Subtitles by the Amara.org community"
            ),
            "Rustle has gone slowly."
        );
        assert_eq!(
            without_trailing_whisper_outros(
                "putting this on the end Subtitles by the Amara.org community"
            ),
            "putting this on the end"
        );
        assert_eq!(
            without_trailing_whisper_outros("Do it like the other one. Bye."),
            "Do it like the other one."
        );
        assert_eq!(
            without_trailing_whisper_outros("Book the walk. See you next week."),
            "Book the walk."
        );
        assert_eq!(
            without_trailing_whisper_outros("Book the walk. See ya."),
            "Book the walk."
        );
        assert_eq!(
            without_trailing_whisper_outros("Book the walk. See ya later."),
            "Book the walk."
        );
        assert_eq!(
            without_trailing_whisper_outros("See what happens. OK."),
            "See what happens."
        );
        assert_eq!(
            without_trailing_whisper_outros("See what happens. Okay."),
            "See what happens."
        );
        assert_eq!(
            without_trailing_whisper_outros(
                "Not sure what he means about Sarah, she should be available. I'm sorry. I'm sorry. I'm sorry. I'm sorry. I'm sorry. Thank you."
            ),
            "Not sure what he means about Sarah, she should be available."
        );
        assert_eq!(
            without_trailing_whisper_outros(
                "She should be available. I'm sorry I'm sorry Thank you."
            ),
            "She should be available."
        );
        assert_eq!(
            without_trailing_whisper_outros(
                "I've just generated a draft, but for some reason it's showing Thank you"
            ),
            "I've just generated a draft, but for some reason it's showing"
        );
        assert_eq!(
            without_trailing_whisper_outros("The invite will be Thank you."),
            "The invite will be"
        );
        assert_eq!(
            without_trailing_whisper_outros("we shouldn't be able to see C. Thank you."),
            "we shouldn't be able to see C."
        );
        assert_eq!(
            without_trailing_whisper_outros("based on that. Thank you. 1 Thank you"),
            "based on that."
        );
        assert_eq!(
            without_trailing_whisper_outros("Perfect, thank you. Can you commit this?"),
            "Perfect, thank you. Can you commit this?"
        );
        assert_eq!(
            without_trailing_whisper_outros("Sounds fantastic, thank you"),
            "Sounds fantastic, thank you"
        );
        assert_eq!(without_trailing_whisper_outros("That's OK"), "That's OK");
        assert_eq!(
            without_trailing_whisper_outros("Tell him I'm sorry"),
            "Tell him I'm sorry"
        );
    }

    #[test]
    fn a_lone_thank_you_is_kept_as_spoken_words() {
        assert!(transcript_is_only_a_whisper_outro("Thank you."));
        assert!(transcript_is_only_a_whisper_outro("Thanks!"));
        assert!(transcript_is_only_a_whisper_outro("Thank you so much"));
        assert!(!transcript_is_a_whisper_blank_phrase("Thank you."));
        assert!(!transcript_is_a_whisper_blank_phrase("Thanks"));
        assert!(!transcript_is_a_whisper_blank_phrase("Bye."));
        assert!(transcript_is_only_a_whisper_outro("Goodbye"));
        assert!(transcript_is_only_a_whisper_outro("See you next week"));
        assert!(transcript_is_only_a_whisper_outro("See ya"));
        assert!(transcript_is_only_a_whisper_outro("See ya later."));
        assert!(!transcript_is_only_a_whisper_outro(
            "Please send the invoice, thank you"
        ));
        assert!(!transcript_is_a_whisper_blank_phrase(
            "Please send the invoice, thank you"
        ));
        assert_eq!(
            transcript_ready_for_the_clipboard("Thank you.", &[], false),
            Some("Thank you.".to_string())
        );
    }

    #[test]
    fn final_pass_must_not_delete_a_trailing_thank_you() {
        assert!(final_pass_threw_away_the_spoken_words(
            "Please send the invoice, thank you",
            "Please send the invoice"
        ));
        assert!(final_pass_threw_away_the_spoken_words(
            "Please send the invoice, thank you",
            "Thank you."
        ));
        assert!(!final_pass_threw_away_the_spoken_words(
            "Please send the invoice",
            "Please send the invoice, thank you"
        ));
        assert!(!final_pass_threw_away_the_spoken_words("", "Thank you."));
    }

    #[test]
    fn live_preview_does_not_append_a_silence_okay() {
        assert!(live_preview_only_adds_a_whisper_outro(
            "See what happens.",
            "See what happens. OK."
        ));
        assert!(!live_preview_only_adds_a_whisper_outro(
            "See what happens.",
            "See what happens next."
        ));
    }

    #[test]
    fn whisper_silence_ellipses_are_removed() {
        assert_eq!(
            without_whisper_silence_ellipses("And... ... ... ... Lots of ellipses get put in."),
            "And Lots of ellipses get put in."
        );
        assert_eq!(
            without_whisper_silence_ellipses("the things that…"),
            "the things that"
        );
        assert_eq!(without_whisper_silence_ellipses("... ... ..."), "");
        assert_eq!(
            without_whisper_silence_ellipses("Hello. World"),
            "Hello. World"
        );
    }

    #[test]
    fn final_pass_can_add_the_last_words_without_rewriting() {
        assert!(final_pass_only_extends_the_spoken_words(
            "Pointing towards all the least notes",
            "Pointing towards all the least notes to do with the email."
        ));
        assert!(!final_pass_only_extends_the_spoken_words(
            "Pointing towards all the least notes",
            "Please send the invoice"
        ));
    }

    #[test]
    fn a_lone_full_stop_in_place_of_a_word_is_spotted() {
        assert!(transcript_has_punctuation_standing_in_for_a_word("."));
        assert!(transcript_has_punctuation_standing_in_for_a_word(" ."));
        assert!(transcript_has_punctuation_standing_in_for_a_word(
            "which committee roles belong in the list of . ."
        ));
        assert!(transcript_has_punctuation_standing_in_for_a_word(
            ". One thing I'm not sure about"
        ));
    }

    #[test]
    fn a_stray_full_stop_after_a_finished_sentence_is_dropped() {
        assert_eq!(
            without_stray_punctuation_after_a_finished_sentence("Commit it and build it please. ."),
            "Commit it and build it please."
        );
        assert_eq!(
            without_stray_punctuation_after_a_finished_sentence("Is it working? . ."),
            "Is it working?"
        );
    }

    #[test]
    fn a_full_stop_standing_in_for_a_final_word_is_kept() {
        assert_eq!(
            without_stray_punctuation_after_a_finished_sentence(
                "which committee roles belong in the list of . ."
            ),
            "which committee roles belong in the list of . ."
        );
        assert_eq!(
            without_stray_punctuation_after_a_finished_sentence(" ."),
            " ."
        );
        assert_eq!(
            without_stray_punctuation_after_a_finished_sentence("Hello, world."),
            "Hello, world."
        );
    }

    #[test]
    fn ordinary_punctuation_and_dashes_are_left_alone() {
        assert!(!transcript_has_punctuation_standing_in_for_a_word(
            "Volunteer."
        ));
        assert!(!transcript_has_punctuation_standing_in_for_a_word(
            "Hello, world. Is it working?"
        ));
        assert!(!transcript_has_punctuation_standing_in_for_a_word(
            "Spire - Tower"
        ));
        assert!(!transcript_has_punctuation_standing_in_for_a_word(
            "Wait..."
        ));
        assert!(!transcript_has_punctuation_standing_in_for_a_word(""));
    }

    #[test]
    fn a_leading_full_stop_from_whisper_is_dropped() {
        assert_eq!(
            without_leading_whisper_punctuation(".No, you need to fix 100% of the stuff."),
            "No, you need to fix 100% of the stuff."
        );
        assert_eq!(
            without_leading_whisper_punctuation(" . , Volunteer."),
            "Volunteer."
        );
        assert_eq!(without_leading_whisper_punctuation("."), "");
    }

    #[test]
    fn leading_decimals_quotes_and_ordinary_text_are_kept() {
        assert_eq!(
            without_leading_whisper_punctuation(".5 of a mile"),
            ".5 of a mile"
        );
        assert_eq!(
            without_leading_whisper_punctuation("\"Quoted\" name."),
            "\"Quoted\" name."
        );
        assert_eq!(
            without_leading_whisper_punctuation("Hello. World."),
            "Hello. World."
        );
        assert_eq!(without_leading_whisper_punctuation("- a dash"), "- a dash");
    }
}
