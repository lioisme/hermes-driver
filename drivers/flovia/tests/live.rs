//! Live Flovia checks. Ignored by default: they need `FLOVIA_KEY` and real quota.
//!
//! ```bash
//! FLOVIA_KEY='flv_...' cargo test -p hermes-driver-flovia --test live -- --ignored --nocapture
//! FLOVIA_KEY='flv_...' FLOVIA_RUN_LIVE_GEN=1 \
//!   cargo test -p hermes-driver-flovia --test live live_generate_minimax -- --ignored --nocapture
//! ```
use hermes_core_drivers::wire::{
    ImagesGenerationRequest, PhysicalModel, SpeechRequest, UnifiedRequest, VideoCreateRequest,
};
use hermes_core_drivers::{
    registrations, ChannelCredential, Driver, DriverError, OutboundPolicy, Protocol,
};
use hermes_driver_flovia as _;
use serde_json::json;

fn credential() -> ChannelCredential {
    ChannelCredential {
        base_url: "https://api.flovia.dev/mcp".into(),
        api_key: std::env::var("FLOVIA_KEY")
            .expect("set FLOVIA_KEY; live test is ignored by default"),
        user_agent: String::new(),
        vendor_config: json!({}),
        signing: None,
        envelope: None,
        response_envelope: None,
        proxy_url: None,
    }
}

fn driver() -> std::sync::Arc<dyn Driver> {
    let reg = registrations()
        .find(|r| r.manifest.name == "flovia")
        .expect("flovia registration must be linked");
    (reg.build)(reqwest::Client::new())
}

#[tokio::test]
#[ignore = "live Flovia credential validation; set FLOVIA_KEY"]
async fn live_validate_and_list_models() {
    let credential = credential();
    let policy = OutboundPolicy::default();
    let driver = driver();

    driver
        .validate(&credential, &policy)
        .await
        .expect("Flovia key must validate");
    let models = driver
        .list_models(&credential, &policy)
        .await
        .expect("Flovia model list");
    assert!(
        models
            .iter()
            .any(|model| model.name == "MiniMax-M3.1-Flash"),
        "expected MiniMax-M3.1-Flash in {models:?}"
    );
    for expected in [
        "fal-ai/flux/schnell",
        "minimax-h3-image",
        "minimax-h3-video",
    ] {
        assert!(
            models.iter().any(|model| model.name == expected),
            "expected media model {expected} in {models:?}"
        );
    }
    for model in models {
        println!("{} {}", model.name, model.display_name.unwrap_or_default());
    }
}

#[tokio::test]
#[ignore = "live Flovia generation; set FLOVIA_KEY and FLOVIA_RUN_LIVE_GEN=1"]
async fn live_generate_minimax() {
    if std::env::var("FLOVIA_RUN_LIVE_GEN").ok().as_deref() != Some("1") {
        return;
    }
    let credential = credential();
    let policy = OutboundPolicy::default();
    let driver = driver();

    let request = UnifiedRequest {
        model: "MiniMax-M3.1-Flash".into(),
        messages: vec![serde_json::from_value(
            json!({"role": "user", "content": "Reply with exactly: OK"}),
        )
        .expect("message")],
        max_tokens: Some(16),
        ..Default::default()
    };
    let physical = PhysicalModel {
        id: 1,
        vendor_name: "flovia".into(),
        name: "MiniMax-M3.1-Flash".into(),
        config: json!({}),
    };
    let response = driver
        .invoke(
            &credential,
            &physical,
            &request,
            Protocol::OpenAiCompletions,
            &policy,
        )
        .await
        .expect("Flovia generation");
    assert!(!response.content.is_empty());
    assert!(response.completion_tokens > 0);
    println!("content={:?}", response.content);
    println!(
        "usage={}/{}",
        response.prompt_tokens, response.completion_tokens
    );
}
#[tokio::test]
#[ignore = "live Flovia reasoning budget; set FLOVIA_KEY and FLOVIA_RUN_LIVE_GEN=1"]
async fn live_reasoning_budget_minimax() {
    if std::env::var("FLOVIA_RUN_LIVE_GEN").ok().as_deref() != Some("1") {
        return;
    }
    let credential = credential();
    let policy = OutboundPolicy::default();
    let driver = driver();

    let request = UnifiedRequest {
        model: "MiniMax-M3.1-Flash".into(),
        messages: vec![serde_json::from_value(
            json!({"role": "user", "content": "Think briefly, then reply with exactly: OK"}),
        )
        .expect("message")],
        max_tokens: Some(64),
        reasoning_budget_tokens: Some(2048),
        ..Default::default()
    };
    let physical = PhysicalModel {
        id: 1,
        vendor_name: "flovia".into(),
        name: "MiniMax-M3.1-Flash".into(),
        config: json!({}),
    };
    let response = driver
        .invoke(
            &credential,
            &physical,
            &request,
            Protocol::OpenAiCompletions,
            &policy,
        )
        .await
        .expect("Flovia reasoning-budget generation");
    assert!(!response.content.is_empty());
    println!(
        "content={:?} reasoning_tokens={}",
        response.content, response.reasoning_tokens
    );
}

#[tokio::test]
#[ignore = "live Flovia fal image generation; set FLOVIA_KEY and FLOVIA_RUN_LIVE_GEN=1"]
async fn live_generate_fal_image() {
    if std::env::var("FLOVIA_RUN_LIVE_GEN").ok().as_deref() != Some("1") {
        return;
    }
    let credential = credential();
    let policy = OutboundPolicy::default();
    let driver = driver();
    let request: ImagesGenerationRequest = serde_json::from_value(json!({
        "model": "fal-ai/flux/schnell",
        "prompt": "a single red cube on a white background",
        "n": 1,
        "size": "1024x1024",
        "response_format": "url",
    }))
    .expect("images request");
    let physical = PhysicalModel {
        id: 2,
        vendor_name: "flovia".into(),
        name: "fal-ai/flux/schnell".into(),
        config: json!({}),
    };
    let response = driver
        .generate_images(
            &credential,
            &physical,
            &request,
            Protocol::OpenAiCompletions,
            &policy,
        )
        .await
        .expect("Flovia fal image");
    let data = response
        .envelope
        .get("data")
        .and_then(|value| value.as_array())
        .expect("images data array");
    assert!(!data.is_empty());
    println!("images={}", data.len());
}

#[tokio::test]
#[ignore = "live Flovia speech consent gate; set FLOVIA_KEY and FLOVIA_RUN_LIVE_GEN=1"]
async fn live_speech_consent_gate() {
    if std::env::var("FLOVIA_RUN_LIVE_GEN").ok().as_deref() != Some("1") {
        return;
    }
    let credential = credential();
    let policy = OutboundPolicy::default();
    let driver = driver();
    let request: SpeechRequest = serde_json::from_value(json!({
        "model": "speech-2.8-turbo",
        "input": "Hello",
        "voice": "English_CalmWoman",
        "response_format": "mp3",
    }))
    .expect("speech request");
    let physical = PhysicalModel {
        id: 3,
        vendor_name: "flovia".into(),
        name: "speech-2.8-turbo".into(),
        config: json!({}),
    };
    match driver
        .generate_speech(
            &credential,
            &physical,
            &request,
            Protocol::OpenAiCompletions,
            &policy,
        )
        .await
    {
        Ok(response) => println!("consent granted; bytes={}", response.bytes.len()),
        Err(DriverError::Upstream { status, code, .. }) => {
            assert_eq!(status, 403, "expected the consent gate");
            assert_eq!(code.as_deref(), Some("consent_missing"));
        }
        Err(other) => panic!("unexpected speech error: {other}"),
    }
}

#[tokio::test]
#[ignore = "live Flovia video consent gate; set FLOVIA_KEY and FLOVIA_RUN_LIVE_GEN=1"]
async fn live_video_consent_gate() {
    if std::env::var("FLOVIA_RUN_LIVE_GEN").ok().as_deref() != Some("1") {
        return;
    }
    let credential = credential();
    let policy = OutboundPolicy::default();
    let driver = driver();
    let request: VideoCreateRequest = serde_json::from_value(json!({
        "model": "minimax-h3-video",
        "prompt": "a red cube",
        "seconds": 4,
        "size": "1280x720",
    }))
    .expect("video request");
    let physical = PhysicalModel {
        id: 4,
        vendor_name: "flovia".into(),
        name: "minimax-h3-video".into(),
        config: json!({}),
    };
    match driver
        .create_video(
            &credential,
            &physical,
            &request,
            Protocol::OpenAiCompletions,
            &policy,
        )
        .await
    {
        Ok(task) => println!(
            "consent granted; task={} status={}",
            task.id,
            task.status.as_str()
        ),
        Err(DriverError::Upstream { status, code, .. }) => {
            assert_eq!(status, 403, "expected the consent gate");
            assert_eq!(code.as_deref(), Some("consent_missing"));
        }
        Err(other) => panic!("unexpected video error: {other}"),
    }
}
