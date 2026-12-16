//! Flovia media conversion: standard OpenAI Images/Speech/Videos semantics
//! over Flovia MCP tools. All provider-specific names and arguments stay here;
//! Core/Router only see the standard wire contracts.

use super::*;

const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;
const VIDEO_POLL_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MediaModality {
    Image,
    Speech,
    Video,
}

#[derive(Clone, Debug)]
pub(crate) enum MediaTarget {
    Fal {
        model: Option<String>,
    },
    MiniMaxImage,
    RunwayImage,
    MiniMaxSpeech {
        model: Option<String>,
        voice: Option<String>,
    },
    ElevenLabs {
        model: Option<String>,
        voice: Option<String>,
        notice_shown: bool,
    },
    MiniMaxVideo,
    RunwayVideo,
}

fn config_str<'a>(model: &'a PhysicalModel, key: &str) -> Option<&'a str> {
    model.config.get(key).and_then(Value::as_str)
}

fn config_bool(model: &PhysicalModel, key: &str) -> bool {
    model
        .config
        .get(key)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Resolve a Flovia media tool from (in priority order):
/// 1. `PhysicalModel.config.flovia_tool` (+ `flovia_model` / `flovia_voice`);
/// 2. `flovia:<tool>[:<model>]` namespace in `PhysicalModel.name`;
/// 3. native upstream model name patterns.
///
/// The driver does not hardcode a closed model catalog: the upstream model is
/// either configured, taken from the physical-model anchor, or discovered from
/// the tool schema by the caller.
pub(crate) fn resolve_media_target(
    physical_model: &PhysicalModel,
    modality: MediaModality,
) -> Result<MediaTarget, DriverError> {
    let configured_tool = config_str(physical_model, "flovia_tool");
    let configured_model = config_str(physical_model, "flovia_model").map(str::to_string);
    let configured_voice = config_str(physical_model, "flovia_voice").map(str::to_string);

    if let Some(tool) = configured_tool {
        return target_from_tool(
            tool,
            configured_model,
            configured_voice,
            config_bool(physical_model, "flovia_notice_shown"),
            modality,
        );
    }

    let name = physical_model.name.trim();
    if let Some(rest) = name.strip_prefix("flovia:") {
        let mut parts = rest.split(':');
        let tool = parts.next().unwrap_or_default();
        let model = parts.next().filter(|v| !v.is_empty()).map(str::to_string);
        return target_from_tool(
            tool,
            model,
            configured_voice,
            config_bool(physical_model, "flovia_notice_shown"),
            modality,
        );
    }

    match modality {
        MediaModality::Image => {
            if name.starts_with("fal-ai/") {
                return Ok(MediaTarget::Fal {
                    model: Some(name.to_string()),
                });
            }
            if name == "gen4_image" || name == "runway:gen4_image" {
                return Ok(MediaTarget::RunwayImage);
            }
            if name.eq_ignore_ascii_case("minimax-h3-image") {
                return Ok(MediaTarget::MiniMaxImage);
            }
        }
        MediaModality::Speech => {
            if name.starts_with("speech-2.8-") {
                return Ok(MediaTarget::MiniMaxSpeech {
                    model: Some(name.to_string()),
                    voice: configured_voice,
                });
            }
            if name.starts_with("eleven_") {
                return Ok(MediaTarget::ElevenLabs {
                    model: Some(name.to_string()),
                    voice: configured_voice,
                    notice_shown: config_bool(physical_model, "flovia_notice_shown"),
                });
            }
        }
        MediaModality::Video => {
            if name == "gen4.5" || name == "runway:gen4.5" {
                return Ok(MediaTarget::RunwayVideo);
            }
            if name.eq_ignore_ascii_case("minimax-h3-video") {
                return Ok(MediaTarget::MiniMaxVideo);
            }
        }
    }

    Err(DriverError::BuildRequest(format!(
        "cannot resolve a Flovia {modality:?} tool for physical model '{name}'; set config.flovia_tool (and config.flovia_model)"
    )))
}

fn target_from_tool(
    tool: &str,
    model: Option<String>,
    voice: Option<String>,
    notice_shown: bool,
    modality: MediaModality,
) -> Result<MediaTarget, DriverError> {
    match tool {
        "flovia_fal" => Ok(MediaTarget::Fal { model }),
        "flovia_minimax_image" => Ok(MediaTarget::MiniMaxImage),
        "flovia_runway" => match modality {
            MediaModality::Image => Ok(MediaTarget::RunwayImage),
            MediaModality::Video => Ok(MediaTarget::RunwayVideo),
            MediaModality::Speech => Err(DriverError::BuildRequest(
                "flovia_runway does not generate speech".into(),
            )),
        },
        "flovia_minimax_video" => Ok(MediaTarget::MiniMaxVideo),
        "flovia_minimax_speech" => Ok(MediaTarget::MiniMaxSpeech { model, voice }),
        "flovia_elevenlabs" => Ok(MediaTarget::ElevenLabs {
            model,
            voice,
            notice_shown,
        }),
        other => Err(DriverError::BuildRequest(format!(
            "unknown Flovia media tool '{other}'"
        ))),
    }
}

fn first_model_for_tool(tools: &[Value], tool: &str) -> Option<String> {
    let tool = tools.iter().find(|item| tool_name(item) == Some(tool))?;
    let schema = tool.get("inputSchema").unwrap_or(&Value::Null);
    enum_at(schema, "/properties/model/enum").into_iter().next()
}

impl FloviaDriver {
    pub(crate) async fn generate_images_impl(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        request: &ImagesGenerationRequest,
        egress: Protocol,
        policy: &OutboundPolicy,
    ) -> Result<UnifiedImagesResponse, DriverError> {
        if egress != Protocol::OpenAiCompletions {
            return Err(DriverError::Unsupported(format!(
                "flovia images serve openai-completions, not {}",
                egress.as_str()
            )));
        }
        request
            .validate()
            .map_err(|error| DriverError::BuildRequest(error.message))?;

        if let Some(quality) = request.quality.as_deref() {
            if quality != "standard" && quality != "hd" {
                return Err(DriverError::BuildRequest(format!(
                    "image quality '{quality}' is not supported by Flovia"
                )));
            }
        }
        if request.style.is_some() {
            return Err(DriverError::BuildRequest(
                "image style is not supported by Flovia".into(),
            ));
        }
        if let Some(extra) = request.extra.as_object() {
            if let Some(key) = extra.keys().next() {
                return Err(DriverError::BuildRequest(format!(
                    "parameter '{key}' is not supported by Flovia image tools"
                )));
            }
        }

        let prompt = request.prompt.as_deref().unwrap_or_default();
        let count = request.n.unwrap_or(1).clamp(1, 10);
        let format = request.response_format.as_deref().unwrap_or("url");
        let target = resolve_media_target(physical_model, MediaModality::Image)?;
        let (urls, request_id) = self
            .call_image_tool(
                credential,
                policy,
                target,
                prompt,
                request.size.as_deref(),
                count,
                request.quality.as_deref(),
            )
            .await?;
        if urls.is_empty() {
            return Err(DriverError::ParseResponse(
                "Flovia image response contained no image URL".into(),
            ));
        }
        let data = self
            .image_data_items(credential, policy, &urls, format)
            .await?;
        let envelope = json!({
            "created": now_epoch(),
            "data": data,
        });
        Ok(UnifiedImagesResponse {
            upstream_status: Some(200),
            envelope,
            usage: None,
            upstream_request_id: request_id,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn call_image_tool(
        &self,
        credential: &ChannelCredential,
        policy: &OutboundPolicy,
        target: MediaTarget,
        prompt: &str,
        size: Option<&str>,
        count: u32,
        quality: Option<&str>,
    ) -> Result<(Vec<String>, Option<String>), DriverError> {
        match target {
            MediaTarget::Fal { model } => {
                let model = match model {
                    Some(model) => model,
                    None => {
                        let tools = self.fetch_tools(credential, policy).await?;
                        first_model_for_tool(&tools, "flovia_fal").ok_or_else(|| {
                            DriverError::BuildRequest(
                                "no fal image model is exposed by this Flovia key".into(),
                            )
                        })?
                    }
                };
                let mut image_size = map_fal_size(size)?;
                if quality == Some("hd") && image_size.as_deref() == Some("square") {
                    image_size = Some("square_hd".into());
                }
                let mut urls = Vec::new();
                let mut request_id = None;
                let mut remaining = count;
                while remaining > 0 {
                    let batch = remaining.min(2);
                    let mut args = json!({
                        "action": "create",
                        "operation_id": fresh_operation_id(),
                        "prompt": prompt,
                        "model": model,
                        "num_images": batch,
                    });
                    if let Some(size) = &image_size {
                        args["image_size"] = json!(size);
                    }
                    let (business, rid) = self
                        .call_tool_json(credential, policy, "flovia_fal", args)
                        .await?;
                    request_id = rid.or(request_id);
                    let (mut batch_urls, rid) = self.fal_wait(credential, policy, business).await?;
                    request_id = rid.or(request_id);
                    urls.append(&mut batch_urls);
                    remaining -= batch;
                }
                Ok((urls, request_id))
            }
            MediaTarget::MiniMaxImage => {
                let size = map_minimax_size(size)?;
                let mut urls = Vec::new();
                let mut request_id = None;
                for _ in 0..count {
                    let mut args = json!({
                        "operation_id": fresh_operation_id(),
                        "prompt": prompt,
                    });
                    if let Some(size) = &size {
                        args["size"] = json!(size);
                    }
                    let (business, rid) = self
                        .call_tool_json(credential, policy, "flovia_minimax_image", args)
                        .await?;
                    request_id = rid.or(request_id);
                    urls.extend(image_urls(&business));
                }
                Ok((urls, request_id))
            }
            MediaTarget::RunwayImage => {
                let ratio = map_runway_ratio(size)?;
                let mut urls = Vec::new();
                let mut request_id = None;
                for _ in 0..count {
                    let mut args = json!({
                        "action": "image",
                        "operation_id": fresh_operation_id(),
                        "prompt": prompt,
                    });
                    if let Some(ratio) = &ratio {
                        args["ratio"] = json!(ratio);
                    }
                    let (business, rid) = self
                        .call_tool_json(credential, policy, "flovia_runway", args)
                        .await?;
                    request_id = rid.or(request_id);
                    urls.extend(image_urls(&business));
                }
                Ok((urls, request_id))
            }
            _ => Err(DriverError::Unsupported(
                "resolved tool is not an image tool".into(),
            )),
        }
    }

    async fn call_tool_json(
        &self,
        credential: &ChannelCredential,
        policy: &OutboundPolicy,
        tool: &str,
        arguments: Value,
    ) -> Result<(Value, Option<String>), DriverError> {
        let out = mcp_rpc(
            &self.client,
            credential,
            "tools/call",
            json!({"name": tool, "arguments": arguments}),
            policy.request,
        )
        .await?;
        let business = tool_json(&out.result).ok_or_else(|| {
            DriverError::ParseResponse("Flovia tool result did not contain a JSON body".into())
        })?;
        if business.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(refusal_error(&business, out.request_id));
        }
        Ok((business, out.request_id))
    }

    async fn fal_wait(
        &self,
        credential: &ChannelCredential,
        policy: &OutboundPolicy,
        mut business: Value,
    ) -> Result<(Vec<String>, Option<String>), DriverError> {
        let deadline = std::time::Instant::now() + policy.request;
        let mut request_id = None;
        loop {
            let urls = image_urls(&business);
            if !urls.is_empty() {
                return Ok((urls, request_id));
            }
            let state = business
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if state == "failed" {
                return Err(upstream_error(
                    502,
                    "Flovia fal image job failed".into(),
                    "image_generation_failed",
                    Some(business),
                    request_id,
                    None,
                ));
            }
            let job_id = business
                .get("job_id")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    DriverError::ParseResponse(
                        "Flovia fal response had neither images nor a job_id".into(),
                    )
                })?;
            if std::time::Instant::now() >= deadline {
                return Err(upstream_error(
                    504,
                    "Flovia fal image job did not finish before the request timeout".into(),
                    "image_generation_timeout",
                    Some(business),
                    request_id,
                    Some(30),
                ));
            }
            tokio::time::sleep(VIDEO_POLL_INTERVAL).await;
            let (next, rid) = self
                .call_tool_json(
                    credential,
                    policy,
                    "flovia_fal",
                    json!({"action": "status", "job_id": job_id}),
                )
                .await?;
            request_id = rid.or(request_id);
            business = next;
        }
    }

    async fn image_data_items(
        &self,
        credential: &ChannelCredential,
        policy: &OutboundPolicy,
        urls: &[String],
        format: &str,
    ) -> Result<Vec<Value>, DriverError> {
        let mut data = Vec::with_capacity(urls.len());
        for url in urls {
            if format != "b64_json" && is_public_image_url(url) {
                data.push(json!({"url": url}));
                continue;
            }
            let (_, bytes) = self
                .download_media(credential, policy, url, MAX_IMAGE_BYTES)
                .await?;
            data.push(json!({
                "b64_json": base64::engine::general_purpose::STANDARD.encode(bytes),
            }));
        }
        Ok(data)
    }

    async fn download_media(
        &self,
        credential: &ChannelCredential,
        policy: &OutboundPolicy,
        url: &str,
        max_bytes: usize,
    ) -> Result<(Option<String>, Bytes), DriverError> {
        if let Some(rest) = url.strip_prefix("data:") {
            if let Some((meta, payload)) = rest.split_once(',') {
                if meta.contains("base64") {
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(payload)
                        .map_err(|e| {
                            DriverError::ParseResponse(format!("invalid data URL: {e}"))
                        })?;
                    if bytes.len() > max_bytes {
                        return Err(DriverError::ParseResponse(format!(
                            "Flovia data URL exceeds {max_bytes} bytes"
                        )));
                    }
                    return Ok((None, Bytes::from(bytes)));
                }
            }
        }
        let mut builder = self.client.get(url).timeout(policy.request);
        // Media URLs may point at third-party CDNs. Never leak the Flovia key
        // to a host we do not own.
        if flovia_owned_url(url, &credential.base_url) && !credential.api_key.trim().is_empty() {
            builder = builder.bearer_auth(credential.api_key.trim());
        }
        if !credential.user_agent.trim().is_empty() {
            builder = builder.header(reqwest::header::USER_AGENT, credential.user_agent.trim());
        }
        let response = builder
            .send()
            .await
            .map_err(|e| DriverError::Transport(format!("Flovia media download failed: {e}")))?;
        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        if !response.status().is_success() {
            let body = response.text().await.unwrap_or_default();
            let message = json_message(&body)
                .unwrap_or_else(|| format!("Flovia media download returned HTTP {status}"));
            return Err(upstream_error(
                status,
                message,
                http_code(status),
                None,
                None,
                None,
            ));
        }
        let bytes = hermes_core_drivers::read_capped_body_with_limit(response, max_bytes).await?;
        Ok((content_type, bytes))
    }
}

fn fresh_operation_id() -> String {
    format!("hr-{}", Uuid::new_v4())
}

pub(crate) fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn image_urls(business: &Value) -> Vec<String> {
    let mut urls = Vec::new();
    if let Some(items) = business.get("images").and_then(Value::as_array) {
        for item in items {
            if let Some(url) = item.get("url").and_then(Value::as_str) {
                urls.push(url.to_string());
            }
        }
    }
    for pointer in [
        "/image/download/url",
        "/image/url",
        "/output/download_url",
        "/output/console_download_url",
        "/output/resource_uri",
        "/download_url",
        "/url",
    ] {
        if let Some(url) = business.pointer(pointer).and_then(Value::as_str) {
            urls.push(url.to_string());
        }
    }
    let mut seen = HashSet::new();
    urls.retain(|url| seen.insert(url.clone()));
    urls
}

fn is_public_image_url(url: &str) -> bool {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_string))
        .is_some_and(|host| host.ends_with("fal.media") || host.ends_with("fal.run"))
}

fn map_fal_size(size: Option<&str>) -> Result<Option<String>, DriverError> {
    match size {
        None | Some("auto") => Ok(None),
        Some("256x256" | "512x512" | "1024x1024") => Ok(Some("square".into())),
        Some("1536x1024") => Ok(Some("landscape_4_3".into())),
        Some("1792x1024") => Ok(Some("landscape_16_9".into())),
        Some("1024x1536") => Ok(Some("portrait_4_3".into())),
        Some("1024x1792") => Ok(Some("portrait_16_9".into())),
        Some(value)
            if matches!(
                value,
                "square"
                    | "square_hd"
                    | "landscape_4_3"
                    | "portrait_4_3"
                    | "landscape_16_9"
                    | "portrait_16_9"
            ) =>
        {
            Ok(Some(value.to_string()))
        }
        Some(value) => Err(DriverError::BuildRequest(format!(
            "image size '{value}' is not supported by fal"
        ))),
    }
}

fn map_minimax_size(size: Option<&str>) -> Result<Option<String>, DriverError> {
    const SIZES: &[&str] = &[
        "1024x1024",
        "1344x768",
        "768x1344",
        "2048x2048",
        "2720x1536",
        "1536x2720",
        "4096x4096",
        "5440x3072",
        "3072x5440",
    ];
    match size {
        None | Some("auto") => Ok(None),
        Some(value) if SIZES.contains(&value) => Ok(Some(value.to_string())),
        Some("512x512") => Ok(Some("1024x1024".into())),
        Some("1536x1024" | "1792x1024") => Ok(Some("1344x768".into())),
        Some("1024x1536" | "1024x1792") => Ok(Some("768x1344".into())),
        Some(value) => Err(DriverError::BuildRequest(format!(
            "image size '{value}' is not supported by MiniMax H3 Image"
        ))),
    }
}

fn map_runway_ratio(size: Option<&str>) -> Result<Option<String>, DriverError> {
    match size {
        None | Some("auto") => Ok(None),
        Some("1024x1024") => Ok(Some("1024:1024".into())),
        Some("1280x720") => Ok(Some("1280:720".into())),
        Some("720x1280") => Ok(Some("720:1280".into())),
        Some("1536x1024" | "1792x1024") => Ok(Some("1440:1080".into())),
        Some("1024x1536" | "1024x1792") => Ok(Some("1080:1440".into())),
        Some(value) if value.contains(':') => Ok(Some(value.to_string())),
        Some(value) => Err(DriverError::BuildRequest(format!(
            "image size '{value}' cannot be mapped to a Runway ratio"
        ))),
    }
}

const MAX_AUDIO_BYTES: usize = 16 * 1024 * 1024;

impl FloviaDriver {
    pub(crate) async fn generate_speech_impl(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        request: &SpeechRequest,
        egress: Protocol,
        policy: &OutboundPolicy,
    ) -> Result<SpeechResponse, DriverError> {
        if egress != Protocol::OpenAiCompletions {
            return Err(DriverError::Unsupported(format!(
                "flovia speech serves openai-completions, not {}",
                egress.as_str()
            )));
        }
        request
            .validate()
            .map_err(|error| DriverError::BuildRequest(error.message))?;
        if request
            .instructions
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
        {
            return Err(DriverError::BuildRequest(
                "speech instructions are not supported by Flovia speech tools".into(),
            ));
        }
        if let Some(format) = request.response_format.as_deref() {
            if format != "mp3" {
                return Err(DriverError::BuildRequest(format!(
                    "speech response_format '{format}' is not supported; Flovia returns mp3"
                )));
            }
        }
        if let Some(extra) = request.extra.as_object() {
            if let Some(key) = extra.keys().next() {
                return Err(DriverError::BuildRequest(format!(
                    "parameter '{key}' is not supported by Flovia speech tools"
                )));
            }
        }

        let target = resolve_media_target(physical_model, MediaModality::Speech)?;
        let requested_voice = request.voice.as_deref().unwrap_or("alloy");
        let (tool, arguments) = match target {
            MediaTarget::MiniMaxSpeech { model, voice } => {
                if request
                    .speed
                    .is_some_and(|speed| (speed - 1.0).abs() > f32::EPSILON)
                {
                    return Err(DriverError::BuildRequest(
                        "speed is not supported by MiniMax speech".into(),
                    ));
                }
                let model = match model {
                    Some(model) => model,
                    None => {
                        let tools = self.fetch_tools(credential, policy).await?;
                        first_model_for_tool(&tools, "flovia_minimax_speech").ok_or_else(|| {
                            DriverError::BuildRequest(
                                "no MiniMax speech model is exposed by this Flovia key".into(),
                            )
                        })?
                    }
                };
                let voice = voice
                    .map(Ok)
                    .unwrap_or_else(|| map_minimax_voice(requested_voice))?;
                (
                    "flovia_minimax_speech",
                    json!({
                        "operation_id": fresh_operation_id(),
                        "text": request.input,
                        "voice": voice,
                        "model": model,
                    }),
                )
            }
            MediaTarget::ElevenLabs {
                model,
                voice,
                notice_shown,
            } => {
                let model = match model {
                    Some(model) => model,
                    None => {
                        let tools = self.fetch_tools(credential, policy).await?;
                        first_model_for_tool(&tools, "flovia_elevenlabs").ok_or_else(|| {
                            DriverError::BuildRequest(
                                "no ElevenLabs model is exposed by this Flovia key".into(),
                            )
                        })?
                    }
                };
                let voice = voice
                    .map(Ok)
                    .unwrap_or_else(|| map_elevenlabs_voice(requested_voice))?;
                let mut arguments = json!({
                    "action": "speak",
                    "request_text": request.input,
                    "purpose": "text to speech",
                    "voice": voice,
                    "model": model,
                    "text": request.input,
                    "operation_id": fresh_operation_id(),
                    "notice_shown": notice_shown,
                });
                if let Some(speed) = request.speed {
                    arguments["voice_settings"] = json!({"speed": speed.clamp(0.7, 1.2)});
                }
                ("flovia_elevenlabs", arguments)
            }
            _ => {
                return Err(DriverError::Unsupported(
                    "resolved tool is not a speech tool".into(),
                ))
            }
        };

        let (business, request_id) = self
            .call_tool_json(credential, policy, tool, arguments)
            .await?;
        let url = audio_urls(&business).into_iter().next().ok_or_else(|| {
            DriverError::ParseResponse("Flovia speech response contained no audio URL".into())
        })?;
        let (content_type, bytes) = self
            .download_media(credential, policy, &url, MAX_AUDIO_BYTES)
            .await?;
        Ok(SpeechResponse {
            upstream_status: Some(200),
            content_type: content_type.or_else(|| Some("audio/mpeg".into())),
            bytes,
            upstream_request_id: request_id,
        })
    }

    pub(crate) async fn create_video_impl(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        request: &VideoCreateRequest,
        egress: Protocol,
        policy: &OutboundPolicy,
    ) -> Result<VideoTask, DriverError> {
        if egress != Protocol::OpenAiCompletions {
            return Err(DriverError::Unsupported(format!(
                "flovia video serves openai-completions, not {}",
                egress.as_str()
            )));
        }
        if request.input_reference.is_some() {
            return Err(DriverError::BuildRequest(
                "image-to-video input_reference is not supported by Flovia video tools".into(),
            ));
        }
        if let Some(extra) = request.extra.as_object() {
            if let Some(key) = extra.keys().next() {
                return Err(DriverError::BuildRequest(format!(
                    "parameter '{key}' is not supported by Flovia video tools"
                )));
            }
        }

        let target = resolve_media_target(physical_model, MediaModality::Video)?;
        let (tool, arguments, prefix) = match target {
            MediaTarget::MiniMaxVideo => {
                let seconds = map_minimax_seconds(request.seconds);
                let ratio = map_minimax_ratio(request.size.as_deref())?;
                let mut arguments = json!({
                    "operation_id": fresh_operation_id(),
                    "prompt": request.prompt,
                    "seconds": seconds,
                });
                if let Some(ratio) = ratio {
                    arguments["ratio"] = json!(ratio);
                }
                ("flovia_minimax_video", arguments, "minimax:")
            }
            MediaTarget::RunwayVideo => {
                let duration = request.seconds.unwrap_or(4).clamp(2, 10);
                let ratio = map_runway_video_ratio(request.size.as_deref())?;
                let mut arguments = json!({
                    "action": "video",
                    "operation_id": fresh_operation_id(),
                    "prompt": request.prompt,
                    "duration": duration,
                });
                if let Some(ratio) = ratio {
                    arguments["ratio"] = json!(ratio);
                }
                ("flovia_runway", arguments, "runway:")
            }
            _ => {
                return Err(DriverError::Unsupported(
                    "resolved tool is not a video tool".into(),
                ))
            }
        };

        let (business, _) = self
            .call_tool_json(credential, policy, tool, arguments)
            .await?;
        let upstream_id = business
            .get("lookup_id")
            .or_else(|| business.get("generation_id"))
            .or_else(|| business.get("id"))
            .and_then(Value::as_str)
            .ok_or_else(|| {
                DriverError::ParseResponse("Flovia video response contained no task id".into())
            })?;
        Ok(video_task_from_business(
            format!("{prefix}{upstream_id}"),
            &business,
            physical_model,
            request.seconds,
            request.size.clone(),
        ))
    }

    pub(crate) async fn query_video_impl(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        task_id: &str,
        egress: Protocol,
        policy: &OutboundPolicy,
    ) -> Result<VideoTask, DriverError> {
        if egress != Protocol::OpenAiCompletions {
            return Err(DriverError::Unsupported(format!(
                "flovia video serves openai-completions, not {}",
                egress.as_str()
            )));
        }
        let business = self.video_business(credential, policy, task_id).await?;
        Ok(video_task_from_business(
            task_id.to_string(),
            &business,
            physical_model,
            None,
            None,
        ))
    }

    pub(crate) async fn fetch_video_content_impl(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        task_id: &str,
        egress: Protocol,
        policy: &OutboundPolicy,
    ) -> Result<VideoContent, DriverError> {
        if egress != Protocol::OpenAiCompletions {
            return Err(DriverError::Unsupported(format!(
                "flovia video serves openai-completions, not {}",
                egress.as_str()
            )));
        }
        let business = self.video_business(credential, policy, task_id).await?;
        let task =
            video_task_from_business(task_id.to_string(), &business, physical_model, None, None);
        if task.status != VideoTaskStatus::Completed {
            return Err(DriverError::BuildRequest(format!(
                "Flovia video task is {:?}, not completed",
                task.status
            )));
        }
        let url = video_urls(&business).into_iter().next().ok_or_else(|| {
            DriverError::ParseResponse("Flovia video response contained no download URL".into())
        })?;
        let (content_type, bytes) = self
            .download_media(
                credential,
                policy,
                &url,
                hermes_core_drivers::UPSTREAM_VIDEO_MAX_BYTES,
            )
            .await?;
        Ok(VideoContent {
            content_type,
            bytes,
        })
    }

    async fn video_business(
        &self,
        credential: &ChannelCredential,
        policy: &OutboundPolicy,
        task_id: &str,
    ) -> Result<Value, DriverError> {
        let (prefix, upstream_id) = split_video_task_id(task_id)?;
        let (tool, arguments) = match prefix {
            "minimax" => ("flovia_lookup", json!({"lookup_id": upstream_id})),
            "runway" => (
                "flovia_runway",
                json!({"action": "status", "generation_id": upstream_id}),
            ),
            _ => unreachable!("split_video_task_id validates the prefix"),
        };
        let (business, _) = self
            .call_tool_json(credential, policy, tool, arguments)
            .await?;
        Ok(business)
    }
}

fn map_minimax_voice(voice: &str) -> Result<String, DriverError> {
    const VOICES: &[&str] = &[
        "English_expressive_narrator",
        "English_Trustworth_Man",
        "English_CalmWoman",
        "English_Graceful_Lady",
        "Japanese_IntellectualSenior",
        "Japanese_DependableWoman",
        "Japanese_GentleButler",
    ];
    if VOICES.contains(&voice) {
        return Ok(voice.to_string());
    }
    let mapped = match voice {
        "alloy" | "shimmer" => "English_CalmWoman",
        "echo" | "onyx" => "English_Trustworth_Man",
        "fable" => "English_expressive_narrator",
        "nova" => "English_Graceful_Lady",
        other => {
            return Err(DriverError::BuildRequest(format!(
                "voice '{other}' is not supported by MiniMax speech; available: {}",
                VOICES.join(", ")
            )))
        }
    };
    Ok(mapped.to_string())
}

fn map_elevenlabs_voice(voice: &str) -> Result<String, DriverError> {
    match voice {
        "Sarah" | "George" => Ok(voice.to_string()),
        "alloy" | "nova" | "shimmer" => Ok("Sarah".to_string()),
        "echo" | "fable" | "onyx" => Ok("George".to_string()),
        other => Err(DriverError::BuildRequest(format!(
            "voice '{other}' is not supported by ElevenLabs; available: Sarah, George"
        ))),
    }
}

fn audio_urls(business: &Value) -> Vec<String> {
    let mut urls = Vec::new();
    for pointer in ["/audio/download/url", "/audio/url", "/download_url", "/url"] {
        if let Some(url) = business.pointer(pointer).and_then(Value::as_str) {
            urls.push(url.to_string());
        }
    }
    let mut seen = HashSet::new();
    urls.retain(|url| seen.insert(url.clone()));
    urls
}

fn video_urls(business: &Value) -> Vec<String> {
    let mut urls = Vec::new();
    for pointer in [
        "/video/download/url",
        "/video/url",
        "/output/download_url",
        "/output/console_download_url",
        "/output/resource_uri",
        "/download_url",
        "/url",
    ] {
        if let Some(url) = business.pointer(pointer).and_then(Value::as_str) {
            urls.push(url.to_string());
        }
    }
    let mut seen = HashSet::new();
    urls.retain(|url| seen.insert(url.clone()));
    urls
}

fn video_task_from_business(
    id: String,
    business: &Value,
    physical_model: &PhysicalModel,
    seconds: Option<u32>,
    size: Option<String>,
) -> VideoTask {
    let status = business
        .get("status")
        .or_else(|| business.pointer("/video/status"))
        .or_else(|| business.pointer("/output/status"))
        .and_then(Value::as_str)
        .unwrap_or("pending");
    let reported = status;
    let status = match reported {
        "queued" | "pending" => VideoTaskStatus::Queued,
        "running" | "in_progress" | "processing" => VideoTaskStatus::InProgress,
        "completed" | "succeeded" | "success" => VideoTaskStatus::Completed,
        "failed" | "error" | "cancelled" | "canceled" | "expired" => VideoTaskStatus::Failed,
        // Unknown states are terminal: a client must not poll forever.
        _ => VideoTaskStatus::Failed,
    };
    let mut error = business
        .get("error")
        .or_else(|| business.pointer("/video/error"))
        .and_then(Value::as_str)
        .map(str::to_string);
    if status == VideoTaskStatus::Failed && error.is_none() {
        error = Some(format!("Flovia task reported status '{reported}'"));
    }
    VideoTask {
        id,
        status,
        progress: business
            .get("progress")
            .and_then(Value::as_u64)
            .map(|value| value.min(100) as u8),
        created_at: None,
        completed_at: None,
        error,
        model: Some(physical_model.name.clone()),
        seconds,
        size,
    }
}

fn split_video_task_id(task_id: &str) -> Result<(&str, &str), DriverError> {
    let (prefix, upstream_id) = task_id.split_once(':').ok_or_else(|| {
        DriverError::BuildRequest(format!(
            "invalid Flovia video task id '{task_id}'; expected minimax:<id> or runway:<id>"
        ))
    })?;
    match prefix {
        "minimax" | "runway" if !upstream_id.is_empty() => Ok((prefix, upstream_id)),
        "minimax" | "runway" => Err(DriverError::BuildRequest(format!(
            "invalid Flovia video task id '{task_id}'; empty upstream id"
        ))),
        other => Err(DriverError::BuildRequest(format!(
            "unknown Flovia video task prefix '{other}'"
        ))),
    }
}

/// Only Flovia-owned hosts (or the configured base host) may receive the key.
fn flovia_owned_url(url: &str, base_url: &str) -> bool {
    let Some(host) = reqwest::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
    else {
        return false;
    };
    if host == "api.flovia.dev" || host.ends_with(".flovia.dev") {
        return true;
    }
    reqwest::Url::parse(base_url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
        .is_some_and(|base| base == host)
}

fn map_minimax_seconds(seconds: Option<u32>) -> u32 {
    match seconds.unwrap_or(4) {
        0..=5 => 4,
        6..=7 => 6,
        _ => 8,
    }
}

fn map_minimax_ratio(size: Option<&str>) -> Result<Option<String>, DriverError> {
    const RATIOS: &[&str] = &["16:9", "9:16", "1:1", "4:3", "3:4", "21:9"];
    match size {
        None | Some("auto") => Ok(None),
        Some(value) if RATIOS.contains(&value) => Ok(Some(value.to_string())),
        Some("1280x720" | "1920x1080") => Ok(Some("16:9".into())),
        Some("720x1280" | "1080x1920") => Ok(Some("9:16".into())),
        Some("1024x1024" | "768x768") => Ok(Some("1:1".into())),
        Some("1024x768") => Ok(Some("4:3".into())),
        Some("768x1024") => Ok(Some("3:4".into())),
        Some(value) => Err(DriverError::BuildRequest(format!(
            "video size '{value}' cannot be mapped to a MiniMax ratio"
        ))),
    }
}

fn map_runway_video_ratio(size: Option<&str>) -> Result<Option<String>, DriverError> {
    match size {
        None | Some("auto") => Ok(None),
        Some("1280:720" | "1280x720" | "16:9" | "1920x1080") => Ok(Some("1280:720".into())),
        Some("720:1280" | "720x1280" | "9:16" | "1080x1920") => Ok(Some("720:1280".into())),
        Some(value) => Err(DriverError::BuildRequest(format!(
            "video size '{value}' cannot be mapped to a Runway ratio"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_task_id_round_trip() {
        assert_eq!(
            split_video_task_id("minimax:abc").unwrap(),
            ("minimax", "abc")
        );
        assert_eq!(
            split_video_task_id("runway:gen-1").unwrap(),
            ("runway", "gen-1")
        );
        assert!(split_video_task_id("minimax").is_err());
        assert!(split_video_task_id("minimax:").is_err());
        assert!(split_video_task_id("other:id").is_err());
    }

    #[test]
    fn flovia_auth_is_host_scoped() {
        assert!(flovia_owned_url(
            "https://api.flovia.dev/files/a.mp4",
            "https://api.flovia.dev/mcp"
        ));
        assert!(flovia_owned_url(
            "https://cdn.flovia.dev/a.mp4",
            "https://api.flovia.dev/mcp"
        ));
        assert!(!flovia_owned_url(
            "https://fal.media/a.png",
            "https://api.flovia.dev/mcp"
        ));
        assert!(!flovia_owned_url(
            "https://evil.test/a",
            "https://api.flovia.dev/mcp"
        ));
        assert!(flovia_owned_url(
            "https://relay.example/v1",
            "https://relay.example/v1"
        ));
    }

    #[test]
    fn terminal_statuses_do_not_stay_in_progress() {
        let physical = PhysicalModel {
            id: 0,
            vendor_name: "flovia".into(),
            name: "minimax-h3-video".into(),
            config: Value::Null,
        };
        let cancelled = video_task_from_business(
            "minimax:x".into(),
            &json!({"status": "cancelled"}),
            &physical,
            Some(4),
            None,
        );
        assert_eq!(cancelled.status, VideoTaskStatus::Failed);
        assert!(cancelled.error.is_some());

        let pending = video_task_from_business(
            "minimax:x".into(),
            &json!({"status": "pending"}),
            &physical,
            Some(4),
            None,
        );
        assert_eq!(pending.status, VideoTaskStatus::Queued);
    }
}
