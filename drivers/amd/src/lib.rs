//! AMD 厂商驱动 — RADON_V1 D2(令①:24 家闭集之一;URANIUM_V1 D2 注释勘误)。
//!
//! 声明 = 实现:协议集 / 账号形态 / 凭据获取方式 / 目录来源全部静态声明;
//! 协议编解码与出站纪律由 `hermes-core-driver-support` 单点复用(C9/C10 不变量)。

use hermes_core_driver_support::{AnthropicAuth, VendorDriver, VendorSpec};
use hermes_core_drivers::{
    AccountKind, BuiltinEndpointSpec, BuiltinSpec, CatalogParser, CatalogSpec,
    CredentialAcquisition, DriverManifest, DriverRegistration, DriverTag, Protocol,
    UserAgentPolicy,
};

pub const MANIFEST: DriverManifest = DriverManifest {
    driver_type: hermes_core_drivers::DriverType::OpenApi,
    name: "amd",
    display_name: "AMD",
    description: "AMD 云端推理接入（OpenAI 兼容）",
    tags: &[DriverTag::Open, DriverTag::PublicWelfare],
    website: Some("https://developer.amd.com.cn"),
    account_kinds: &[AccountKind::Key],
    credential_acquisition: &[CredentialAcquisition::ApiKey],
    protocols: &[Protocol::OpenAiCompletions],
    form_schema: &[],
    ignored_config_keys: &[],
    credential_schema: &[],
    // LAWRENCIUM_V1 D4(令⑦ / 审计 LM-23):Base URL 声明**单机制** —— 本驱动从
    // `VendorSpec.default_base_url`(第二机制)迁入内置接入点(第一机制);
    // 迁移后 `Driver::default_base_url()` 单源 = manifest.built_in 首行。
    built_in: Some(&BUILTIN),
    default_account_kind: None,
    default_config: &[],
    // BOHRIUM_V1 D5(令⑤):公有 API-Key 驱动 —— 凭据级代理可用(契约 §B1-5 公有列)
    egress_proxy_allowed: true,
    user_agent_policy: UserAgentPolicy::Driver,
    icon_key: Some("amdradeoncloud"),
    client_envelope: None,
    response_envelope: None,
    transport: None,
    error_signals: None,
};

pub static CATALOG: CatalogSpec = CatalogSpec::new("/models", CatalogParser::OpenAiData, None);

static BUILTIN_ENDPOINTS: [BuiltinEndpointSpec; 1] = [BuiltinEndpointSpec {
    url: "https://developer.amd.com.cn/radeon/api/v1",
    protocols: &[Protocol::OpenAiCompletions],
    enabled_by_default: true,
    only_account_kind: None,
}];

static BUILTIN: BuiltinSpec = BuiltinSpec {
    endpoints: &BUILTIN_ENDPOINTS,
    user_agent: concat!("hermes-router-amd/", env!("CARGO_PKG_VERSION")),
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
    // UNBITRIUM_V1 D6:零参数剥离(缺省形态;声明位见 VendorSpec)
    drop_request_params: &[],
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

inventory::submit! {
    hermes_core_drivers::DriverI18n {
        vendor: "amd",
        json: include_str!("../i18n.json"),
    }
}
