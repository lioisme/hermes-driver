//! hermes-router-vendor-bilibili — 哔哩哔哩 Index-Translate 提供商驱动
//! (THORIUM_V1 D11;第八十九次业主令⑬)。
//!
//! **上游事实**(外部取证 2026-10-24,`bilibili/Index-Translate@main`
//! `inference/llm/call_api.py`,解析见 `docs/AUDIT_THORIUM_V1.md` §3.13):
//!   * 免费公共 **OpenAI 兼容** 端点 `https://index-translate.bilibili.com/v1`
//!     (`POST /chat/completions`;SSE 与 JSON 双态);
//!   * **无鉴权**(上游脚本 :292 明言 forwards without authentication)⇒
//!     `account_kinds = [Anonymous]` + `anonymous_credential`(空 Bearer);
//!   * 官方客户端恒发 `User-Agent: Index-Translate-Client/1.0`(:247-250);
//!   * 官方客户端**默认注入** `temperature=0` 且剥离 `<think>` 思考块
//!     (:235-246 + `strip_think`)—— 思考链会顶掉译文(上游官方注记)。
//!
//! **本驱动对齐官方客户端行为**(Q-10 A):
//!   * `temperature` 缺省 0.0(客户端未显式给时;官方脚本 :235-246 同形);
//!   * 响应侧剥离 `<think>…</think>` 思考块(= 官方 `strip_think` 同语义;
//!     `chat_template_kwargs.enable_thinking=false` 的 body 注入机制在 wire 层
//!     缺位 ⇒ 登记未清项,响应侧剥离达同效)。
//!
//! **无状态宪法**(CRAFT_V1 D3):零缓存零共享态;HTTP 用装配层注入 client。

use async_trait::async_trait;
use bytes::Bytes;
use futures::StreamExt;
use hermes_core_drivers::wire::{PhysicalModel, StreamHandle, UnifiedRequest, UnifiedResponse};
use hermes_core_drivers::{
    AccountKind, BuiltinEndpointSpec, BuiltinSpec, ChannelCredential, Driver, DriverCapabilities,
    DriverError, DriverManifest, DriverRegistration, DriverTag, Protocol, UpstreamModel,
    UserAgentPolicy,
};
use hermes_core_protocol_openai_completions::OpenAIDriver;

const BILIBILI_BASE: &str = "https://index-translate.bilibili.com/v1";
/// 官方客户端 UA(上游 call_api.py :247-250 恒发;指纹对齐)
const BILIBILI_UA: &str = "Index-Translate-Client/1.0";
/// 匿名凭据(免费公共端点无鉴权;Bearer 占位空值)
const ANONYMOUS_BEARER: &str = "";

static BUILTIN_ENDPOINTS: [BuiltinEndpointSpec; 1] = [BuiltinEndpointSpec {
    url: BILIBILI_BASE,
    protocols: &[Protocol::OpenAiCompletions],
    enabled_by_default: true,
    only_account_kind: None,
}];

static BUILTIN: BuiltinSpec = BuiltinSpec {
    endpoints: &BUILTIN_ENDPOINTS,
    user_agent: BILIBILI_UA,
    headers: &[],
    // THORIUM D11:自建/内网镜像兼容 ⇒ 种子语义(可维护)
    user_agent_by_model_family: &[],
    identity_headers: &[],
    anonymous_credential: Some(ANONYMOUS_BEARER),
    embedded: None,
    catalog_user_agent: Some(BILIBILI_UA),
    token_prefix_rule: None,
};

// NOBELIUM_V1 D2(第九十九次业主令①):原 `MODEL_SEEDS` 三枚常量全仓零消费点
// (既非快照也非目录兜底)= 死常量,已删除;模型事实只走官方目录端点。

/// THORIUM D11b:声明式客户端信封 —— 默认 body 参数(FillMissing)。
/// chat_template_kwargs 上行注入 = wire 级官方客户端对齐(响应侧 strip_think
/// 保留为第二道防线;MEITNERIUM_V1 D4/M20 起流式腿有帧级剥离对齐,本防线仍在)。
static CLIENT_ENVELOPE: hermes_core_drivers::ClientEnvelope = hermes_core_drivers::ClientEnvelope {
    tools: &[],
    force_stream: false,
    tool_merge: hermes_core_drivers::ToolMerge::FillMissing,
    body_order: &[],
    default_body: &[
        ("temperature", "0"),
        ("chat_template_kwargs", "{\"enable_thinking\":false}"),
    ],
    // SEABORGIUM D11/O-50 信封扩展位(bilibili 无 CLI 形状诉求 = 零声明)
    tools_raw: None,
    system_prompt: None,
};

const MANIFEST: DriverManifest = DriverManifest {
    driver_type: hermes_core_drivers::DriverType::OpenApi,
    error_signals: None,
    name: "bilibili",
    display_name: "Index-Translate",
    description: "哔哩哔哩 Index-Translate 免费公共翻译模型(无鉴权直连;官方客户端行为对齐)",
    tags: &[
        DriverTag::Open,
        DriverTag::Anonymous,
        DriverTag::PublicWelfare,
    ],
    website: Some("https://index-translate.bilibili.com"),
    account_kinds: &[AccountKind::Anonymous],
    protocols: &[Protocol::OpenAiCompletions],
    form_schema: &[],
    ignored_config_keys: &[],
    credential_schema: &[],
    built_in: Some(&BUILTIN),
    default_account_kind: Some("anonymous"),
    default_config: &[],
    egress_proxy_allowed: false,
    user_agent_policy: UserAgentPolicy::Driver,
    // LAWRENCIUM_V1 D4(令⑦ / 审计 LM-25):lobe 资产池有 `bilibiliindex`(梗图
    // 桌面客户端品牌);DriverIcon 解析序 = 模型方 > 服务方。
    icon_key: Some("bilibiliindex"),
    // THORIUM D11b(令⑬/T-thr-3 收口):官方客户端行为对齐上收为**声明式信封** —
    // 默认 body 参数(FillMissing):temperature 缺省 0 + chat_template_kwargs
    // .enable_thinking=false(上游官方脚本恒注入;思考链会顶掉译文)。
    // 客户端显式携带的键不覆盖(网关不覆写用户意图)。
    client_envelope: Some(&CLIENT_ENVELOPE),
    response_envelope: None,
    credential_acquisition: &[hermes_core_drivers::CredentialAcquisition::ApiKey],
    transport: None,
};

/// 哔哩哔哩驱动:单 openai-completions 薄腿 + 官方客户端行为对齐(温度缺省/剥 think)。
pub struct BilibiliDriver {
    openai: OpenAIDriver,
}

impl std::fmt::Debug for BilibiliDriver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BilibiliDriver")
    }
}

/// 官方 `strip_think` 同语义:剥 `<think>…</think>`(含未闭合尾块)。
/// 上游训练目标 = 直接出译文;CoT 出现即顶掉译文的防护(官方注记 :235-246)。
pub fn strip_think(text: &str) -> String {
    let s = if let Some(i) = text.find("</think>") {
        text[i + "</think>".len()..].to_string()
    } else {
        text.to_string()
    };
    s.strip_prefix("<think>").unwrap_or(&s).trim().to_string()
}

impl BilibiliDriver {
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            openai: OpenAIDriver::new(client),
        }
    }

    /// MEITNERIUM_V1 D4(M20/TG04):流式腿帧级 `<think>` 剥离 —— 非流式
    /// `strip_think` 的流式对齐(此前仅非流式生效,本文件顶部在册缺口)。
    ///
    /// 语义(官方 `strip_think` 的**开头块**形态 = 实测唯一形态:思考链顶掉
    /// 译文):跨帧状态机吞掉 `leading-ws + <think>…</think>` 整块,闭合标签
    /// 跨帧由整块积压兜住;未闭合(整响应即思考)在 256KiB 上限内按官方
    /// 「剥前缀」语义于流尽冲刷放行余文。与官方全量「首个闭合标签前全弃」
    /// 强语义的差 = 在册注记(该强语义要求全量缓冲,流式 TTFT 不可复现;
    /// 开头块之外的字面 `<think>` 文本照发)。
    ///
    /// 纪律:usage 槽 / 首字哨 / 追踪单号原样承继(Arc 共享,零计量丢失);
    /// 帧形(`data: {json}` + `[DONE]`)逐帧重组,非 JSON 载荷透传。
    /// 注记:`first_content` 哨按**上游**首内容帧置位 —— 思考块被吞时,客户端
    /// 可见首字可能晚于哨(TTFT 口径 = 上游首字,非剥离后首字)。
    fn wrap_think_strip(upstream: StreamHandle) -> StreamHandle {
        let StreamHandle {
            status,
            body,
            usage,
            upstream_request_id,
            first_content,
            passthrough,
        } = upstream;
        let mut sse = hermes_core_drivers::sse::SseSideParser::new();
        let mut stripper = ThinkStreamStripper::new();
        let stream_body = async_stream::try_stream! {
            let mut body = body;
            while let Some(chunk) = body.next().await {
                let bytes = chunk?;
                for payload in sse.feed_bytes(&bytes) {
                    if payload.data == "[DONE]" {
                        yield Bytes::from_static(b"data: [DONE]\n\n");
                        continue;
                    }
                    match serde_json::from_str::<serde_json::Value>(&payload.data) {
                        Ok(mut frame) => {
                            stripper.feed_frame(&mut frame);
                            yield Bytes::from(format!("data: {}\n\n", frame));
                        }
                        Err(_) => {
                            // 非 JSON 载荷(注释/心跳)原样透传
                            yield Bytes::from(format!("data: {}\n\n", payload.data));
                        }
                    }
                }
            }
            if let Some(payload) = sse.finish() {
                if payload.data == "[DONE]" {
                    yield Bytes::from_static(b"data: [DONE]\n\n");
                } else if let Ok(mut frame) = serde_json::from_str::<serde_json::Value>(&payload.data) {
                    stripper.feed_frame(&mut frame);
                    yield Bytes::from(format!("data: {}\n\n", frame));
                }
            }
            // 流已尽:按官方未闭合语义冲刷未决余文(剥前缀形态),余文包进
            // 标准 delta 帧形(它是**内容片段**,不是帧)
            let tail = stripper.finish();
            if !tail.is_empty() {
                let frame = serde_json::json!({
                    "choices": [{ "index": 0, "delta": { "content": tail }, "finish_reason": null }]
                });
                yield Bytes::from(format!("data: {}\n\n", frame));
            }
        };
        StreamHandle {
            status,
            body: Box::pin(stream_body),
            usage,
            upstream_request_id,
            first_content,
            // 帧被重写过 ⇒ 输出是 canonical chat 形,不是上游方言字节。
            passthrough: passthrough
                .filter(|p| *p != hermes_core_drivers::Protocol::OpenAiCompletions),
        }
    }
}

#[async_trait]
impl Driver for BilibiliDriver {
    fn manifest(&self) -> &'static DriverManifest {
        &MANIFEST
    }

    fn name(&self) -> &str {
        MANIFEST.name
    }

    fn capabilities(&self) -> DriverCapabilities {
        DriverCapabilities {
            list_models: true,
            // THORIUM D9 留痕:上游无任何计费面(免费公共端点)⇒ 诚实 false。
            query_balance: false,
        }
    }

    async fn invoke(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        request: &UnifiedRequest,
        egress: Protocol,
        policy: &hermes_core_drivers::OutboundPolicy,
    ) -> Result<UnifiedResponse, DriverError> {
        match egress {
            Protocol::OpenAiCompletions => {
                // THORIUM D11b:默认 body 参数经声明式信封注入(prepare_credential
                // 随凭据下传,协议层机械应用)⇒ 本驱动退回纯透传(零 clone)。
                let mut resp = self
                    .openai
                    .invoke(credential, physical_model, request, egress, policy)
                    .await?;
                // 响应侧剥 think(官方 strip_think 对齐;第二道防线)
                resp.content = strip_think(&resp.content);
                Ok(resp)
            }
            _ => Err(DriverError::Unsupported(
                "protocol is not implemented by vendor 'bilibili'".into(),
            )),
        }
    }

    async fn invoke_stream(
        &self,
        credential: &ChannelCredential,
        physical_model: &PhysicalModel,
        request: &UnifiedRequest,
        egress: Protocol,
        policy: &hermes_core_drivers::OutboundPolicy,
    ) -> Result<StreamHandle, DriverError> {
        match egress {
            Protocol::OpenAiCompletions => {
                let upstream = self
                    .openai
                    .invoke_stream(credential, physical_model, request, egress, policy)
                    .await?;
                Ok(Self::wrap_think_strip(upstream))
            }
            _ => Err(DriverError::Unsupported(
                "protocol is not implemented by vendor 'bilibili'".into(),
            )),
        }
    }

    async fn list_models(
        &self,
        credential: &ChannelCredential,
        policy: &hermes_core_drivers::OutboundPolicy,
    ) -> Result<Vec<UpstreamModel>, DriverError> {
        self.openai.list_models(credential, policy).await
    }
}

/// 官方 `strip_think` 的流式状态机(M20):四态 ——
/// `Hold`(等待首块判定:前导空白 + `<think>` 前缀演化)→ `InThink`(整块
/// 吞,积压待闭合)/ `Plain` / `Unclosed`(超限直通,官方「剥前缀」语义)。
struct ThinkStreamStripper {
    in_think: bool,
    plain: bool,
    unclosed: bool,
    pending: String,
}

const THINK_OPEN: &str = "<think>";
const THINK_CLOSE: &str = "</think>";
/// 未决缓冲上限(InThink 超限 = 未闭合尾块 ⇒ 转直通,防无界积压)。
const THINK_HOLDBACK_MAX: usize = 256 * 1024;

impl ThinkStreamStripper {
    fn new() -> Self {
        Self {
            in_think: false,
            plain: false,
            unclosed: false,
            pending: String::new(),
        }
    }

    /// 对单帧 `choices[0].delta.content` 就地剥离(跨帧状态)。
    fn feed_frame(&mut self, frame: &mut serde_json::Value) {
        let Some(content) = frame
            .pointer_mut("/choices/0/delta/content")
            .and_then(|v| v.take().as_str().map(str::to_string))
        else {
            return;
        };
        let out = self.feed(&content);
        if let Some(delta) = frame.pointer_mut("/choices/0/delta/content") {
            *delta = serde_json::Value::String(out);
        }
    }

    /// 文本增量 → 剥离后输出。
    fn feed(&mut self, text: &str) -> String {
        if self.unclosed || self.plain {
            return text.to_string();
        }
        self.pending.push_str(text);
        loop {
            if self.in_think {
                match self.pending.find(THINK_CLOSE) {
                    Some(i) => {
                        self.pending.drain(..i + THINK_CLOSE.len());
                        self.in_think = false;
                        continue;
                    }
                    None => {
                        if self.pending.len() > THINK_HOLDBACK_MAX {
                            // 未闭合尾块(整响应即思考):官方「剥前缀」语义 ⇒
                            // 已积压余文放行,后续增量直通
                            self.unclosed = true;
                            return std::mem::take(&mut self.pending);
                        }
                        // 继续积压等待闭合(内容暂吞)
                        return String::new();
                    }
                }
            }
            let probe = self.pending.trim_start();
            if probe.starts_with(THINK_OPEN) {
                // 开头块:前导空白 + `<think>` 一并吞(官方终态 trim,前导空白无意义)
                let ws = self.pending.len() - probe.len();
                self.pending.drain(..ws + THINK_OPEN.len());
                self.in_think = true;
                continue;
            }
            if probe.is_empty() || THINK_OPEN.starts_with(probe) {
                // 仍可能是 `<think>` 前缀演化(或纯前导空白):继续 hold
                if self.pending.len() > THINK_HOLDBACK_MAX {
                    self.plain = true;
                    return std::mem::take(&mut self.pending);
                }
                return String::new();
            }
            // 首字符非前缀演化路径 ⇒ 永久直通(零后续成本)
            self.plain = true;
            return std::mem::take(&mut self.pending);
        }
    }

    /// 流尽冲刷:未决余文原样交出(InThink = 已剥前缀的思考余文,官方未闭合
    /// 语义;Plain = 被 hold 的前缀演化文本)。
    fn finish(&mut self) -> String {
        std::mem::take(&mut self.pending)
    }
}

inventory::submit! {
    DriverRegistration {
        manifest: MANIFEST,
        build: |client| std::sync::Arc::new(BilibiliDriver::new(client)),
    }
}

// COBALT_V1 D11(V351):驱动自带五语 i18n(inventory 增量注册)。
inventory::submit! {
    hermes_core_drivers::DriverI18n {
        vendor: "bilibili",
        json: include_str!("../i18n.json"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hermes_core_drivers::wire::{ApiError, UsageSlot};

    // ── MEITNERIUM_V1 D4(M20):流式帧级 <think> 剥离 ─────────────────────────

    /// 跨帧开头块:闭合标签跨帧到达 ⇒ 整块吞,译文逐帧放行。
    #[test]
    fn think_block_spanning_frames_is_stripped() {
        let mut st = ThinkStreamStripper::new();
        assert_eq!(st.feed("<thi"), "");
        assert_eq!(st.feed("nk>思考"), "");
        assert_eq!(st.feed("中"), "");
        assert_eq!(st.feed("</th"), "");
        assert_eq!(st.feed("ink>译文A"), "译文A");
        assert_eq!(st.feed("译文B"), "译文B");
        assert_eq!(st.finish(), "");
    }

    /// 无思考块:首字符分歧即永久直通(零 hold-back 成本)。
    #[test]
    fn plain_content_passes_through_immediately() {
        let mut st = ThinkStreamStripper::new();
        assert_eq!(st.feed("你好"), "你好");
        assert_eq!(st.feed("<think>字面文本"), "<think>字面文本");
        assert_eq!(st.finish(), "");
    }

    /// 未闭合(整响应即思考):流尽冲刷按官方「剥前缀」语义放行余文。
    #[test]
    fn unclosed_block_flushes_post_prefix_content() {
        let mut st = ThinkStreamStripper::new();
        assert_eq!(st.feed("<think>整段都是思考"), "");
        assert_eq!(st.feed("继续思考"), "");
        assert_eq!(st.finish(), "整段都是思考继续思考");
    }

    /// 前导空白 + 开头块:空白一并吞(官方终态 trim)。
    #[test]
    fn leading_whitespace_before_think_is_swallowed() {
        let mut st = ThinkStreamStripper::new();
        assert_eq!(st.feed("  \n<think>x</think>译"), "译");
    }

    /// feed_frame 就地改写 delta.content;usage 帧与无 content 帧零触碰。
    #[test]
    fn feed_frame_touches_only_delta_content() {
        let mut st = ThinkStreamStripper::new();
        let mut frame = serde_json::json!({
            "choices": [{ "index": 0, "delta": { "content": "<think>x</think>译文" } }]
        });
        st.feed_frame(&mut frame);
        assert_eq!(frame.pointer("/choices/0/delta/content").unwrap(), "译文");
        let mut usage_frame = serde_json::json!({ "choices": [], "usage": { "total_tokens": 3 } });
        st.feed_frame(&mut usage_frame);
        assert_eq!(
            usage_frame,
            serde_json::json!({ "choices": [], "usage": { "total_tokens": 3 } })
        );
    }

    /// 流级 golden:wrap_think_strip 后帧形(`data: {json}` + `[DONE]`)重组,
    /// think 块消失、译文与 usage 帧保真。
    #[tokio::test]
    async fn wrap_think_strip_stream_golden() {
        let frames = vec![
            r#"{"id":"c1","choices":[{"index":0,"delta":{"role":"assistant"}}]}"#,
            r#"{"id":"c1","choices":[{"index":0,"delta":{"content":"<think>"}}]}"#,
            r#"{"id":"c1","choices":[{"index":0,"delta":{"content":"CoT 链</think>译文一段"}}]}"#,
            r#"{"id":"c1","choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}"#,
            r#"{"choices":[],"usage":{"prompt_tokens":7,"completion_tokens":9}}"#,
        ];
        let body = futures::stream::iter(
            frames
                .into_iter()
                .map(|f| Ok::<_, ApiError>(Bytes::from(format!("data: {f}\n\n")))),
        )
        .chain(futures::stream::once(async {
            Ok::<_, ApiError>(Bytes::from_static(b"data: [DONE]\n\n"))
        }));
        let upstream = StreamHandle {
            status: 200,
            body: Box::pin(body),
            usage: UsageSlot::default(),
            upstream_request_id: Some("req-m20".into()),
            first_content: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            passthrough: None,
        };
        let mut out = BilibiliDriver::wrap_think_strip(upstream);
        let mut text = String::new();
        while let Some(chunk) = out.body.next().await {
            text.push_str(std::str::from_utf8(&chunk.unwrap()).unwrap());
        }
        assert!(!text.contains("<think>"), "think 块必须消失: {text}");
        assert!(!text.contains("CoT 链"));
        assert!(text.contains("译文一段"));
        assert!(text.contains("\"finish_reason\":\"stop\""));
        assert!(text.contains("\"prompt_tokens\":7"));
        assert!(text.contains("data: [DONE]"));
        assert_eq!(out.upstream_request_id.as_deref(), Some("req-m20"));
    }

    #[test]
    fn manifest_declares_anonymous_free_endpoint() {
        let builtin = MANIFEST.built_in.expect("bilibili must be built-in");
        assert_eq!(builtin.endpoints.len(), 1);
        assert_eq!(builtin.endpoints[0].url, BILIBILI_BASE);
        assert!(builtin.endpoints[0].enabled_by_default);
        assert!(builtin.endpoints[0]
            .protocols
            .contains(&Protocol::OpenAiCompletions));
        assert_eq!(MANIFEST.account_kinds, &[AccountKind::Anonymous]);
        assert_eq!(MANIFEST.default_account_kind, Some("anonymous"));
        assert_eq!(builtin.user_agent, BILIBILI_UA);
        assert!(builtin.anonymous_credential.is_some());
    }

    #[test]
    fn capabilities_declare_no_balance_for_free_endpoint() {
        // 免费公共端点零计费面 ⇒ 诚实 false(声明 = 实现;V192)
        let driver = BilibiliDriver::new(reqwest::Client::new());
        assert!(driver.capabilities().list_models);
        assert!(!driver.capabilities().query_balance);
        assert_eq!(driver.name(), "bilibili");
    }

    /// THORIUM D11b:默认 body 参数 = 声明式信封(FillMissing;wire 级注入)。
    #[test]
    fn client_envelope_declares_official_defaults() {
        let env = MANIFEST
            .client_envelope
            .expect("bilibili declares envelope");
        assert!(env.default_body.iter().any(|(k, v)| {
            *k == "chat_template_kwargs" && v.contains("enable_thinking") && v.contains("false")
        }));
        assert!(env
            .default_body
            .iter()
            .any(|(k, v)| *k == "temperature" && *v == "0"));
        // FillMissing 语义:显式键胜出
        let mut body = serde_json::json!({ "temperature": 0.7, "model": "m" });
        env.apply_openai(&mut body, false);
        assert_eq!(body["temperature"], serde_json::json!(0.7));
        assert_eq!(
            body["chat_template_kwargs"]["enable_thinking"],
            serde_json::json!(false)
        );
        // 缺失键注入(temperature 缺席的另一 body)
        let mut body2 = serde_json::json!({ "model": "m" });
        env.apply_openai(&mut body2, false);
        assert_eq!(body2["temperature"], serde_json::json!(0));
        assert_eq!(
            body2["chat_template_kwargs"]["enable_thinking"],
            serde_json::json!(false)
        );
    }

    #[test]
    fn strip_think_matches_official_semantics() {
        // 官方 strip_think:取 </think> 之后;再剥未闭合前缀
        assert_eq!(strip_think("<think>reasoning</think>译文"), "译文");
        assert_eq!(strip_think("<think>部分"), "部分");
        assert_eq!(strip_think("直接译文"), "直接译文");
        assert_eq!(strip_think("  带空白  "), "带空白");
    }
}
