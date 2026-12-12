use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

fn vocabulary_prompt_from_config() -> String {
    let config: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            rustle_core::config::rustle_directory()
                .unwrap()
                .join("config.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut words: Vec<String> = Vec::new();
    let mut count = "British English spelling.".len();
    for correction in config["corrections"].as_array().unwrap().iter().rev() {
        let written = correction["written"].as_str().unwrap().trim().to_string();
        if written.is_empty() || words.contains(&written) || count + written.len() + 2 > 600 {
            continue;
        }
        count += written.len() + 2;
        words.push(written);
    }
    format!(
        "British English spelling. Vocabulary: {}.",
        words.join(", ")
    )
}

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&arguments[1]).unwrap();
    let untrimmed_audio = rustle_core::clip_archive::mono_samples_from_16_bit_wav(&bytes).unwrap();
    let audio = rustle_core::audio::trim_trailing_silence(
        &untrimmed_audio,
        rustle_core::audio::WHISPER_SAMPLE_RATE,
    )
    .to_vec();
    println!(
        "seconds before trim={:.2} after trim={:.2}",
        untrimmed_audio.len() as f32 / 16000.0,
        audio.len() as f32 / 16000.0
    );
    let models = rustle_core::config::rustle_directory()
        .unwrap()
        .join("models");
    let prompts = [
        ("none", String::new()),
        ("british", "British English spelling.".to_string()),
        ("vocabulary", vocabulary_prompt_from_config()),
    ];
    for model in ["ggml-small.en.bin", "ggml-medium.en.bin"] {
        let context = WhisperContext::new_with_params(
            models.join(model).to_str().unwrap(),
            WhisperContextParameters::default(),
        )
        .unwrap();
        for (label, prompt) in &prompts {
            let mut state = context.create_state().unwrap();
            let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
            params.set_language(Some("en"));
            params.set_no_context(true);
            params.set_suppress_blank(true);
            params.set_suppress_non_speech_tokens(true);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            if !prompt.is_empty() {
                params.set_initial_prompt(prompt);
            }
            state.full(params, &audio).unwrap();
            let text: String = (0..state.full_n_segments().unwrap())
                .map(|index| state.full_get_segment_text_lossy(index).unwrap())
                .collect();
            println!("{model} prompt={label}: {}", text.trim());
        }
    }
}
