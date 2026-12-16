//! NIHONIUM_V1 D7(WO-112 令②):魔搭 ModelScope 厂商驱动。
//!
//! 声明 = 实现:协议集 / 账号形态 / 凭据获取方式 / 目录来源全部静态声明;
//! 协议编解码与出站纪律由 `hermes-core-driver-support` 单点复用(C9/C10 不变量)。
//!
//! 凭据形态(业主令②点名):**纯 Access Token 直填**(`ms-` 前缀令牌,作为
//! `Authorization: Bearer` 直发)—— 这是本批唯一「可以仅仅实现 Token 提交方式」
//! 的驱动;无 OAuth/无回调/无刷新机械(参考实现 omniroute
//! `registry/modelscope/index.ts`:`authType: "apikey"`, `authHeader: "bearer"`,
//! `passthroughModels: true`;来源 = 同类网关 PR #1764 + 官方 API-Inference 文档,
//! 只读对照零复制)。凭据底层材料 = Token;授权方式 = Token 直填(两轴正交律见
//! `docs/TERMS.md`「授权方式 × 凭证材料」条目)。

use hermes_core_driver_support::{AnthropicAuth, VendorDriver, VendorSpec};
use hermes_core_drivers::{
    AccountKind, BuiltinEndpointSpec, BuiltinSpec, CatalogParser, CatalogSpec,
    CredentialAcquisition, DriverManifest, DriverRegistration, DriverTag, Protocol,
    UserAgentPolicy,
};

pub const MANIFEST: DriverManifest = DriverManifest {
    driver_type: hermes_core_drivers::DriverType::OpenApi,
    name: "modelscope",
    display_name: "魔搭 ModelScope",
    description: "魔搭社区模型推理接入（OpenAI 兼容，Access Token 直填）",
    tags: &[DriverTag::Open],
    website: Some("https://modelscope.cn"),
    account_kinds: &[AccountKind::Key],
    // 业主令②:纯 Access Token 直填 —— 手贴档(`is_paste()` = true),
    // 无 OAuth 注册(零铸造腿)。
    credential_acquisition: &[CredentialAcquisition::Token],
    protocols: &[Protocol::OpenAiCompletions],
    form_schema: &[],
    ignored_config_keys: &[],
    credential_schema: &[],
    built_in: Some(&BUILTIN),
    default_account_kind: None,
    default_config: &[],
    // 公有 API-Key 驱动 —— 凭据级代理可用(契约 §B1-5 公有列)
    egress_proxy_allowed: true,
    user_agent_policy: UserAgentPolicy::Driver,
    icon_key: Some("modelscope"),
    client_envelope: None,
    response_envelope: None,
    transport: None,
    error_signals: None,
};

/// 模型目录活拉(参考实现 `modelsUrl` = `/v1/models` passthrough;OpenAI data 形)。
pub static CATALOG: CatalogSpec = CatalogSpec::new("/models", CatalogParser::OpenAiData, None);

static BUILTIN_ENDPOINTS: [BuiltinEndpointSpec; 1] = [BuiltinEndpointSpec {
    url: "https://api-inference.modelscope.cn/v1",
    protocols: &[Protocol::OpenAiCompletions],
    enabled_by_default: true,
    only_account_kind: None,
}];

static BUILTIN: BuiltinSpec = BuiltinSpec {
    endpoints: &BUILTIN_ENDPOINTS,
    user_agent: concat!("hermes-router-modelscope/", env!("CARGO_PKG_VERSION")),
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
        vendor: "modelscope",
        json: include_str!("../i18n.json"),
    }
}
