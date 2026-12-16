//! UNBITRIUM_V1 D6(第一百二十四次业主令⑬):MOSS API 厂商驱动(mosi.cn)。
//!
//! 声明 = 实现:协议集 / 账号形态 / 凭据获取方式 / 目录来源全部静态声明;
//! 协议编解码与出站纪律由 `hermes-core-driver-support` 单点复用(C9/C10 不变量)。
//!
//! **wire 事实(2026-11-13 py 探针,业主 Key 实测;2026-11-18 UNTRITRIUM 批4 补探;
//! 2026-11-25 WO-150 T6 路由复探)**:
//! * OpenAI Chat Completions ✅(chat/tools/stream/temperature/`reasoning_content`);
//! * OpenAI Responses ✅ **原生官方形**(`output[].message/output_text`、
//!   `usage.input/output_tokens` + details、`status=completed`);
//! * Anthropic Messages ✅ **原生腿开放**(2026-11-25 探针:`POST /v1/messages`
//!   路由在册 —— 无凭据 403 与 `/v1/chat/completions` 同形,`/anthropic/*` 404;
//!   2026-11-13 旧探针 400 = 当时报文形态问题,非路由缺失;业主令⑥ 指名要求);
//! * Gemini ❌ 404 ⇒ 其余入口方言由网关协议转换覆盖
//!   (业主令②「无原生协议时走专业的协议转换实现」);
//! * 多模态 ✅:`moss-vl-1.0` 接受 `image_url`(data URL)部件;语音族
//!   (tts/transcribe/speech)经同一 OpenAI 形目录在册;
//! * 采样参数全数接受(`temperature` 实测 200);
//! * **思考禁用档不支持**(UNTRITRIUM 批4 生产取证 + 2026-11-18 实弹复证):
//!   `thinking:{"type":"disabled"}`(GLM/zai 方言,raw 直传)⇒ 400
//!   `Nex does not support disabling thinking`(7 天生产 3316 行 = 失败第一大桶);
//!   `enable_thinking:false` 与 `reasoning_effort:"none"` 上游**无视**(200,照常思考)
//!   ⇒ 声明式剥离 `thinking` 键(`drop_request_params`;Nex 缺省恒思考,剥离后
//!   「想关关不掉」= 上游能力边界,诚实降级优于整调 400)。
//!
//! **无状态宪法(CRAFT_V1 D3)**:零缓存、零共享可变态;HTTP 一律使用装配层注入 client。

use hermes_core_driver_support::{AnthropicAuth, VendorDriver, VendorSpec};
use hermes_core_drivers::{
    AccountKind, BuiltinEndpointSpec, BuiltinSpec, CatalogParser, CatalogSpec,
    CredentialAcquisition, DriverManifest, DriverRegistration, DriverTag, Protocol,
    UserAgentPolicy,
};

pub const MANIFEST: DriverManifest = DriverManifest {
    driver_type: hermes_core_drivers::DriverType::OpenApi,
    // 标准开放协议 + 官方 OpenAI 信封(错误形状标准)⇒ 零业务码声明(缺省形态;
    // 触发条件 = 生产证据成簇,YTTRIUM_V1 D1.5)。
    error_signals: None,
    name: "moss",
    display_name: "MOSS",
    description: "MOSS API(mosi.cn):OpenAI Chat/Responses + Anthropic Messages 三协议,多模态(视觉/语音)与思考",
    tags: &[DriverTag::Open],
    website: Some("https://mosi.cn"),
    account_kinds: &[AccountKind::Key],
    // 手贴 API Key(`sk-` 形,`Authorization: Bearer` 直发)。
    credential_acquisition: &[CredentialAcquisition::ApiKey],
    // D6 wire 实测 + WO-150 T6 复探(业主令⑥):三协议腿(completions + responses
    // 原生 + anthropic-messages 原生,/v1/messages 路由在册);Gemini 无原生。
    protocols: &[
        Protocol::OpenAiCompletions,
        Protocol::OpenAiResponses,
        Protocol::AnthropicMessages,
    ],
    form_schema: &[],
    ignored_config_keys: &[],
    credential_schema: &[],
    built_in: Some(&BUILTIN),
    default_account_kind: None,
    default_config: &[],
    // 公有 API-Key 驱动 —— 凭据级代理可用(契约 §B1-5 公有列)。
    egress_proxy_allowed: true,
    // 标准开放接入(无客户端指纹闸)⇒ Driver 档内置 UA(网络降级序纪律)。
    user_agent_policy: UserAgentPolicy::Driver,
    // Lobe 池无 moss 品牌资产 ⇒ 前端通用图标兜底(ICON_NA_ALLOWLIST,bai 先例)。
    icon_key: None,
    client_envelope: None,
    response_envelope: None,
    transport: None,
};

/// 模型目录活拉(OpenAI `GET /v1/models` data 形,D6 实测 200;15 模型含
/// 文本/视觉/语音族,`nex-n2.6` = 文本思考档)。
pub static CATALOG: CatalogSpec = CatalogSpec::new("/models", CatalogParser::OpenAiData, None);

/// 单接入点(业主令⑬给定 Base URL;无第二线路证据,禁造)。三协议同址
/// (anthropic-messages 腿 = `/v1/messages`,WO-150 T6 探针在册)。
static BUILTIN_ENDPOINTS: [BuiltinEndpointSpec; 1] = [BuiltinEndpointSpec {
    url: "https://api.mosi.cn/v1",
    protocols: &[
        Protocol::OpenAiCompletions,
        Protocol::OpenAiResponses,
        Protocol::AnthropicMessages,
    ],
    enabled_by_default: true,
    only_account_kind: None,
}];

static BUILTIN: BuiltinSpec = BuiltinSpec {
    endpoints: &BUILTIN_ENDPOINTS,
    user_agent: concat!("hermes-router-moss/", env!("CARGO_PKG_VERSION")),
    headers: &[],
    user_agent_by_model_family: &[],
    identity_headers: &[],
    anonymous_credential: None,
    embedded: None,
    catalog_user_agent: None,
    token_prefix_rule: None,
};

pub static SPEC: VendorSpec = VendorSpec {
    manifest: &MANIFEST,
    catalog: Some(&CATALOG),
    catalog_snapshot: None,
    catalog_bespoke: false,
    // D6 实测:`temperature` 200 接受 ⇒ 采样族零剥离;
    // UNTRITRIUM 批4(令⑪):`thinking` 键声明剥离 —— 上游禁用档 400(实弹探针
    // 2026-11-18),raw 直传体在 `VendorDriver::apply_param_policy` 双臂剥离。
    drop_request_params: &["thinking"],
    thinking_param: hermes_core_drivers::wire::ThinkingParam::Drop,
    // WO-150 T6(业主令⑥):anthropic-messages 腿鉴权 = Bearer(与 OpenAI 腿同
    // 一 Key 形态,`Authorization: Bearer sk-…` 直发;非官方 x-api-key 档)。
    anthropic_auth: AnthropicAuth::Bearer,
};

/// 构造驱动实例(装配层注入共享 HTTP client)。
pub fn new(client: reqwest::Client) -> VendorDriver {
    VendorDriver::new(&SPEC, client)
}

inventory::submit! {
    DriverRegistration {
        manifest: MANIFEST,
        build: |client| std::sync::Arc::new(VendorDriver::new(&SPEC, client)),
    }
}

inventory::submit! {
    hermes_core_drivers::DriverI18n {
        vendor: "moss",
        json: include_str!("../i18n.json"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// D6:双协议腿 + 单接入点 + Key-only 声明(声明 = 实现;wire 事实单测钉住)。
    #[test]
    fn manifest_declares_triple_native_protocols() {
        // WO-150 T6(业主令⑥):anthropic-messages 原生腿入集(三腿)。
        assert_eq!(
            MANIFEST.protocols,
            &[
                Protocol::OpenAiCompletions,
                Protocol::OpenAiResponses,
                Protocol::AnthropicMessages,
            ]
        );
        assert_eq!(MANIFEST.account_kinds, &[AccountKind::Key]);
        assert_eq!(
            MANIFEST.credential_acquisition,
            &[CredentialAcquisition::ApiKey]
        );
        let builtin = MANIFEST.built_in.expect("moss must be built-in");
        assert_eq!(builtin.endpoints.len(), 1);
        assert_eq!(builtin.endpoints[0].url, "https://api.mosi.cn/v1");
        assert!(builtin.endpoints[0].enabled_by_default);
        assert_eq!(
            builtin.endpoints[0].protocols,
            &[
                Protocol::OpenAiCompletions,
                Protocol::OpenAiResponses,
                Protocol::AnthropicMessages,
            ]
        );
    }

    /// D6 实测:`temperature` 被上游接受 ⇒ 采样族零剥离。
    /// UNTRITRIUM 批4(令⑪):`thinking` 禁用档上游 400 ⇒ 声明剥离(生产 3316 行)。
    /// UNHEXHEXIUM_V1 W8:剥离同时声明思考形态 Drop(跨协议路径联动清推理意图)。
    #[test]
    fn spec_declares_thinking_param_drop() {
        assert_eq!(SPEC.drop_request_params, &["thinking"]);
        assert_eq!(
            SPEC.thinking_param,
            hermes_core_drivers::wire::ThinkingParam::Drop
        );
    }

    /// 开放标签 + 可代理 + Driver 档 UA(无指纹闸;标准开放接入纪律)。
    #[test]
    fn manifest_is_open_and_proxy_capable() {
        assert_eq!(MANIFEST.tags, &[DriverTag::Open]);
        // 常量断言(闭集声明面):Driver 档内置 UA + 可代理。
        assert_eq!(MANIFEST.user_agent_policy, UserAgentPolicy::Driver);
        const { assert!(MANIFEST.egress_proxy_allowed) };
    }
}
