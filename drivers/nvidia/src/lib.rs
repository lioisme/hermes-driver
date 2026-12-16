//! hermes-router-vendor-nvidia — NVIDIA NIM 厂商驱动(FOUNDRY_V1 D4,需求 7)。
//!
//! **轻量 apikey 直传**:单一 openai-completions 出口腿,内置接入点
//! `https://integrate.api.nvidia.com/v1`(NVIDIA 托管推理云);零 OAuth、
//! 零签名、零请求体特殊编码,复用 openai-completions 脚手架逐字节直传。
//!
//! **目录发现动态拉取**:`capabilities.list_models = true`,走 OpenAI 兼容
//! `GET /v1/models` 现拉 —— **禁内置静态模型清单**(PRISM_V1 D10 /
//! FOUNDRY FND-4:9Router 静态 11 枚清单不采纳;上游模型随时调整,驱动不
//! 得伪造上游能力)。
//!
//! **能力无关(VERTEX_V1 D1/V9)**:仅声明 llm chat 腿;9Router 声明的
//! tts/embedding 能力属另一协议,不纳入本期(登记于任务书附录 A 置信度)。
//!
//! **无状态宪法(CRAFT_V1 D3)**:零缓存、零共享可变态;HTTP 一律使用装配层
//! 注入 client。

use async_trait::async_trait;
use hermes_core_drivers::wire::{PhysicalModel, StreamHandle, UnifiedRequest, UnifiedResponse};
use hermes_core_drivers::{
    AccountKind, BuiltinEndpointSpec, BuiltinSpec, ChannelCredential, Driver, DriverCapabilities,
    DriverError, DriverManifest, DriverRegistration, DriverTag, Protocol, UpstreamModel,
    UserAgentPolicy,
};
use hermes_core_protocol_openai_completions::OpenAIDriver;

/// FOUNDRY_V1 D4:内置接入点 = NVIDIA 托管推理云(openai-completions 单腿)
const NVIDIA_BASE: &str = "https://integrate.api.nvidia.com/v1";

static BUILTIN_ENDPOINTS: [BuiltinEndpointSpec; 1] = [BuiltinEndpointSpec {
    url: NVIDIA_BASE,
    protocols: &[Protocol::OpenAiCompletions],
    enabled_by_default: true,
    only_account_kind: None,
}];

static BUILTIN: BuiltinSpec = BuiltinSpec {
    endpoints: &BUILTIN_ENDPOINTS,
    user_agent: concat!("hermes-router-nvidia/", env!("CARGO_PKG_VERSION")),
    headers: &[],
    // VANTAGE_V1 D5(REQ-03b):内置接入点管理员可维护位(缺省 false = 仅可启停)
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
    name: "nvidia",
    display_name: "NVIDIA NIM",
    description: "NVIDIA NIM 托管推理云;内置接入点 + apikey 直传,目录动态拉取 /v1/models",
    tags: &[DriverTag::Open, DriverTag::PublicWelfare],
    website: Some("https://build.nvidia.com"),
    account_kinds: &[AccountKind::Key],
    // FOUNDRY_V1 D4:openai-completions 单腿(9Router thinkingFormat="openai" 由
    // 脚手架默认信封承载,零特判)
    protocols: &[Protocol::OpenAiCompletions],
    // Base URL 属接入点池(渠道级),无 vendor_config 字段
    form_schema: &[],
    // ORION_V1 D3:无弃置键
    ignored_config_keys: &[],
    credential_schema: &[],
    built_in: Some(&BUILTIN),
    // FORGE_V1 D1/D2/D4:无账号类型维度;内置 UA 既有优先级;专属图标(9Router 资产)
    default_account_kind: None,
    default_config: &[],
    // BOHRIUM_V1 D5(令⑤):公有 API-Key 驱动 —— 凭据级代理可用(契约 §B1-5 公有列)
    egress_proxy_allowed: true,
    user_agent_policy: UserAgentPolicy::Driver,
    icon_key: Some("nvidia"),
    client_envelope: None,
    // FOUNDRY_V1 D3:响应信封声明位(缺省 = 零改写)
    response_envelope: None,
    // KRYPTON_V1 D4:凭据获取形态(缺省 = 手贴 API Key)
    credential_acquisition: &[hermes_core_drivers::CredentialAcquisition::ApiKey],
    // HAFNIUM_V1 D4:出站传输档(缺省 = 共享缺省 client)
    transport: None,
};

/// NVIDIA NIM 驱动:单 openai-completions 腿 + 内置接入点 + apikey 直传。
pub struct NvidiaDriver {
    openai: OpenAIDriver,
}

impl std::fmt::Debug for NvidiaDriver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NvidiaDriver")
    }
}

impl NvidiaDriver {
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            openai: OpenAIDriver::new(client),
        }
    }

    // NOVA_V1 D4:出站协议 = 调用期 `egress` 形参(单协议厂商,防御臂显式拒绝)。
}

#[async_trait]
impl Driver for NvidiaDriver {
    fn manifest(&self) -> &'static DriverManifest {
        &MANIFEST
    }

    fn name(&self) -> &str {
        MANIFEST.name
    }

    fn capabilities(&self) -> DriverCapabilities {
        DriverCapabilities {
            // NVIDIA 原生 OpenAI 兼容 /v1/models;动态拉取(禁静态清单,FND-4)
            list_models: true,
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
                "protocol is not implemented by vendor 'nvidia'".into(),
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
                "protocol is not implemented by vendor 'nvidia'".into(),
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

inventory::submit! {
    DriverRegistration {
        manifest: MANIFEST,
        build: |client| std::sync::Arc::new(NvidiaDriver::new(client)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_declares_builtin_endpoint_single_leg() {
        // FOUNDRY_V1 D4:内置接入点 + apikey 单形态 + 动态目录(禁静态清单)
        let builtin = MANIFEST.built_in.expect("nvidia must be built-in");
        assert_eq!(builtin.endpoints.len(), 1);
        assert_eq!(builtin.endpoints[0].url, NVIDIA_BASE);
        assert!(builtin.endpoints[0].enabled_by_default);
        assert!(builtin.endpoints[0]
            .protocols
            .contains(&Protocol::OpenAiCompletions));
        assert_eq!(builtin.endpoints[0].only_account_kind, None);
        assert_eq!(MANIFEST.account_kinds, &[AccountKind::Key]);
        assert_eq!(MANIFEST.protocols, &[Protocol::OpenAiCompletions]);
        assert!(MANIFEST.form_schema.is_empty());
        assert!(builtin.user_agent.starts_with("hermes-router-nvidia/"));
        assert_eq!(MANIFEST.icon_key, Some("nvidia"));
    }

    #[test]
    fn driver_is_key_only_no_anonymous_fallback() {
        let driver = NvidiaDriver::new(reqwest::Client::new());
        assert!(driver
            .fallback_base_url(&ChannelCredential::default())
            .is_none());
        assert_eq!(driver.name(), "nvidia");
        assert!(driver.capabilities().list_models);
    }
}

// COBALT_V1 D11(V351):驱动自带国际化资源(inventory 增量注册;五语 i18n.json 编译期嵌入)。
inventory::submit! {
    hermes_core_drivers::DriverI18n {
        vendor: "nvidia",
        json: include_str!("../i18n.json"),
    }
}
