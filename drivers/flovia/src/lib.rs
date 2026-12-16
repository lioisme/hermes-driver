//! hermes-driver-flovia — Flovia MCP gateway driver.
//!
//! Flovia (`https://api.flovia.dev`) is an **MCP Streamable HTTP** gateway, not an
//! OpenAI-compatible relay. This driver exposes an OpenAI Chat Completions surface
//! to the host and translates it to Flovia MCP `tools/call`:
//!
//! * text models: `MiniMax-M3.1-Flash`, `MiniMax-M3`, `z-ai-glm-5-3-flash`
//!   (Venice), and `gpt-6-*` when the account has the `flovia_openai` tool;
//! * credential validation and model listing use MCP `tools/list`;
//! * generation uses MCP `tools/call` and returns one complete JSON result
//!   (Flovia does not stream tokens), so `invoke_stream` is explicitly
//!   unsupported.
//!
//! No shared mutable state, no caches, no second HTTP client: the request client
//! is injected by the assembly layer.

//! Retry safety: the host should pass `metadata.operation_id` or
//! `metadata.idempotency_key`. Without it, each invoke gets a fresh `hr-<uuid>`,
//! so a host retry may create a second Flovia generation.
//!
//! Native tool calling is unavailable: Flovia's MCP text tools expose no
//! `tools`/`tool_choice` fields. The driver rejects those parameters explicitly
//! instead of silently dropping them.

use async_trait::async_trait;
use base64::Engine;
use bytes::Bytes;
use hermes_core_drivers::wire::{
    reasoning_effort_from_budget, ImagesGenerationRequest, Message, PhysicalModel, Role,
    SpeechRequest, SpeechResponse, StreamHandle, StreamUsage, UnifiedEmbeddingsResponse,
    UnifiedImagesResponse, UnifiedRequest, UnifiedResponse, UsageSlot, VideoContent,
    VideoCreateRequest, VideoTask, VideoTaskStatus,
};
use hermes_core_drivers::{
    AccountKind, BuiltinEndpointSpec, BuiltinSpec, ChannelCredential, CredentialAcquisition,
    Driver, DriverCapabilities, DriverError, DriverManifest, DriverRegistration, DriverTag,
    OutboundPolicy, Protocol, UpstreamModel, UserAgentPolicy,
};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

mod media;

const DEFAULT_BASE: &str = "https://api.flovia.dev/mcp";
const MCP_PROTOCOL_VERSION: &str = "2025-06-18";
const MAX_INPUT_BYTES: usize = 256 * 1024;
const VENICE_MAX_INPUT_CHARS: usize = 1024;
const MINIMAX_DEFAULT_MAX: u32 = 1024;
const MINIMAX_MAX_OUTPUT: u32 = 16_000;
const OPENAI_DEFAULT_MAX: u32 = 1_000;
const OPENAI_MAX_OUTPUT: u32 = 8_000;
const GLOBAL_CAP_RETRY_AFTER: u32 = 30;

static BUILTIN_ENDPOINTS: [BuiltinEndpointSpec; 1] = [BuiltinEndpointSpec {
    url: DEFAULT_BASE,
    protocols: &[Protocol::OpenAiCompletions],
    enabled_by_default: true,
    only_account_kind: None,
}];

static BUILTIN: BuiltinSpec = BuiltinSpec {
    endpoints: &BUILTIN_ENDPOINTS,
    // Flovia does not require a vendor UA. Passthrough policy lets the host
    // decide; an empty built-in value means no literal is injected here.
    user_agent: "",
    headers: &[],
    user_agent_by_model_family: &[],
    identity_headers: &[],
    anonymous_credential: None,
    embedded: None,
    catalog_user_agent: None,
    token_prefix_rule: None,
};

const MANIFEST: DriverManifest = DriverManifest {
    // MCP is an open standard API; the driver serves OpenAI Chat Completions
    // to the host and translates to MCP internally.
    driver_type: hermes_core_drivers::DriverType::OpenApi,
    error_signals: None,
    name: "flovia",
    display_name: "Flovia",
    description: "Flovia MCP gateway; text, image, speech and video generation through MCP tools (API Key, no native tool calling)",
    tags: &[DriverTag::Open],
    website: Some("https://flovia.dev"),
    account_kinds: &[AccountKind::Key],
    protocols: &[Protocol::OpenAiCompletions],
    form_schema: &[],
    ignored_config_keys: &[],
    credential_schema: &[],
    built_in: Some(&BUILTIN),
    default_account_kind: None,
    default_config: &[],
    egress_proxy_allowed: true,
    user_agent_policy: UserAgentPolicy::Passthrough,
    // No Flovia icon asset is assumed in the host pool.
    icon_key: None,
    client_envelope: None,
    response_envelope: None,
    credential_acquisition: &[CredentialAcquisition::ApiKey],
    transport: None,
};

/// Flovia driver. The HTTP client is injected by the host assembly (C10).
#[derive(Debug)]
pub struct FloviaDriver {
    client: reqwest::Client,
}

impl FloviaDriver {
    pub fn new(client: reqwest::Client) -> Self {
        Self { client }
    }

    async fn fetch_tools(
        &self,
        credential: &ChannelCredential,
        policy: &OutboundPolicy,
    ) -> Result<Vec<Value>, DriverError> {
        if credential.api_key.trim().is_empty() {
            return Err(upstream_error(
                401,
                "Flovia API key is empty".into(),
                "missing_api_key",
                None,
                None,
                None,
            ));
        }
        let out = mcp_rpc(
            &self.client,
            credential,
            "tools/list",
            json!({}),
            policy.list,
        )
        .await?;
        let tools = out
            .result
            .get("tools")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if tools.is_empty() {
            return Err(upstream_error(
                403,
                "Flovia returned no MCP tools for this key".into(),
                "no_tools",
                None,
                out.request_id,
                None,
            ));
        }
        Ok(tools)
    }

    /// Fallback model discovery: a model advertised by `tools/list` but newer
    /// than the compiled table still resolves to its text tool.
    async fn resolve_text_target(
        &self,
        credential: &ChannelCredential,
        policy: &OutboundPolicy,
        model: &str,
    ) -> Result<Target, DriverError> {
        let tools = self.fetch_tools(credential, policy).await?;
        for tool in &tools {
            let Some(name) = tool_name(tool) else {
                continue;
            };
            if !is_text_tool(Some(name))
                || !model_enum(tool_schema(tool))
                    .iter()
                    .any(|advertised| advertised == model)
            {
                continue;
            }
            if let Some(target) = Target::from_tool(name, model) {
                return Ok(target);
            }
        }
        Err(DriverError::Unsupported(format!(
            "model '{model}' is not served by flovia"
        )))
    }
}

#[async_trait]
impl Driver for FloviaDriver {
    fn name(&self) -> &str {
        MANIFEST.name
    }

    fn manifest(&self) -> &'static DriverManifest {
        &MANIFEST
    }

    fn capabilities(&self) -> DriverCapabilities {
        DriverCapabilities {
            list_models: true,
            query_balance: false,
        }
    }

    /// Credential validation: a valid key can list MCP tools and at least one
    /// text-generation tool is exposed to it. This also catches keys restricted
    /// away from MiniMax/Venice/OpenAI.
    async fn validate(
        &self,
        credential: &ChannelCredential,
        policy: &OutboundPolicy,
    ) -> Result<(), DriverError> {
        let tools = self.fetch_tools(credential, policy).await?;
        if !tools.iter().any(|tool| tool_modality(tool).is_some()) {
            return Err(upstream_error(
                403,
                "Flovia key has no generation tools (text, image, speech or video)".into(),
                "no_generation_tools",
                None,
                None,
                None,
            ));
        }
        Ok(())
    }

    async fn list_models(
        &self,
        credential: &ChannelCredential,
        policy: &OutboundPolicy,
    ) -> Result<Vec<UpstreamModel>, DriverError> {
        let tools = self.fetch_tools(credential, policy).await?;
        let models = models_from_tools(&tools);
        if models.is_empty() {
            return Err(upstream_error(
                403,
                "Flovia key has no generation models".into(),
                "no_generation_models",
                None,
                None,
                None,
            ));
        }
        Ok(models)
    }

    async fn invoke(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        request: &UnifiedRequest,
        egress: Protocol,
        policy: &OutboundPolicy,
    ) -> Result<UnifiedResponse, DriverError> {
        if egress != Protocol::OpenAiCompletions {
            return Err(DriverError::Unsupported(format!(
                "flovia serves openai-completions, not {}",
                egress.as_str()
            )));
        }
        if request.stream {
            return Err(DriverError::Unsupported(
                "Flovia MCP text generation is non-streaming".into(),
            ));
        }

        let model = physical_model
            .name
            .trim()
            .strip_prefix("flovia/")
            .unwrap_or_else(|| physical_model.name.trim());
        let target = match Target::classify(model) {
            Some(target) => target,
            None => self.resolve_text_target(credential, policy, model).await?,
        };
        reject_unsupported(request)?;

        let operation_id = operation_id(request)?;
        let operation_id_value = operation_id.clone();
        let conversation = conversation_id(request);
        let max_output = target.max_output(request)?;
        let reasoning = reasoning_effort(request, &target)?;

        let args = match &target {
            Target::MiniMax(model) => {
                let (instructions, input) = render_input(&request.messages, false)?;
                let input = match instructions {
                    Some(system) => format!("system: {system}\n{input}"),
                    None => input,
                };
                ensure_input_size(&input, MAX_INPUT_BYTES, "input")?;
                let mut args = json!({
                    "operation_id": operation_id,
                    "input": input,
                    "model": model,
                });
                if let Some(max_output) = max_output {
                    args["max_output_tokens"] = json!(max_output);
                }
                if let Some(reasoning) = reasoning {
                    args["reasoning_effort"] = json!(reasoning);
                }
                if let Some(conversation) = conversation {
                    args["conversation_id"] = json!(conversation);
                }
                args
            }
            Target::Venice => {
                let (_, input) = render_input(&request.messages, false)?;
                if input.chars().count() > VENICE_MAX_INPUT_CHARS {
                    return Err(DriverError::BuildRequest(format!(
                        "Venice input exceeds {VENICE_MAX_INPUT_CHARS} characters"
                    )));
                }
                json!({
                    "operation_id": operation_id,
                    "action": "chat",
                    "input": input,
                })
            }
            Target::OpenAi(model) => {
                let (instructions, input) = render_input(&request.messages, true)?;
                let overhead = instructions.as_ref().map_or(0, String::len);
                ensure_input_size(&input, MAX_INPUT_BYTES.saturating_sub(overhead), "input")?;
                let mut body = json!({
                    "model": model,
                    "input": input,
                });
                if let Some(max_output) = max_output {
                    body["max_output_tokens"] = json!(max_output);
                }
                if let Some(instructions) = instructions {
                    body["instructions"] = json!(instructions);
                }
                if let Some(reasoning) = reasoning {
                    body["reasoning"] = json!({"effort": reasoning});
                }
                let mut args = json!({
                    "operation_id": operation_id,
                    "request": body,
                });
                if let Some(conversation) = conversation {
                    args["conversation_id"] = json!(conversation);
                }
                args
            }
        };

        let call = json!({
            "name": target.tool(),
            "arguments": args,
        });
        let out = mcp_rpc(&self.client, credential, "tools/call", call, policy.request).await?;
        let business = tool_json(&out.result).ok_or_else(|| {
            DriverError::ParseResponse("Flovia tool result did not contain a JSON body".into())
        })?;

        if business.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(refusal_error(&business, out.request_id));
        }

        let status = business
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("completed");
        if status == "pending" {
            let retry_after = business
                .get("retry_after_seconds")
                .and_then(Value::as_u64)
                .map(|v| v.min(3600) as u32)
                .or(Some(30));
            return Err(upstream_error(
                503,
                "Flovia generation is pending; keep the same operation_id".into(),
                "generation_pending",
                Some(business),
                out.request_id,
                retry_after,
            ));
        }

        let content = business
            .get("output_text")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                DriverError::ParseResponse("Flovia response missing output_text".into())
            })?
            .to_string();
        let usage = business.get("usage").unwrap_or(&Value::Null);
        let prompt_tokens = u32_of(usage.get("input_tokens"));
        let completion_tokens = u32_of(usage.get("output_tokens"));
        let cached_tokens = u32_of(usage.get("cached_tokens"));
        let reasoning_tokens = u32_of(usage.get("reasoning_tokens"));
        let finish_reason = match status {
            "completed" => Some("stop".to_string()),
            "incomplete" => Some("length".to_string()),
            _ => None,
        };
        let envelope = json!({
            "provider": business.get("provider"),
            "gateway": "flovia",
            "generation_id": business.get("generation_id"),
            "lookup_id": business.get("lookup_id"),
            "status": status,
            "incomplete_details": business.get("incomplete_details"),
            "created_at": business.get("created_at"),
            "conversation_id": business.get("conversation_id"),
            "operation_id": operation_id_value,
            "for_user": business.get("for_user"),
        });

        Ok(UnifiedResponse {
            usage_estimated: false,
            upstream_status: Some(200),
            content,
            prompt_tokens,
            completion_tokens,
            cached_tokens,
            cache_write_tokens: 0,
            cache_write_1h_tokens: 0,
            reasoning_tokens,
            finish_reason,
            tool_calls: None,
            envelope: Some(envelope),
            raw_envelope: None,
            native_protocol: None,
            upstream_request_id: out.request_id,
        })
    }

    async fn generate_images(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        request: &ImagesGenerationRequest,
        egress: Protocol,
        policy: &OutboundPolicy,
    ) -> Result<UnifiedImagesResponse, DriverError> {
        self.generate_images_impl(credential, physical_model, request, egress, policy)
            .await
    }

    async fn generate_speech(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        request: &SpeechRequest,
        egress: Protocol,
        policy: &OutboundPolicy,
    ) -> Result<SpeechResponse, DriverError> {
        self.generate_speech_impl(credential, physical_model, request, egress, policy)
            .await
    }

    async fn create_video(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        request: &VideoCreateRequest,
        egress: Protocol,
        policy: &OutboundPolicy,
    ) -> Result<VideoTask, DriverError> {
        self.create_video_impl(credential, physical_model, request, egress, policy)
            .await
    }

    async fn query_video(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        task_id: &str,
        egress: Protocol,
        policy: &OutboundPolicy,
    ) -> Result<VideoTask, DriverError> {
        self.query_video_impl(credential, physical_model, task_id, egress, policy)
            .await
    }

    async fn fetch_video_content(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        task_id: &str,
        egress: Protocol,
        policy: &OutboundPolicy,
    ) -> Result<VideoContent, DriverError> {
        self.fetch_video_content_impl(credential, physical_model, task_id, egress, policy)
            .await
    }

    async fn embed(
        &self,
        _credential: &ChannelCredential,
        _physical_model: &PhysicalModel,
        _body: &Value,
        _egress: Protocol,
        _policy: &OutboundPolicy,
    ) -> Result<UnifiedEmbeddingsResponse, DriverError> {
        Err(DriverError::Unsupported(
            "modality_unsupported: Flovia exposes no embeddings tool".into(),
        ))
    }

    async fn invoke_stream(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        request: &UnifiedRequest,
        egress: Protocol,
        policy: &OutboundPolicy,
    ) -> Result<StreamHandle, DriverError> {
        // Flovia MCP tools return one complete JSON body. Emit it as a single
        // buffered OpenAI chat chunk so `stream: true` clients still work.
        let mut buffered = request.clone();
        buffered.stream = false;
        buffered.stream_options = None;
        let response = self
            .invoke(credential, physical_model, &buffered, egress, policy)
            .await?;

        let id = response
            .upstream_request_id
            .clone()
            .unwrap_or_else(|| format!("chatcmpl-flovia-{}", Uuid::new_v4()));
        let created = media::now_epoch();
        let model = physical_model.name.trim();
        let role = json!({
            "id": &id,
            "object": "chat.completion.chunk",
            "created": created,
            "model": model,
            "choices": [{
                "index": 0,
                "delta": {"role": "assistant", "content": ""},
                "finish_reason": null
            }]
        });
        let content = json!({
            "id": &id,
            "object": "chat.completion.chunk",
            "created": created,
            "model": model,
            "choices": [{
                "index": 0,
                "delta": {"content": response.content},
                "finish_reason": response.finish_reason
            }]
        });
        let mut bytes = Vec::new();
        for chunk in [role, content] {
            bytes.extend_from_slice(format!("data: {chunk}\n\n").as_bytes());
        }
        bytes.extend_from_slice(b"data: [DONE]\n\n");

        let usage = UsageSlot::default();
        usage.record(StreamUsage {
            prompt_tokens: response.prompt_tokens,
            completion_tokens: response.completion_tokens,
            cached_tokens: response.cached_tokens,
            cache_write_tokens: response.cache_write_tokens,
            cache_write_1h_tokens: response.cache_write_1h_tokens,
            reasoning_tokens: response.reasoning_tokens,
            estimated: response.usage_estimated,
        });
        Ok(StreamHandle {
            status: response.upstream_status.unwrap_or(200),
            body: Box::pin(futures::stream::iter(vec![Ok(Bytes::from(bytes))])),
            usage,
            upstream_request_id: response.upstream_request_id,
            first_content: Arc::new(AtomicBool::new(true)),
            passthrough: None,
        })
    }
}

inventory::submit! {
    DriverRegistration {
        manifest: MANIFEST,
        build: |client| std::sync::Arc::new(FloviaDriver::new(client)),
    }
}

inventory::submit! {
    hermes_core_drivers::DriverI18n {
        vendor: "flovia",
        json: include_str!("../i18n.json"),
    }
}

// ─── Target / request translation ───────────────────────────────────────────

#[derive(Clone, PartialEq, Eq)]
enum Target {
    MiniMax(String),
    Venice,
    OpenAi(String),
}

impl Target {
    fn classify(model: &str) -> Option<Self> {
        match model {
            "MiniMax-M3.1-Flash" | "MiniMax-M3" => Some(Target::MiniMax(model.to_string())),
            "z-ai-glm-5-3-flash" => Some(Target::Venice),
            "gpt-6-luna" | "gpt-6.1-terra" | "gpt-6.2-sol" | "gpt-6.2-astra" => {
                Some(Target::OpenAi(model.to_string()))
            }
            _ => None,
        }
    }

    /// Resolve a text tool from the live `tools/list` schema (new upstream
    /// models are usable without a driver release).
    fn from_tool(tool: &str, model: &str) -> Option<Self> {
        match tool {
            "flovia_minimax" => Some(Target::MiniMax(model.to_string())),
            "flovia_venice" => Some(Target::Venice),
            "flovia_openai" => Some(Target::OpenAi(model.to_string())),
            _ => None,
        }
    }

    fn tool(&self) -> &'static str {
        match self {
            Target::MiniMax(_) => "flovia_minimax",
            Target::Venice => "flovia_venice",
            Target::OpenAi(_) => "flovia_openai",
        }
    }

    fn max_output(&self, request: &UnifiedRequest) -> Result<Option<u32>, DriverError> {
        let requested = request.max_tokens.or_else(|| {
            request
                .extra
                .get("max_completion_tokens")
                .and_then(Value::as_u64)
                .map(|v| v.min(u32::MAX as u64) as u32)
        });
        match self {
            Target::MiniMax(_) => Ok(Some(
                requested
                    .unwrap_or(MINIMAX_DEFAULT_MAX)
                    .clamp(1, MINIMAX_MAX_OUTPUT),
            )),
            Target::OpenAi(_) => Ok(Some(
                requested
                    .unwrap_or(OPENAI_DEFAULT_MAX)
                    .clamp(1, OPENAI_MAX_OUTPUT),
            )),
            Target::Venice => {
                if requested.is_some() {
                    Err(DriverError::BuildRequest(
                        "max_tokens is not supported for z-ai-glm-5-3-flash".into(),
                    ))
                } else {
                    Ok(None)
                }
            }
        }
    }
}

/// Flovia exposes effort levels only; an exact `reasoning_budget_tokens`
/// request is approximated with the shared core thresholds.
fn reasoning_effort(
    request: &UnifiedRequest,
    target: &Target,
) -> Result<Option<&'static str>, DriverError> {
    let effort = match request.reasoning_effort.as_deref() {
        Some(raw) => Some(normalize_effort(raw)?),
        None => request
            .reasoning_budget_tokens
            .map(reasoning_effort_from_budget),
    };
    match target {
        Target::MiniMax(model) => {
            if model.as_str() == "MiniMax-M3" {
                if effort.is_some() {
                    return Err(DriverError::BuildRequest(
                        "MiniMax-M3 does not accept reasoning_effort or reasoning_budget_tokens"
                            .into(),
                    ));
                }
                return Ok(None);
            }
            if effort == Some("none") {
                return Err(DriverError::BuildRequest(
                    "MiniMax-M3.1-Flash does not accept reasoning_effort=none".into(),
                ));
            }
        }
        Target::Venice => {
            if effort.is_some() {
                return Err(DriverError::BuildRequest(
                    "z-ai-glm-5-3-flash does not accept reasoning parameters".into(),
                ));
            }
        }
        Target::OpenAi(model) => {
            if matches!(model.as_str(), "gpt-6.2-sol" | "gpt-6.2-astra") && effort == Some("none") {
                return Err(DriverError::BuildRequest(
                    "gpt-6.2-* rejects reasoning_effort=none".into(),
                ));
            }
        }
    }
    Ok(effort)
}

fn normalize_effort(raw: &str) -> Result<&'static str, DriverError> {
    let value = raw.trim().to_ascii_lowercase();
    if let Ok(budget) = value.parse::<u32>() {
        return Ok(reasoning_effort_from_budget(budget));
    }
    match value.as_str() {
        "none" => Ok("none"),
        "minimal" => Ok("low"),
        "low" => Ok("low"),
        "medium" => Ok("medium"),
        "high" => Ok("high"),
        "xhigh" => Ok("xhigh"),
        "max" => Ok("max"),
        _ => Err(DriverError::BuildRequest(format!(
            "unsupported reasoning_effort '{raw}' for flovia"
        ))),
    }
}

fn reject_unsupported(request: &UnifiedRequest) -> Result<(), DriverError> {
    let bad = |name: &str| {
        Err(DriverError::BuildRequest(format!(
            "parameter '{name}' is not supported by flovia"
        )))
    };
    if request
        .temperature
        .is_some_and(|v| (v - 1.0).abs() > f32::EPSILON)
    {
        return bad("temperature");
    }
    if request
        .top_p
        .is_some_and(|v| (v - 1.0).abs() > f32::EPSILON)
    {
        return bad("top_p");
    }
    if request.top_k.is_some() {
        return bad("top_k");
    }
    if request.n.is_some_and(|v| v != 1) {
        return bad("n");
    }
    if request.stop.is_some() {
        return bad("stop");
    }
    if request
        .presence_penalty
        .is_some_and(|v| v.abs() > f32::EPSILON)
    {
        return bad("presence_penalty");
    }
    if request
        .frequency_penalty
        .is_some_and(|v| v.abs() > f32::EPSILON)
    {
        return bad("frequency_penalty");
    }
    if request.logit_bias.is_some() {
        return bad("logit_bias");
    }
    if request.seed.is_some() {
        return bad("seed");
    }
    if request.tools.as_ref().is_some_and(|v| !v.is_empty()) {
        return Err(DriverError::BuildRequest(
            "native tool calling is not supported by Flovia MCP text tools".into(),
        ));
    }
    if request.tool_choice.is_some() {
        return Err(DriverError::BuildRequest(
            "native tool calling is not supported by Flovia MCP text tools".into(),
        ));
    }
    if request.parallel_tool_calls.is_some() {
        return bad("parallel_tool_calls");
    }
    if request.response_format.is_some() {
        return bad("response_format");
    }
    if request.logprobs == Some(true) {
        return bad("logprobs");
    }
    if request.top_logprobs.is_some() {
        return bad("top_logprobs");
    }
    if request.stream_options.is_some() {
        return bad("stream_options");
    }
    if request.modalities.as_ref().is_some_and(|v| !v.is_empty()) {
        return bad("modalities");
    }
    if request.audio.is_some() {
        return bad("audio");
    }
    if request.prediction.is_some() {
        return bad("prediction");
    }
    if request.web_search_options.is_some() {
        return bad("web_search_options");
    }
    if request.verbosity.is_some() {
        return bad("verbosity");
    }
    Ok(())
}

fn render_input(
    messages: &[Message],
    openai: bool,
) -> Result<(Option<String>, String), DriverError> {
    let mut instructions: Vec<String> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    for message in messages {
        if message.tool_calls.is_some() || message.function_call.is_some() {
            return Err(DriverError::BuildRequest(
                "tool calls are not supported by flovia".into(),
            ));
        }
        let text = text_content(message.content.as_ref())?;
        match message.role {
            Role::System | Role::Developer => {
                if openai {
                    if !text.is_empty() {
                        instructions.push(text);
                    }
                } else {
                    lines.push(format!("system: {text}"));
                }
            }
            Role::User => lines.push(format!("user: {text}")),
            Role::Assistant => lines.push(format!("assistant: {text}")),
            Role::Tool => {
                return Err(DriverError::BuildRequest(
                    "tool messages are not supported by flovia".into(),
                ));
            }
        }
    }
    if lines.is_empty() {
        return Err(DriverError::BuildRequest(
            "messages must contain at least one user or assistant message".into(),
        ));
    }
    let instructions = if instructions.is_empty() {
        None
    } else {
        Some(instructions.join("\n\n"))
    };
    Ok((instructions, lines.join("\n")))
}

fn text_content(content: Option<&Value>) -> Result<String, DriverError> {
    match content {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(Value::Array(parts)) => {
            let mut out = String::new();
            for part in parts {
                match part.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(text) = part.get("text").and_then(Value::as_str) {
                            out.push_str(text);
                        }
                    }
                    _ => {
                        return Err(DriverError::BuildRequest(
                            "only text message content is supported by flovia".into(),
                        ));
                    }
                }
            }
            Ok(out)
        }
        _ => Err(DriverError::BuildRequest(
            "unsupported message content shape for flovia".into(),
        )),
    }
}

fn ensure_input_size(input: &str, max: usize, name: &str) -> Result<(), DriverError> {
    if input.len() > max {
        return Err(DriverError::BuildRequest(format!(
            "{name} exceeds {max} bytes for flovia"
        )));
    }
    Ok(())
}

fn operation_id(request: &UnifiedRequest) -> Result<String, DriverError> {
    if let Some(metadata) = request.metadata.as_ref() {
        for key in ["operation_id", "idempotency_key", "idempotency-key"] {
            if let Some(value) = metadata.get(key) {
                let value = value.as_str().ok_or_else(|| {
                    DriverError::BuildRequest(format!("metadata.{key} must be a string"))
                })?;
                if !valid_operation_id(value) {
                    return Err(DriverError::BuildRequest(format!(
                        "metadata.{key} must be 8-128 characters of A-Z a-z 0-9 _ . : -"
                    )));
                }
                return Ok(value.to_string());
            }
        }
    }
    Ok(format!("hr-{}", Uuid::new_v4()))
}

fn valid_operation_id(value: &str) -> bool {
    (8..=128).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
}

fn conversation_id(request: &UnifiedRequest) -> Option<String> {
    let value = request
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.get("conversation_id"))
        .and_then(Value::as_str)
        .or(request.session_id.as_deref())?;
    let value = value.trim();
    if value.is_empty() || value.len() > 128 {
        None
    } else {
        Some(value.to_string())
    }
}

// ─── Model catalog ──────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ToolModality {
    Text,
    Image,
    Speech,
    Video,
}

fn tool_schema(tool: &Value) -> &Value {
    tool.get("inputSchema").unwrap_or(&Value::Null)
}

/// Classify a Flovia MCP tool by its input schema, then by name. Data-query
/// tools (search, quote, …) expose none of these generation markers and are
/// intentionally not catalogued.
fn tool_modality(tool: &Value) -> Option<ToolModality> {
    let name = tool_name(tool)?;
    let props = tool_schema(tool)
        .get("properties")
        .and_then(Value::as_object);
    if props.is_some_and(|props| props.contains_key("voice")) {
        return Some(ToolModality::Speech);
    }
    if props.is_some_and(|props| props.contains_key("seconds") || props.contains_key("duration")) {
        return Some(ToolModality::Video);
    }
    if props
        .is_some_and(|props| props.contains_key("image_size") || props.contains_key("num_images"))
    {
        return Some(ToolModality::Image);
    }
    if is_text_tool(Some(name)) {
        return Some(ToolModality::Text);
    }
    if name.contains("speech") {
        return Some(ToolModality::Speech);
    }
    if name.contains("video") {
        return Some(ToolModality::Video);
    }
    if name.contains("image") || props.is_some_and(|props| props.contains_key("prompt")) {
        return Some(ToolModality::Image);
    }
    None
}

/// Model enums live either at the tool root or under the OpenAI tool request.
fn model_enum(schema: &Value) -> Vec<String> {
    let mut models = enum_at(schema, "/properties/model/enum");
    models.extend(enum_at(schema, "/properties/request/properties/model/enum"));
    models
}

fn models_from_tools(tools: &[Value]) -> Vec<UpstreamModel> {
    let mut models = Vec::new();
    for tool in tools {
        let Some(name) = tool_name(tool) else {
            continue;
        };
        // Runway exposes image and video generation from the same tool.
        if name == "flovia_runway" {
            for model in ["gen4_image", "gen4.5"] {
                models.push(media_model(model));
            }
            continue;
        }
        let Some(modality) = tool_modality(tool) else {
            continue;
        };
        let advertised = model_enum(tool_schema(tool));
        let names = if advertised.is_empty() {
            fallback_models(name)
        } else {
            advertised
        };
        for model in names {
            match modality {
                ToolModality::Text => {
                    let (max_output, reasoning, context) = text_meta(name, &model);
                    models.push(text_model(&model, max_output, reasoning, context));
                }
                ToolModality::Image | ToolModality::Speech | ToolModality::Video => {
                    models.push(media_model(&model));
                }
            }
        }
    }
    let mut seen = HashSet::new();
    models.retain(|model| seen.insert(model.name.clone()));
    models
}

/// Compile-time fallback only when an upstream schema stops advertising its
/// enum; the live enum always wins.
fn fallback_models(tool: &str) -> Vec<String> {
    match tool {
        "flovia_minimax" => vec!["MiniMax-M3.1-Flash".into(), "MiniMax-M3".into()],
        "flovia_venice" => vec!["z-ai-glm-5-3-flash".into()],
        "flovia_openai" => vec![
            "gpt-6-luna".into(),
            "gpt-6.1-terra".into(),
            "gpt-6.2-sol".into(),
            "gpt-6.2-astra".into(),
        ],
        "flovia_minimax_image" => vec!["minimax-h3-image".into()],
        "flovia_minimax_video" => vec!["minimax-h3-video".into()],
        "flovia_minimax_speech" => vec!["speech-2.8-turbo".into(), "speech-2.8-hd".into()],
        "flovia_elevenlabs" => vec!["eleven_multilingual_v2".into()],
        _ => Vec::new(),
    }
}

fn text_meta(tool: &str, model: &str) -> (Option<i64>, Option<bool>, Option<i64>) {
    match tool {
        "flovia_minimax" => (
            Some(MINIMAX_MAX_OUTPUT as i64),
            Some(model == "MiniMax-M3.1-Flash"),
            None,
        ),
        "flovia_openai" => (Some(OPENAI_MAX_OUTPUT as i64), Some(true), Some(64_000)),
        _ => (None, None, None),
    }
}

fn media_model(name: &str) -> UpstreamModel {
    UpstreamModel {
        name: name.to_string(),
        display_name: Some(display_name(name)),
        context_window: None,
        max_output_tokens: None,
        supports_image: None,
        reasoning: None,
        price_input_per_1m_usd: None,
        price_output_per_1m_usd: None,
    }
}

fn text_model(
    name: &str,
    max_output_tokens: Option<i64>,
    reasoning: Option<bool>,
    context_window: Option<i64>,
) -> UpstreamModel {
    UpstreamModel {
        name: name.to_string(),
        display_name: Some(display_name(name)),
        context_window,
        max_output_tokens,
        supports_image: Some(false),
        reasoning,
        price_input_per_1m_usd: None,
        price_output_per_1m_usd: None,
    }
}

fn display_name(name: &str) -> String {
    match name {
        "MiniMax-M3.1-Flash" => "MiniMax M3.1 Flash".into(),
        "MiniMax-M3" => "MiniMax M3".into(),
        "z-ai-glm-5-3-flash" => "Venice GLM 5.3 Flash".into(),
        "gpt-6-luna" => "GPT-6 Luna".into(),
        "gpt-6.1-terra" => "GPT-6.1 Terra".into(),
        "gpt-6.2-sol" => "GPT-6.2 Sol".into(),
        "gpt-6.2-astra" => "GPT-6.2 Astra".into(),
        "minimax-h3-image" => "MiniMax H3 Image".into(),
        "minimax-h3-video" => "MiniMax H3 Video".into(),
        "speech-2.8-turbo" => "MiniMax Speech 2.8 Turbo".into(),
        "speech-2.8-hd" => "MiniMax Speech 2.8 HD".into(),
        "eleven_multilingual_v2" => "ElevenLabs Multilingual v2".into(),
        "gen4_image" => "Runway Gen-4 Image".into(),
        "gen4.5" => "Runway Gen-4.5".into(),
        other => other.to_string(),
    }
}

fn tool_name(tool: &Value) -> Option<&str> {
    tool.get("name").and_then(Value::as_str)
}

fn is_text_tool(name: Option<&str>) -> bool {
    matches!(
        name,
        Some("flovia_minimax" | "flovia_venice" | "flovia_openai")
    )
}

fn enum_at(schema: &Value, pointer: &str) -> Vec<String> {
    schema
        .pointer(pointer)
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

// ─── MCP wire ───────────────────────────────────────────────────────────────

struct RpcOutcome {
    result: Value,
    request_id: Option<String>,
}

async fn mcp_rpc(
    client: &reqwest::Client,
    credential: &ChannelCredential,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<RpcOutcome, DriverError> {
    let url = mcp_url(&credential.base_url);
    let mut builder = client
        .post(url.as_str())
        .timeout(timeout)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(
            reqwest::header::ACCEPT,
            "application/json, text/event-stream",
        )
        .header("MCP-Protocol-Version", MCP_PROTOCOL_VERSION)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params,
        }));
    if !credential.api_key.trim().is_empty() {
        builder = builder.bearer_auth(credential.api_key.trim());
    }
    let user_agent = credential.user_agent.trim();
    if !user_agent.is_empty() {
        builder = builder.header(reqwest::header::USER_AGENT, user_agent);
    }

    let response = builder.send().await.map_err(|error| {
        DriverError::Transport(format!("Flovia MCP {method} request failed: {error}"))
    })?;
    let status = response.status();
    let request_id = response
        .headers()
        .get("cf-ray")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let retry_after = parse_retry_after(response.headers());
    let body = response.text().await.map_err(|error| {
        DriverError::Transport(format!("Flovia MCP {method} body failed: {error}"))
    })?;

    if !status.is_success() {
        let message = json_message(&body)
            .unwrap_or_else(|| format!("Flovia MCP returned HTTP {}", status.as_u16()));
        return Err(upstream_error(
            status.as_u16(),
            message,
            http_code(status.as_u16()),
            None,
            request_id,
            retry_after,
        ));
    }

    let envelope = parse_rpc_body(&body)?;
    if let Some(error) = envelope.get("error") {
        return Err(jsonrpc_error(error, request_id));
    }
    let result = envelope.get("result").cloned().ok_or_else(|| {
        DriverError::ParseResponse(format!("Flovia MCP {method} response missing result"))
    })?;
    Ok(RpcOutcome { result, request_id })
}

fn mcp_url(base: &str) -> String {
    let base = base.trim().trim_end_matches('/');
    if base.is_empty() {
        DEFAULT_BASE.to_string()
    } else if base.ends_with("/mcp") {
        base.to_string()
    } else {
        format!("{base}/mcp")
    }
}

fn parse_rpc_body(body: &str) -> Result<Value, DriverError> {
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        if value.get("jsonrpc").is_some() {
            return Ok(value);
        }
    }
    for block in body.split("\n\n") {
        let data = block
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .map(str::trim_start)
            .collect::<Vec<_>>()
            .join("\n");
        if data.is_empty() {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<Value>(&data) {
            if value.get("jsonrpc").is_some() {
                return Ok(value);
            }
        }
    }
    Err(DriverError::ParseResponse(
        "Flovia MCP response was not JSON or a JSON-RPC SSE event".into(),
    ))
}

fn tool_json(result: &Value) -> Option<Value> {
    if let Some(structured) = result.get("structuredContent") {
        if structured.is_object() {
            return Some(structured.clone());
        }
    }
    for item in result.get("content")?.as_array()? {
        if item.get("type").and_then(Value::as_str) == Some("text") {
            if let Some(text) = item.get("text").and_then(Value::as_str) {
                if let Ok(value) = serde_json::from_str::<Value>(text) {
                    return Some(value);
                }
            }
        }
    }
    None
}

fn jsonrpc_error(error: &Value, request_id: Option<String>) -> DriverError {
    let code = error.get("code").and_then(Value::as_i64).unwrap_or(-32603);
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("Flovia MCP JSON-RPC error")
        .to_string();
    let (status, slug) = match code {
        -32602 => (404, "tool_not_found"),
        -32601 => (501, "method_not_found"),
        -32600 => (400, "invalid_request"),
        _ => (502, "jsonrpc_error"),
    };
    upstream_error(
        status,
        message,
        slug,
        Some(json!({"jsonrpc_error": error})),
        request_id,
        None,
    )
}

fn refusal_error(business: &Value, request_id: Option<String>) -> DriverError {
    let explanation = business.get("explanation").cloned().unwrap_or(Value::Null);
    let code = explanation
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("flovia_refusal")
        .to_string();
    let message = explanation
        .get("meaning")
        .and_then(Value::as_str)
        .unwrap_or("Flovia refused the request")
        .to_string();
    let status = refusal_status(&code);
    let retry_after = business
        .get("retry_after_seconds")
        .and_then(Value::as_u64)
        .map(|value| value.min(3600) as u32)
        .or_else(|| (code == "global_cap").then_some(GLOBAL_CAP_RETRY_AFTER));
    upstream_error(
        status,
        message,
        &code,
        Some(business.clone()),
        request_id,
        retry_after,
    )
}

fn refusal_status(code: &str) -> u16 {
    match code {
        "invalid_body"
        | "invalid_operation_id"
        | "secret_in_input"
        | "invalid_input_count"
        | "request_blocked"
        | "invalid_request"
        | "invalid_json"
        | "invalid_field" => 400,
        "operation_conflict" => 409,
        "body_too_large" => 413,
        "openai_access_required"
        | "service_off"
        | "provider_not_allowed"
        | "consent_missing"
        | "elevenlabs_terms_required" => 403,
        "free_only_exhausted" | "key_cap_reached" => 402,
        "global_cap"
        | "too_many_in_parallel"
        | "parallel_limit_free"
        | "model_busy"
        | "rate_limited"
        | "upstream_rate_limited"
        | "day_cap" => 429,
        "answer_expired" | "answer_unavailable" | "answer_delivery_denied" => 410,
        "upstream_unavailable"
        | "generation_unsent"
        | "relay_internal_error"
        | "busy"
        | "capacity_or_credit_limit"
        | "count_unavailable"
        | "safety_check_unavailable"
        | "openai_not_configured" => 503,
        "upstream_unknown" | "generation_unknown" | "record_unavailable" | "generation_pending" => {
            504
        }
        _ => 502,
    }
}

fn upstream_error(
    status: u16,
    message: String,
    code: &str,
    raw_error: Option<Value>,
    request_id: Option<String>,
    retry_after: Option<u32>,
) -> DriverError {
    DriverError::Upstream {
        status,
        message,
        error_type: match status {
            401 => "authentication_error".into(),
            403 => "permission_error".into(),
            400 | 409 | 413 => "invalid_request_error".into(),
            _ => "api_error".into(),
        },
        param: None,
        code: Some(code.to_string()),
        raw_error: raw_error.map(Box::new),
        request_id: request_id.map(Box::new),
        retry_after,
    }
}

fn http_code(status: u16) -> &'static str {
    match status {
        401 => "unauthorized",
        403 => "forbidden",
        404 => "not_found",
        429 => "rate_limited",
        _ => "upstream_http_error",
    }
}

fn json_message(body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    value
        .get("message")
        .or_else(|| value.get("error"))
        .and_then(Value::as_str)
        .map(|message| message.chars().take(500).collect())
}

fn parse_retry_after(headers: &reqwest::header::HeaderMap) -> Option<u32> {
    headers
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u32>().ok())
}

fn u32_of(value: Option<&Value>) -> u32 {
    value
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(u32::MAX as u64) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(role: &str, content: Value) -> Message {
        serde_json::from_value(json!({"role": role, "content": content})).expect("message")
    }

    #[test]
    fn mcp_url_normalizes_base() {
        assert_eq!(mcp_url(""), DEFAULT_BASE);
        assert_eq!(mcp_url("https://api.flovia.dev"), DEFAULT_BASE);
        assert_eq!(mcp_url("https://api.flovia.dev/"), DEFAULT_BASE);
        assert_eq!(mcp_url("https://api.flovia.dev/mcp"), DEFAULT_BASE);
        assert_eq!(mcp_url("https://api.flovia.dev/mcp/"), DEFAULT_BASE);
    }

    #[test]
    fn models_are_discovered_from_tool_schemas() {
        let tools = vec![
            json!({
                "name": "flovia_minimax",
                "inputSchema": {"type": "object", "properties": {"model": {"type": "string", "enum": ["MiniMax-M3.1-Flash", "MiniMax-M3"]}}}
            }),
            json!({
                "name": "flovia_venice",
                "inputSchema": {"type": "object", "properties": {}}
            }),
            json!({
                "name": "flovia_openai",
                "inputSchema": {"type": "object", "properties": {"request": {"type": "object", "properties": {"model": {"type": "string", "enum": ["gpt-6-luna", "gpt-6.1-terra"]}}}}}
            }),
            json!({"name": "flovia_status", "inputSchema": {"type": "object", "properties": {}}}),
        ];
        let models = models_from_tools(&tools);
        let names: Vec<&str> = models.iter().map(|model| model.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "MiniMax-M3.1-Flash",
                "MiniMax-M3",
                "z-ai-glm-5-3-flash",
                "gpt-6-luna",
                "gpt-6.1-terra"
            ]
        );
        assert_eq!(models[0].max_output_tokens, Some(16_000));
        assert_eq!(models[0].reasoning, Some(true));
        assert_eq!(models[1].reasoning, Some(false));
        assert_eq!(models[3].max_output_tokens, Some(8_000));
        assert_eq!(models[3].context_window, Some(64_000));
    }

    #[test]
    fn media_tools_are_catalogued_and_data_tools_are_not() {
        let tools = vec![
            json!({
                "name": "flovia_fal",
                "inputSchema": {"type": "object", "properties": {
                    "prompt": {"type": "string"},
                    "image_size": {"type": "string"},
                    "model": {"type": "string", "enum": ["fal-ai/flux/schnell", "fal-ai/flux/dev"]}
                }}
            }),
            json!({
                "name": "flovia_minimax_image",
                "inputSchema": {"type": "object", "properties": {"prompt": {}, "size": {}}}
            }),
            json!({
                "name": "flovia_minimax_speech",
                "inputSchema": {"type": "object", "properties": {
                    "voice": {}, "text": {},
                    "model": {"type": "string", "enum": ["speech-2.8-turbo"]}
                }}
            }),
            json!({
                "name": "flovia_minimax_video",
                "inputSchema": {"type": "object", "properties": {"prompt": {}, "seconds": {}}}
            }),
            json!({
                "name": "flovia_runway",
                "inputSchema": {"type": "object", "properties": {"prompt": {}, "duration": {}}}
            }),
            json!({
                "name": "flovia_search",
                "inputSchema": {"type": "object", "properties": {"query": {}}}
            }),
        ];
        let models = models_from_tools(&tools);
        let names: Vec<&str> = models.iter().map(|model| model.name.as_str()).collect();
        for expected in [
            "fal-ai/flux/schnell",
            "fal-ai/flux/dev",
            "minimax-h3-image",
            "speech-2.8-turbo",
            "minimax-h3-video",
            "gen4_image",
            "gen4.5",
        ] {
            assert!(names.contains(&expected), "missing model {expected}");
        }
        assert!(!names.contains(&"flovia_search"));
        assert!(tool_modality(&tools[5]).is_none());
    }

    #[test]
    fn render_input_keeps_system_for_minimax_and_separates_it_for_openai() {
        let messages = vec![
            message("system", json!("be concise")),
            message("user", json!("hello")),
            message("assistant", json!("hi")),
        ];
        let (instructions, input) = render_input(&messages, false).expect("minimax input");
        assert_eq!(instructions, None);
        assert_eq!(input, "system: be concise\nuser: hello\nassistant: hi");

        let (instructions, input) = render_input(&messages, true).expect("openai input");
        assert_eq!(instructions.as_deref(), Some("be concise"));
        assert_eq!(input, "user: hello\nassistant: hi");
    }

    #[test]
    fn render_input_rejects_non_text_parts() {
        let messages = vec![message(
            "user",
            json!([{"type": "image_url", "image_url": {"url": "https://example.invalid/x.png"}}]),
        )];
        assert!(render_input(&messages, false).is_err());
    }

    #[test]
    fn reasoning_effort_maps_budget_and_respects_targets() {
        let request = UnifiedRequest {
            reasoning_budget_tokens: Some(8192),
            ..Default::default()
        };
        assert_eq!(
            reasoning_effort(&request, &Target::OpenAi("gpt-6-luna".into())).unwrap(),
            Some("medium")
        );
        assert_eq!(
            reasoning_effort(&request, &Target::MiniMax("MiniMax-M3.1-Flash".into())).unwrap(),
            Some("medium")
        );

        let request = UnifiedRequest {
            reasoning_effort: Some("max".into()),
            ..Default::default()
        };
        assert_eq!(
            reasoning_effort(&request, &Target::OpenAi("gpt-6-luna".into())).unwrap(),
            Some("max")
        );

        let request = UnifiedRequest {
            reasoning_effort: Some("none".into()),
            ..Default::default()
        };
        assert_eq!(
            reasoning_effort(&request, &Target::OpenAi("gpt-6.1-terra".into())).unwrap(),
            Some("none")
        );
        assert!(reasoning_effort(&request, &Target::OpenAi("gpt-6.2-sol".into())).is_err());
        assert!(reasoning_effort(&request, &Target::MiniMax("MiniMax-M3.1-Flash".into())).is_err());

        let request = UnifiedRequest {
            reasoning_budget_tokens: Some(1024),
            ..Default::default()
        };
        assert!(reasoning_effort(&request, &Target::MiniMax("MiniMax-M3".into())).is_err());
        assert!(reasoning_effort(&request, &Target::Venice).is_err());
    }

    #[test]
    fn operation_id_accepts_metadata_and_rejects_invalid() {
        let request = UnifiedRequest {
            metadata: Some(json!({"operation_id": "hr-0123456789"})),
            ..Default::default()
        };
        assert_eq!(operation_id(&request).expect("valid op"), "hr-0123456789");

        let request = UnifiedRequest {
            metadata: Some(json!({"operation_id": "short"})),
            ..Default::default()
        };
        assert!(operation_id(&request).is_err());
    }

    #[test]
    fn generated_operation_id_matches_pattern() {
        let request = UnifiedRequest::default();
        let value = operation_id(&request).expect("generated op");
        assert!(valid_operation_id(&value));
    }
}
