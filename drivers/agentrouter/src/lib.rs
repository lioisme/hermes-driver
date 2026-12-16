//! LIVERMORIUM_V1 D2 (WO-115):AgentRouter 厂商驱动(标准开放协议 · NewAPI 技术栈)。
//!
//! **UA 恒为编程类指纹(业主令①)**:上游客户端闸 2026-11-07 线路二 wire 实测 ——
//! 通用/浏览器/非编程类 UA 全腿 401 `unauthorized_client_error`,Cline 家族 UA
//! 放行(`/v1/models` 200 + `/v1/responses` 200)⇒ `UserAgentPolicy::Locked { value:
//! AGENTROUTER_UA }`(TG03 三档闭集;渠道/透传改写一律无效 = 装配期 `prepare_credential`
//! 恒覆写,opencode/gemini 双先例)。目录腿(`/v1/models`)同受闸 ⇒ `catalog_user_agent`
//! 同锁值(opencode 先例)。证据 = `docs/rust-audit/FINGERPRINT_BASELINE_V1.md`
//! agentrouter 行(业主指认 + 实测差异矩阵)。
//!
//! **协议收窄 openai-responses 单腿**:实测本账号模型(3 枚)对
//! `/v1/chat/completions` 回 `new_api_error`「请改用 /v1/responses」⇒ 协议集只声明
//! OpenAI Responses;出站编解码复用 `hermes-core-driver-support` 单点(C9/C10 不变量),
//! 驱动零 bespoke 传输、零 Driver 实现代码。
//!
//! **无状态宪法(CRAFT_V1 D3)**:零缓存、零共享可变态;HTTP 一律使用装配层注入 client。

use hermes_core_driver_support::{AnthropicAuth, VendorDriver, VendorSpec};
use hermes_core_drivers::{
    AccountKind, BuiltinEndpointSpec, BuiltinSpec, CatalogParser, CatalogSpec,
    CredentialAcquisition, DriverManifest, DriverRegistration, DriverTag, Protocol,
    UserAgentPolicy,
};

/// LIVERMORIUM D1 实测锁值(2026-11-07 线路二:`Cline/3.8.5` ⇒ `/v1/models` 200、
/// `/v1/responses` 200;`CLINE/…`/无版本串/通用 UA ⇒ 401)。改值须同批回填指纹台账
/// `docs/rust-audit/FINGERPRINT_BASELINE_V1.md`(对照日期 + 分歧状态)。
pub const AGENTROUTER_UA: &str = "Cline/3.8.5";

pub const MANIFEST: DriverManifest = DriverManifest {
    // UNHEXBIUM W9(令⑨):UA 恒锁(上游按 `Cline/<版本>` 放行)⇒ 语义属 agent2api
    // (锁定客户端身份,不支持切换),不再作 openapi 例外登记。
    driver_type: hermes_core_drivers::DriverType::AgentReverse,
    error_signals: None,
    name: "agentrouter",
    display_name: "AgentRouter",
    description: "AgentRouter 编程接入网关（NewAPI 栈，OpenAI Responses，API Key）",
    tags: &[DriverTag::Open],
    website: Some("https://agentrouter.org"),
    account_kinds: &[AccountKind::Key],
    // 手贴 API Key(无 OAuth/无铸造腿);两轴正交律 = 授权方式 ApiKey × 材料 api_key。
    credential_acquisition: &[CredentialAcquisition::ApiKey],
    // D1 wire 实测:completions 被 new_api_error 拒(/v1/responses 唯一 OpenAI 腿)。
    // UNBITRIUM_V1 D6(2026-11-13 实测):NewAPI 适配层 `/v1/messages` 亦 200
    // (Anthropic 信封)⇒ 双协议腿;其余入口方言经网关转换。
    protocols: &[Protocol::OpenAiResponses, Protocol::AnthropicMessages],
    form_schema: &[],
    ignored_config_keys: &[],
    credential_schema: &[],
    built_in: Some(&BUILTIN),
    default_account_kind: None,
    default_config: &[],
    // 公有 API-Key 驱动 —— 凭据级代理可用(契约 §B1-5 公有列;线路一经前置代理可达)。
    egress_proxy_allowed: true,
    // 业主令①:UA 指纹恒为编程类型(Locked 档,渠道/透传改写无效)。
    user_agent_policy: UserAgentPolicy::Locked {
        value: AGENTROUTER_UA,
    },
    // Lobe 池无 agentrouter 品牌资产 ⇒ 前端通用图标兜底(ICON_NA_ALLOWLIST,bai 先例)。
    icon_key: None,
    client_envelope: None,
    response_envelope: None,
    transport: None,
};

/// 模型目录活拉(OpenAI `GET /v1/models` data 形,D1 实测 200)。
pub static CATALOG: CatalogSpec = CatalogSpec::new("/models", CatalogParser::OpenAiData, None);

/// Q-2 业主拍板:两线均默认启用(海外线 + 中国大陆线;同账号双渠道分流/互备)。
/// 底座种入 channel_endpoints 后管理端仅可逐条启停,强制至少一条启用
/// (409 `builtin_endpoint_last_active`)。
static BUILTIN_ENDPOINTS: [BuiltinEndpointSpec; 2] = [
    // UNBITRIUM_V1 D6:线路一(agentrouter.org)本机直连不可达(LIVERMORIUM §6
    // 风险 1 持续在案)⇒ 默认停用、补证后启用(bai NOBELIUM D2 同尺);线路二默启。
    BuiltinEndpointSpec {
        url: "https://agentrouter.org/v1",
        protocols: &[Protocol::OpenAiResponses, Protocol::AnthropicMessages],
        enabled_by_default: false,
        only_account_kind: None,
    },
    BuiltinEndpointSpec {
        url: "https://ps.air-outer.com/v1",
        protocols: &[Protocol::OpenAiResponses, Protocol::AnthropicMessages],
        enabled_by_default: true,
        only_account_kind: None,
    },
];

static BUILTIN: BuiltinSpec = BuiltinSpec {
    endpoints: &BUILTIN_ENDPOINTS,
    // Locked 档下装配期恒覆写 cred.user_agent;此值同锁常量(逐字钉值单测在位)。
    user_agent: AGENTROUTER_UA,
    headers: &[],
    user_agent_by_model_family: &[],
    identity_headers: &[],
    anonymous_credential: None,
    embedded: None,
    // 上游客户端闸对 /v1/models 目录腿同样生效(D1 实测差异)⇒ 目录腿同锁值。
    catalog_user_agent: Some(AGENTROUTER_UA),
    token_prefix_rule: None,
};

pub static SPEC: VendorSpec = VendorSpec {
    manifest: &MANIFEST,
    catalog: Some(&CATALOG),
    catalog_snapshot: None,
    catalog_bespoke: false,
    // UNBITRIUM_V1 D6(2026-11-13 实测):上游对 `temperature` 恒 400
    // `Unsupported parameter`(gpt-5.6-sol/gpt-6-astra/gpt-6.1-sol 全腿)⇒
    // 声明式剥离(结构化字段 + raw_body 双剥),其余参数(store/prompt_cache_key/
    // tools/reasoning/metadata)全数接受。
    drop_request_params: &["temperature"],
    thinking_param: hermes_core_drivers::wire::ThinkingParam::PassThrough,
    anthropic_auth: AnthropicAuth::XApiKey,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// TG02 四维归类断言(指纹维):UA 恒为编程类指纹 —— Locked 档钉值是唯二出口,
    /// 渠道 UA / Passthrough 预填一律在装配期被恒覆写(底座 prepare_credential)。
    #[test]
    fn manifest_locks_coding_client_user_agent() {
        assert_eq!(
            MANIFEST.user_agent_policy,
            UserAgentPolicy::Locked {
                value: AGENTROUTER_UA
            }
        );
        let builtin = MANIFEST.built_in.expect("agentrouter must be built-in");
        assert_eq!(builtin.user_agent, AGENTROUTER_UA);
        assert_eq!(builtin.catalog_user_agent, Some(AGENTROUTER_UA));
        assert!(
            builtin.headers.is_empty(),
            "客户端闸仅查 UA(2026-11-07 实测),零恒发头"
        );
    }

    /// LIVERMORIUM Q-2:双线路(海外线 + 大陆线)均默启;≥1 启用守卫住底座。
    #[test]
    fn manifest_declares_two_builtin_endpoints_with_line_two_default_enabled() {
        let builtin = MANIFEST.built_in.expect("agentrouter must be built-in");
        assert_eq!(builtin.endpoints.len(), 2);
        assert_eq!(builtin.endpoints[0].url, "https://agentrouter.org/v1");
        assert_eq!(builtin.endpoints[1].url, "https://ps.air-outer.com/v1");
        // UNBITRIUM D6:线路一默认停用(直连不可达持续在案),线路二默启;
        // 双腿 = responses + anthropic(2026-11-13 wire 实测)。
        assert!(!builtin.endpoints[0].enabled_by_default);
        assert!(builtin.endpoints[1].enabled_by_default);
        for ep in builtin.endpoints {
            assert_eq!(
                ep.protocols,
                &[Protocol::OpenAiResponses, Protocol::AnthropicMessages]
            );
            assert_eq!(ep.only_account_kind, None);
        }
    }

    /// LIVERMORIUM D1 wire 实测:responses-only 单腿 + Key-only + ApiKey 手贴。
    #[test]
    fn manifest_declares_wire_set() {
        assert_eq!(
            MANIFEST.protocols,
            &[Protocol::OpenAiResponses, Protocol::AnthropicMessages]
        );
        assert_eq!(MANIFEST.account_kinds, &[AccountKind::Key]);
        assert_eq!(
            MANIFEST.credential_acquisition,
            &[CredentialAcquisition::ApiKey]
        );
    }
}

// COBALT_V1 D11(V351):驱动自带国际化资源(inventory 增量注册;五语 i18n.json 编译期嵌入)。
inventory::submit! {
    hermes_core_drivers::DriverI18n {
        vendor: "agentrouter",
        json: include_str!("../i18n.json"),
    }
}
