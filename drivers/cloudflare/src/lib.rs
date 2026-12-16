//! hermes-router-vendor-cloudflare — Cloudflare Workers AI 厂商驱动(FOUNDRY_V1 D5,需求 7)。
//!
//! **apikey + account_id 模板接入点**:Cloudflare Workers AI 的 OpenAI 兼容
//! 端点嵌在账户路径下(`/client/v4/accounts/{account_id}/ai/v1`),故接入点
//! URL 以**模板**声明(FOUNDRY_V1 D5:`BuiltinEndpointSpec.url` 承载 `{field}`
//! 占位)。PROTACTINIUM_V1 D1(令①):`account_id` 归属**凭证面**
//! (`credential_schema`,随用户凭证行走;调用期底座把凭证值提升到
//! `vendor_config` 根后解析模板;遗留实例 `config.account_id` 读序兼容 = 凭证
//! 值优先),不再是实例配置字段。
//!
//! **目录**:Workers AI 无动态 OpenAI `/models`(9Router 为 24 枚静态清单);
//! 按 PRISM_V1 D10 / FND-4 纪律 **禁内置静态清单** ⇒ `capabilities.list_models
//! = false` 诚实声明 + 409 `catalog_unsupported` + 管理员手添上游模型。
//!
//! **范围**:本期仅 llm chat 腿(openai-completions);图片腿(9Router
//! `imageConfig.baseUrl` 走独立 Run API)与 embedding 属另一协议,不纳入本期
//! (登记于任务书附录 A 置信度)。
//!
//! **无状态宪法(CRAFT_V1 D3)**:零缓存、零共享可变态;HTTP 一律使用装配层
//! 注入 client。

use async_trait::async_trait;
use hermes_core_drivers::wire::{PhysicalModel, StreamHandle, UnifiedRequest, UnifiedResponse};
use hermes_core_drivers::{
    AccountKind, BuiltinEndpointSpec, BuiltinSpec, ChannelCredential, Driver, DriverCapabilities,
    DriverError, DriverManifest, DriverRegistration, DriverTag, FieldKind, FieldSpec, Protocol,
    UpstreamModel, UserAgentPolicy,
};
use hermes_core_protocol_openai_completions::OpenAIDriver;

/// FOUNDRY_V1 D5:内置接入点 = 账户路径模板(`{account_id}` 由 vendor_config 解析)
const CLOUDFLARE_BASE_TEMPLATE: &str =
    "https://api.cloudflare.com/client/v4/accounts/{account_id}/ai/v1";

static BUILTIN_ENDPOINTS: [BuiltinEndpointSpec; 1] = [BuiltinEndpointSpec {
    url: CLOUDFLARE_BASE_TEMPLATE,
    protocols: &[Protocol::OpenAiCompletions],
    enabled_by_default: true,
    only_account_kind: None,
}];

static BUILTIN: BuiltinSpec = BuiltinSpec {
    endpoints: &BUILTIN_ENDPOINTS,
    user_agent: concat!("hermes-router-cloudflare/", env!("CARGO_PKG_VERSION")),
    headers: &[],
    // VANTAGE_V1 D5(REQ-03b):内置接入点管理员可维护位(缺省 false = 仅可启停;
    // 账户维度由用户凭证 account_id 承载(PROTACTINIUM D1 令①),管理员不手改 URL)
    // COPPER_V1 D3:指纹声明位(缺省空 = 零染色;分档 UA 与派生标识头按需声明)
    user_agent_by_model_family: &[],
    identity_headers: &[],
    anonymous_credential: None,
    embedded: None,
    catalog_user_agent: None,
    // FOUNDRY_V1 D3:令牌前缀归一声明位(缺省 = 不归一)
    token_prefix_rule: None,
};

const MANIFEST: DriverManifest = DriverManifest {
    driver_type: hermes_core_drivers::DriverType::OpenApi,
    // YTTRIUM_V1 D1.5(V235):零业务码声明(缺省形态;触发条件 = 生产证据成簇)
    error_signals: None,
    name: "cloudflare",
    display_name: "Cloudflare Workers AI",
    description: "Cloudflare Workers AI;account_id 模板接入点 + apikey 直传,无动态目录(手添模型)",
    tags: &[DriverTag::Open],
    website: Some("https://dash.cloudflare.com"),
    account_kinds: &[AccountKind::Key],
    protocols: &[Protocol::OpenAiCompletions],
    // PROTACTINIUM_V1 D1(令①):form_schema 归零 —— Account ID 是**账户身份
    // 材料**(与 API Key 同属一个 Cloudflare 账户),归属凭证面由每个用户随凭证
    // 提交,不再作为实例级明文配置共享。
    form_schema: &[],
    // ORION_V1 D3:无弃置键(遗留 config.account_id 读序兼容见 trait 声明注)
    ignored_config_keys: &[],
    // PROTACTINIUM_V1 D1(令①):account_id = 凭证字段(接入点 URL 模板
    // {account_id} 占位源;调用期由底座从用户凭证 oauth_meta 提升解析)
    credential_schema: &[
        FieldSpec::new("account_id", "Account ID", FieldKind::Text, true)
            .placeholder("例如 1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d")
            .help("Cloudflare 账户 ID(接入点 URL 模板 {account_id} 占位;控制台 Workers AI 页可见)"),
    ],
    built_in: Some(&BUILTIN),
    // FORGE_V1 D1/D2/D4:无账号类型维度;内置 UA 既有优先级
    default_account_kind: None,
    default_config: &[],
    // BOHRIUM_V1 D5(令⑤):公有 API-Key 驱动 —— 凭据级代理可用(契约 §B1-5 公有列)
    egress_proxy_allowed: true,
    user_agent_policy: UserAgentPolicy::Driver,
    // MOLYBDENUM_V1 D21:声明键 = 上游实名(Lobe 资产文件名 `cloudflare`)。旧值
    // "cloudflare-ai" 能出图只因当时把资产**改名**成 `cloudflareai.svg`(二次加工),
    // 全量池保留上游文件名 ⇒ 键必须自己对上实名,否则该厂商静默落兜底。
    icon_key: Some("cloudflare"),
    client_envelope: None,
    // FOUNDRY_V1 D3:响应信封声明位(缺省 = 零改写)
    response_envelope: None,
    // KRYPTON_V1 D4:凭据获取形态(缺省 = 手贴 API Key)
    credential_acquisition: &[hermes_core_drivers::CredentialAcquisition::ApiKey],
    // HAFNIUM_V1 D4:出站传输档(缺省 = 共享缺省 client)
    transport: None,
};

/// Cloudflare Workers AI 驱动:单 openai-completions 腿 + account_id 模板接入点。
pub struct CloudflareDriver {
    openai: OpenAIDriver,
}

impl std::fmt::Debug for CloudflareDriver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CloudflareDriver")
    }
}

impl CloudflareDriver {
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            openai: OpenAIDriver::new(client),
        }
    }

    // NOVA_V1 D4:出站协议 = 调用期 `egress` 形参(单协议厂商,防御臂显式拒绝)。
}

#[async_trait]
impl Driver for CloudflareDriver {
    fn manifest(&self) -> &'static DriverManifest {
        &MANIFEST
    }

    fn name(&self) -> &str {
        MANIFEST.name
    }

    fn capabilities(&self) -> DriverCapabilities {
        DriverCapabilities {
            // Workers AI 无 OpenAI 兼容 /models(9Router 为静态清单)—— 诚实声明
            // 不支持目录(禁静态清单,FND-4;409 catalog_unsupported + 手添模型)
            list_models: false,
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
                self.openai
                    .invoke(credential, physical_model, request, egress, policy)
                    .await
            }
            // manifest.protocols 已收窄为单协议;防御臂(API 层拦截越集)
            _ => Err(DriverError::Unsupported(
                "protocol is not implemented by vendor 'cloudflare'".into(),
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
                self.openai
                    .invoke_stream(credential, physical_model, request, egress, policy)
                    .await
            }
            _ => Err(DriverError::Unsupported(
                "protocol is not implemented by vendor 'cloudflare'".into(),
            )),
        }
    }

    async fn list_models(
        &self,
        _credential: &ChannelCredential,
        _policy: &hermes_core_drivers::OutboundPolicy,
    ) -> Result<Vec<UpstreamModel>, DriverError> {
        // 能力位 list_models=false ⇒ 底座前置 409 catalog_unsupported;此臂为防御
        Err(DriverError::Unsupported(
            "vendor 'cloudflare' does not expose a model catalog".into(),
        ))
    }
}

inventory::submit! {
    DriverRegistration {
        manifest: MANIFEST,
        build: |client| std::sync::Arc::new(CloudflareDriver::new(client)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_declares_account_id_template_endpoint() {
        // PROTACTINIUM_V1 D1(令①):account_id = **凭证字段**(credential_schema,
        // 随用户凭证行走),配置面 form_schema 归零;模板接入点 + 诚实无目录不变。
        assert!(MANIFEST.form_schema.is_empty());
        assert_eq!(MANIFEST.credential_schema.len(), 1);
        let f = &MANIFEST.credential_schema[0];
        assert_eq!(f.key, "account_id");
        assert!(f.required);
        assert!(matches!(f.kind, FieldKind::Text));

        let builtin = MANIFEST.built_in.expect("cloudflare must be built-in");
        assert_eq!(builtin.endpoints.len(), 1);
        assert!(builtin.endpoints[0].url.contains("{account_id}"));
        assert!(builtin.endpoints[0].enabled_by_default);
        assert_eq!(MANIFEST.account_kinds, &[AccountKind::Key]);
        assert_eq!(MANIFEST.protocols, &[Protocol::OpenAiCompletions]);
        assert_eq!(MANIFEST.icon_key, Some("cloudflare"));
        assert!(builtin.user_agent.starts_with("hermes-router-cloudflare/"));
    }

    #[test]
    fn template_resolves_account_id_from_vendor_config() {
        // 模板解析:account_id 取自 vendor_config;缺值保留占位(可视故障)
        let spec = &BUILTIN_ENDPOINTS[0];
        assert_eq!(
            spec.resolved_url(&serde_json::json!({ "account_id": "acct-9" })),
            "https://api.cloudflare.com/client/v4/accounts/acct-9/ai/v1"
        );
        assert!(spec
            .resolved_url(&serde_json::json!({}))
            .contains("{account_id}"));
    }

    #[test]
    fn driver_is_key_only_and_catalog_unsupported() {
        let driver = CloudflareDriver::new(reqwest::Client::new());
        assert_eq!(driver.name(), "cloudflare");
        // FND-4:诚实声明无目录(禁静态清单)
        assert!(!driver.capabilities().list_models);
        assert!(driver
            .fallback_base_url(&ChannelCredential::default())
            .is_none());
    }
}

// COBALT_V1 D11(V351):驱动自带国际化资源(inventory 增量注册;五语 i18n.json 编译期嵌入)。
inventory::submit! {
    hermes_core_drivers::DriverI18n {
        vendor: "cloudflare",
        json: include_str!("../i18n.json"),
    }
}
