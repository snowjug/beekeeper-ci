//! Cloud speech: the engine that the settings and keys pick, and what is sent and understood, with no network.

use std::cell::RefCell;

use beekeeper_core::actions::FetchError;
use beekeeper_core::apps::{AppKind, InstalledApp};
use beekeeper_core::cloud_speech::{
    CloudRequest, CloudVoice, asked_key, azure_hear, azure_hears, azure_speak, cloud_voice,
    elevenlabs_speak, escape_xml, groq_ears, groq_hear, key_address, mask, mp3_duration_ms,
    new_key, ssml, test_azure, test_elevenlabs, wav, worth_hearing_again,
};
use beekeeper_core::commands::Context;
use beekeeper_core::electron_keys;
use beekeeper_core::llm::Provider;
use beekeeper_core::settings::{defaults, patched};
use serde_json::{Value, json};

fn settings(voice: Value, ai: Value) -> Value {
    patched(&defaults(), &json!({ "voice": voice, "ai": ai })).unwrap()
}

fn azure() -> Value {
    settings(
        json!({ "ttsEngine": "azure", "sttEngine": "azure" }),
        json!({ "useAzureSpeech": true, "speechRegion": "westeurope" }),
    )
}

fn elevenlabs(model: &str) -> Value {
    settings(
        json!({ "ttsEngine": "elevenlabs", "elevenLabsVoiceId": "Abc123", "elevenLabsModel": model }),
        json!({}),
    )
}

/// A request as it was sent.
struct Sent {
    url: String,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

impl Sent {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header, _)| *header == name)
            .map(|(_, value)| value.as_str())
    }
}

/// A service that answers every request with `status` and `body`, and notes what it was sent.
fn answering<'a>(
    sent: &'a RefCell<Vec<Sent>>,
    status: u16,
    body: &'a [u8],
) -> impl Fn(&CloudRequest) -> Result<(u16, Vec<u8>), FetchError> + 'a {
    move |request: &CloudRequest| {
        sent.borrow_mut().push(Sent {
            url: request.url.clone(),
            headers: request.headers.clone(),
            body: request.body.clone(),
        });
        Ok((status, body.to_vec()))
    }
}

fn offline(_: &CloudRequest) -> Result<(u16, Vec<u8>), FetchError> {
    Err(FetchError::Network)
}

#[test]
fn a_chosen_cloud_voice_speaks_only_once_it_is_set_up() {
    let all = |_: &str| true;
    let none = |_: &str| false;
    assert_eq!(cloud_voice(&azure(), all), Some(CloudVoice::Azure));
    assert_eq!(
        cloud_voice(&elevenlabs("eleven_flash_v2_5"), all),
        Some(CloudVoice::ElevenLabs)
    );
    // Without the key, the voice of this PC, as `resolveEngines` does.
    assert_eq!(cloud_voice(&azure(), none), None);
    assert_eq!(cloud_voice(&elevenlabs("eleven_flash_v2_5"), none), None);
    let no_voice = settings(json!({ "ttsEngine": "elevenlabs" }), json!({}));
    assert_eq!(cloud_voice(&no_voice, all), None);
    let off = settings(
        json!({ "ttsEngine": "azure" }),
        json!({ "speechRegion": "westeurope" }),
    );
    assert_eq!(cloud_voice(&off, all), None);
    let no_region = settings(
        json!({ "ttsEngine": "azure" }),
        json!({ "useAzureSpeech": true }),
    );
    assert_eq!(cloud_voice(&no_region, all), None);
    // A key saved for a cloud voice never makes another engine use it.
    for engine in ["natural", "system"] {
        let mut other = azure();
        other["voice"]["ttsEngine"] = engine.into();
        other["voice"]["elevenLabsVoiceId"] = "Abc123".into();
        assert_eq!(cloud_voice(&other, all), None, "{engine}");
    }
    // Only the chosen engine's key is asked for.
    let asked = RefCell::new(Vec::new());
    cloud_voice(&elevenlabs("eleven_flash_v2_5"), |name| {
        asked.borrow_mut().push(name.to_string());
        true
    });
    assert_eq!(asked.into_inner(), ["elevenlabs"]);
}

#[test]
fn azure_hears_only_where_it_is_chosen_and_set_up() {
    assert!(azure_hears(&azure(), |name| name == "speech"));
    assert!(!azure_hears(&azure(), |name| name == "elevenlabs"));
    let whisper = settings(
        json!({}),
        json!({ "useAzureSpeech": true, "speechRegion": "westeurope" }),
    );
    assert!(!azure_hears(&whisper, |_| true));
}

#[test]
fn each_key_is_kept_for_its_own_service() {
    let settings = azure();
    assert_eq!(
        key_address("elevenlabs", &settings).as_deref(),
        Some("https://api.elevenlabs.io")
    );
    assert_eq!(
        key_address("speech", &settings).as_deref(),
        Some("https://westeurope.api.cognitive.microsoft.com")
    );
    assert_eq!(key_address("openai", &settings), None);
    // No region, or one that would make another host, keeps no key.
    for region in ["", "evil.example/", "a@b"] {
        let mut wrong = settings.clone();
        wrong["ai"]["speechRegion"] = region.into();
        assert_eq!(key_address("speech", &wrong), None, "{region}");
    }

    let input = json!({ "name": "speech", "value": "  0123456789abcdef  " });
    assert_eq!(new_key(&input), Some(("speech", "0123456789abcdef")));
    for refused in [
        json!({ "name": "speech", "value": "short" }),
        json!({ "name": "speech", "value": "0123456789\r\nx: y" }),
        json!({ "name": "openai", "value": "0123456789abcdef" }),
    ] {
        assert_eq!(new_key(&refused), None, "{refused}");
    }
    assert_eq!(
        asked_key(&json!({ "name": "elevenlabs" })),
        Some("elevenlabs")
    );
    assert_eq!(asked_key(&json!({ "name": "llm:openai" })), None);
    assert_eq!(mask("0123456789abcdef"), "••••••••cdef");
    assert_eq!(mask("abcd"), "••••");
}

#[test]
fn the_electron_apps_speech_keys_come_for_their_services() {
    let secrets = json!({ "version": 1, "entries": { "speech": "ZA==", "elevenlabs": "ZQ==" } });
    let wanted = |region: &str| {
        electron_keys::wanted(&secrets, &json!({ "ai": { "speechRegion": region } }))
            .into_iter()
            .map(|key| (key.name, key.address))
            .collect::<Vec<_>>()
    };
    let elevenlabs = (
        "elevenlabs".to_string(),
        "https://api.elevenlabs.io".to_string(),
    );
    assert_eq!(
        wanted("westeurope"),
        [
            elevenlabs.clone(),
            (
                "speech".to_string(),
                "https://westeurope.api.cognitive.microsoft.com".to_string()
            ),
        ]
    );
    assert_eq!(wanted(""), [elevenlabs]);
}

#[test]
fn elevenlabs_is_asked_as_the_electron_app_asks_it() {
    let sent = RefCell::new(Vec::new());
    let service = answering(&sent, 200, b"ID3 sound");
    let audio = elevenlabs_speak(
        &service,
        &elevenlabs("eleven_flash_v2_5"),
        "xi-key",
        "Hi there",
        "en",
    );
    assert_eq!(audio.as_deref(), Ok(&b"ID3 sound"[..]));
    elevenlabs_speak(
        &service,
        &elevenlabs("eleven_multilingual_v2"),
        "xi-key",
        "नमस्ते",
        "hi",
    )
    .unwrap();
    let sent = sent.take();
    assert_eq!(
        sent[0].url,
        "https://api.elevenlabs.io/v1/text-to-speech/Abc123?output_format=mp3_44100_64"
    );
    assert_eq!(sent[0].header("xi-api-key"), Some("xi-key"));
    assert_eq!(sent[0].header("accept"), Some("audio/mpeg"));
    let body: Value = serde_json::from_slice(&sent[0].body).unwrap();
    assert_eq!(
        body,
        json!({ "text": "Hi there", "model_id": "eleven_flash_v2_5", "language_code": "en" })
    );
    let body: Value = serde_json::from_slice(&sent[1].body).unwrap();
    assert_eq!(
        body,
        json!({ "text": "नमस्ते", "model_id": "eleven_multilingual_v2" })
    );
    assert_eq!(mp3_duration_ms(16_000), 2000);
}

#[test]
fn what_elevenlabs_refuses_is_said_in_the_electron_apps_words() {
    let settings = elevenlabs("eleven_flash_v2_5");
    for (status, words) in [
        (422, "did not accept the request"),
        (401, "rejected the API key"),
        (404, "could not find that voice ID"),
        (429, "quota or rate limit"),
        (503, "having problems"),
        (418, "HTTP 418"),
        // A redirect is not followed.
        (302, "could not reach ElevenLabs"),
    ] {
        let sent = RefCell::new(Vec::new());
        let why = elevenlabs_speak(&answering(&sent, status, b""), &settings, "k", "Hi", "en")
            .unwrap_err();
        assert!(why.contains(words), "{status}: {why}");
    }
    let sent = RefCell::new(Vec::new());
    let empty = elevenlabs_speak(&answering(&sent, 200, b""), &settings, "k", "Hi", "en");
    assert_eq!(empty, Err("ElevenLabs returned no audio.".to_string()));
    let gone = elevenlabs_speak(&offline, &settings, "k", "Hi", "en").unwrap_err();
    assert!(gone.contains("could not reach ElevenLabs"), "{gone}");
}

#[test]
fn ssml_is_escaped_as_the_electron_app_escapes_it() {
    assert_eq!(
        escape_xml(r#"a<b>&"c"'d'"#),
        "a&lt;b&gt;&amp;&quot;c&quot;&apos;d&apos;"
    );
    assert_eq!(escape_xml("a\u{1}b\nc"), "ab\nc");
    let said = ssml("Tom & <Jerry>", "en-US-AriaNeural", 1.25);
    assert!(
        said.contains(r#"<voice name="en-US-AriaNeural">"#),
        "{said}"
    );
    assert!(said.contains(r#"rate="+25%""#), "{said}");
    assert!(said.contains("Tom &amp; &lt;Jerry&gt;"), "{said}");
    assert!(ssml("x", "v", 0.5).contains(r#"rate="-50%""#));
    assert!(ssml("x", "v", 9.0).contains(r#"rate="+100%""#));
    assert!(ssml("x", "v", 0.7).contains(r#"rate="-30%""#));
    assert!(ssml("x", "v", 1.0).contains(r#"rate="+0%""#));
    assert!(!ssml("x", "\"><script>", 1.0).contains("<script>"));
}

#[test]
fn azure_says_a_reply_as_samples() {
    let pcm: Vec<u8> = [0i16, 16_384, -32_768]
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect();
    let sent = RefCell::new(Vec::new());
    let mut settings = azure();
    settings["voice"]["azureVoice"] = "en-GB-SoniaNeural".into();
    let samples = azure_speak(&answering(&sent, 200, &pcm), &settings, "az-key", "Hi").unwrap();
    assert_eq!(samples, [0.0, 0.5, -1.0]);
    let sent = sent.take();
    assert_eq!(
        sent[0].url,
        "https://westeurope.tts.speech.microsoft.com/cognitiveservices/v1"
    );
    assert_eq!(sent[0].header("ocp-apim-subscription-key"), Some("az-key"));
    assert_eq!(
        sent[0].header("x-microsoft-outputformat"),
        Some("raw-24khz-16bit-mono-pcm")
    );
    let body = String::from_utf8(sent[0].body.clone()).unwrap();
    assert!(body.contains("en-GB-SoniaNeural"), "{body}");
    assert!(azure_speak(&offline, &settings, "k", "Hi").is_err());
}

#[test]
fn groqs_whisper_hears_the_recording_with_his_key_at_groqs_address_alone() {
    let groq = Provider {
        id: "groq".into(),
        base_url: "https://api.groq.com/openai/v1".into(),
        model: "qwen/qwen3.8-27b".into(),
        key: Some("gsk".into()),
        local: false,
    };
    let other = Provider {
        base_url: "https://api.example.com/v1".into(),
        ..groq.clone()
    };
    assert_eq!(groq_ears(&[other.clone(), groq.clone()]), Some(&groq));
    assert_eq!(groq_ears(&[other]), None);
    assert_eq!(
        groq_ears(&[Provider {
            key: None,
            ..groq.clone()
        }]),
        None
    );

    let recording = [0.0, 0.5];
    let sent = RefCell::new(Vec::new());
    let heard = groq_hear(
        &answering(&sent, 200, br#"{"text":" Search for Taj Mahal. "}"#),
        &groq,
        &recording,
        "auto",
    );
    assert_eq!(heard.as_deref(), Ok("Search for Taj Mahal."));
    let sent = sent.take();
    assert_eq!(
        sent[0].url,
        "https://api.groq.com/openai/v1/audio/transcriptions"
    );
    assert_eq!(sent[0].header("authorization"), Some("Bearer gsk"));
    let boundary = sent[0]
        .header("content-type")
        .and_then(|kind| kind.strip_prefix("multipart/form-data; boundary="))
        .unwrap();
    let body = String::from_utf8_lossy(&sent[0].body).into_owned();
    assert!(body.contains("name=\"model\"\r\n\r\nwhisper-large-v3-turbo\r\n"));
    assert!(!body.contains("name=\"language\""), "told by Whisper");
    assert!(body.ends_with(&format!("\r\n--{boundary}--\r\n")));
    let file = wav(&recording);
    assert!(sent[0].body.windows(file.len()).any(|part| part == file));
    let refused = groq_hear(
        &answering(&RefCell::new(Vec::new()), 429, b""),
        &groq,
        &recording,
        "hi",
    );
    assert!(refused.unwrap_err().contains("429"));
}

#[test]
fn only_words_of_his_own_are_worth_hearing_again() {
    let context = Context {
        now: 0,
        zone: &chrono::Utc,
        heard: true,
        turns: &[],
    };
    let apps = [InstalledApp::new(
        "Notepad",
        AppKind::Builtin,
        "notepad.exe",
    )];
    let again = |words: &str| worth_hearing_again(words, &context, &apps);
    for fixed in [
        "volume up",
        "what time is it",
        "open notepad",
        "open youtube",
        "take a screenshot",
    ] {
        assert!(!again(fixed), "{fixed}");
    }
    for own in [
        "search for dashboard",
        "play arijit singh on youtube",
        "open tashmahal",
        "what's the weather in Kochi",
        "what is up",
    ] {
        assert!(again(own), "{own}");
    }
}

#[test]
fn what_the_local_recogniser_made_of_indian_accents_is_all_heard_again() {
    // The CI's recordings of searches, names and questions in Indian voices (piper VCTK p248, p251, p376), as the
    // streaming model on this PC heard them (run a1564ad): none of it may be taken as heard.
    let context = Context {
        now: 0,
        zone: &chrono::Utc,
        heard: true,
        turns: &[],
    };
    for heard in [
        "Search for Tasmahau.",
        "Search for the Tartemahail.",
        "Search for a Vera At Coli",
        "Search for Aragits in Psalm.",
        "Search for prayer and I near me.",
        "Search for Chandra M.",
        "Search for Narander movie",
        "Play Erigic thing on YouTube.",
        "What is the capital of Carolin?",
        "Search for cheap place to go",
        "Search for Tashmahal",
        "search for the codely",
        "Search for editing songs",
        "Search for a bio near near me",
        "Search for Chandrain",
        "Search for now Andro Mode.",
        "Player J on YouTube videos",
        "What is the capital of Kerala?",
        "Search for cheap flies to go",
        "Search for VirEx colony",
        "Search for arrow hittings songs.",
        "Search for a brainium me",
        "Search for children",
        "Search for narrander mode.",
        "Play our registen on YouTube.",
        "What is the capital of Kara?",
    ] {
        assert!(worth_hearing_again(heard, &context, &[]), "{heard}");
    }
}

#[test]
fn azure_hears_a_wav_and_gives_its_words() {
    let recording = [0.0, 0.5, -1.0, 2.0];
    let file = wav(&recording);
    assert_eq!(&file[..4], b"RIFF");
    assert_eq!(u32::from_le_bytes(file[4..8].try_into().unwrap()), 44);
    assert_eq!(&file[8..16], b"WAVEfmt ");
    assert_eq!(u32::from_le_bytes(file[24..28].try_into().unwrap()), 16_000);
    assert_eq!(&file[36..40], b"data");
    let samples: Vec<i16> = file[44..]
        .chunks(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    assert_eq!(samples, [0, 16_383, -32_768, 32_767]);

    let hear = |status: u16, body: &str| {
        let sent = RefCell::new(Vec::new());
        let heard = azure_hear(
            &answering(&sent, status, body.as_bytes()),
            &azure(),
            "az-key",
            &recording,
        );
        (heard, sent.take())
    };
    let (heard, sent) = hear(
        200,
        r#"{"RecognitionStatus":"Success","DisplayText":"Open YouTube."}"#,
    );
    assert_eq!(heard.as_deref(), Ok("Open YouTube."));
    assert_eq!(
        sent[0].url,
        "https://westeurope.stt.speech.microsoft.com/speech/recognition/conversation/cognitiveservices/v1\
         ?language=en-US&format=simple"
    );
    assert_eq!(sent[0].header("ocp-apim-subscription-key"), Some("az-key"));
    assert_eq!(
        sent[0].header("content-type"),
        Some("audio/wav; codecs=audio/pcm; samplerate=16000")
    );
    assert_eq!(sent[0].body, file);
    for quiet in ["NoMatch", "InitialSilenceTimeout", "BabbleTimeout"] {
        let body = format!(r#"{{"RecognitionStatus":"{quiet}"}}"#);
        assert_eq!(hear(200, &body).0.as_deref(), Ok(""), "{quiet}");
    }
    assert!(hear(200, r#"{"RecognitionStatus":"Error"}"#).0.is_err());
    assert!(hear(200, "not json").0.is_err());
    let refused = hear(401, "").0.unwrap_err();
    assert_eq!(
        refused,
        "Azure rejected the Speech key. Check the key and region."
    );
    assert!(hear(500, "").0.unwrap_err().contains("HTTP 500"));
}

#[test]
fn the_connection_tests_answer_in_the_electron_apps_words() {
    let sent = RefCell::new(Vec::new());
    let token = answering(&sent, 200, b"token");
    assert_eq!(
        test_azure(&token, &azure(), Some("k")),
        Ok("Connected to Azure Speech in \"westeurope\".".to_string())
    );
    assert_eq!(
        test_azure(&token, &azure(), None),
        Err("Enter the Speech region and key first.".to_string())
    );
    let mut wrong = azure();
    wrong["ai"]["speechRegion"] = "west.europe".into();
    assert!(
        test_azure(&token, &wrong, Some("k"))
            .unwrap_err()
            .contains("looks invalid")
    );
    let urls: Vec<String> = sent.take().into_iter().map(|s| s.url).collect();
    assert_eq!(
        urls,
        ["https://westeurope.api.cognitive.microsoft.com/sdk/token/issueToken"]
    );
    let sent = RefCell::new(Vec::new());
    assert_eq!(
        test_azure(&answering(&sent, 200, b" "), &azure(), Some("k")),
        Err("Azure Speech returned an empty token.".to_string())
    );
    assert!(
        test_azure(&offline, &azure(), Some("k"))
            .unwrap_err()
            .contains("could not reach Azure Speech")
    );

    let settings = elevenlabs("eleven_flash_v2_5");
    let sent = RefCell::new(Vec::new());
    let sound = answering(&sent, 200, b"ID3");
    assert_eq!(
        test_elevenlabs(&sound, &settings, Some("k")),
        Ok("Connected to ElevenLabs. The voice works.".to_string())
    );
    assert_eq!(
        test_elevenlabs(&sound, &settings, None),
        Err("Enter your ElevenLabs API key first.".to_string())
    );
    let no_voice = self::settings(json!({}), json!({}));
    assert!(
        test_elevenlabs(&sound, &no_voice, Some("k"))
            .unwrap_err()
            .contains("Paste a voice ID")
    );
}
