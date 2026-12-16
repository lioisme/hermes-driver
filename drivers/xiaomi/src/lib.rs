//! hermes-router-vendor-xiaomi — 小米 MiMo 开放平台厂商驱动(COPERNICIUM_V1 S09/G5-T2,令④)。
//!
//! **内置厂商**:接入点 = 主机根(腿前缀承载,ORION_V1 D2):按量付费
//! `https://api.xiaomimimo.com`(默启)/ 个人 Token Plan
//! `https://token-plan-cn.xiaomimimo.com`(子域变体,缺省停用;bai 先例;
//! 套餐 Key 与按量 Key 不互通,官方文档明示)。双协议官方在册
//! (mimo.mi.com 文档两页交叉,置信 A):Chat Completions `/v1/chat/completions`、
//! Anthropic 兼容 `/anthropic/v1/messages`。认证双形态(`api-key:` 头或
//! Bearer,官方明示任选)⇒ OpenAI 腿走脚手架标准 Bearer;Anthropic 腿
//! Bearer(CRAFT_V1 D4;官方双形态含 Bearer)。目录 = `GET /v1/models`
//! (官方文档在册)。
//!
//! **无状态宪法**:零缓存、零共享可变态;HTTP 一律装配层注入 client。

use async_trait::async_trait;
use hermes_core_drivers::wire::{PhysicalModel, StreamHandle, UnifiedRequest, UnifiedResponse};
use hermes_core_drivers::{
    AccountKind, BuiltinEndpointSpec, BuiltinSpec, ChannelCredential, Driver, DriverCapabilities,
    DriverError, DriverManifest, DriverRegistration, DriverTag, Protocol, UpstreamModel,
    UserAgentPolicy,
};
use hermes_core_protocol_anthropic_messages::{AnthropicAuth, AnthropicDriver};
use hermes_core_protocol_openai_completions::OpenAIDriver;

const OPENAI_LEG: &str = "/v1";
const ANTHROPIC_LEG: &str = "/anthropic";

static BUILTIN_ENDPOINTS: [BuiltinEndpointSpec; 2] = [
    BuiltinEndpointSpec {
        url: "https://api.xiaomimimo.com",
        protocols: &[Protocol::OpenAiCompletions, Protocol::AnthropicMessages],
        enabled_by_default: true,
        only_account_kind: None,
    },
    BuiltinEndpointSpec {
        url: "https://token-plan-cn.xiaomimimo.com",
        protocols: &[Protocol::OpenAiCompletions, Protocol::AnthropicMessages],
        enabled_by_default: false,
        only_account_kind: None,
    },
];

static BUILTIN: BuiltinSpec = BuiltinSpec {
    endpoints: &BUILTIN_ENDPOINTS,
    user_agent: concat!("hermes-router-xiaomi/", env!("CARGO_PKG_VERSION")),
    headers: &[],
    user_agent_by_model_family: &[],
    identity_headers: &[],
    anonymous_credential: None,
    embedded: None,
    catalog_user_agent: None,
    token_prefix_rule: None,
};

const MANIFEST: DriverManifest = DriverManifest {
    driver_type: hermes_core_drivers::DriverType::OpenApi,
    error_signals: None,
    name: "xiaomi",
    display_name: "小米 MiMo",
    description: "小米 MiMo 开放平台;OpenAI 兼容 + Anthropic 兼容双原生端点",
    tags: &[DriverTag::Open],
    website: Some("https://platform.xiaomimimo.com"),
    account_kinds: &[AccountKind::Key],
    protocols: &[Protocol::OpenAiCompletions, Protocol::AnthropicMessages],
    form_schema: &[],
    ignored_config_keys: &[],
    credential_schema: &[],
    built_in: Some(&BUILTIN),
    default_account_kind: None,
    default_config: &[],
    egress_proxy_allowed: true,
    user_agent_policy: UserAgentPolicy::Driver,
    icon_key: Some("xiaomimimo"),
    client_envelope: None,
    response_envelope: None,
    credential_acquisition: &[hermes_core_drivers::CredentialAcquisition::ApiKey],
    transport: None,
};

/// 小米驱动:openai-completions + anthropic-messages(Bearer)双腿。
pub struct XiaomiDriver {
    openai: OpenAIDriver,
    anthropic: AnthropicDriver,
}

impl std::fmt::Debug for XiaomiDriver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("XiaomiDriver")
    }
}

impl XiaomiDriver {
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            openai: OpenAIDriver::new(client.clone()),
            // 官方认证双形态(api-key: 头或 Bearer)取 Bearer 与 OpenAI 腿同源
            anthropic: AnthropicDriver::new_with_auth(client, AnthropicAuth::Bearer),
        }
    }
}

#[async_trait]
impl Driver for XiaomiDriver {
    fn manifest(&self) -> &'static DriverManifest {
        &MANIFEST
    }

    fn name(&self) -> &str {
        MANIFEST.name
    }

    fn capabilities(&self) -> DriverCapabilities {
        DriverCapabilities {
            list_models: true,
            query_balance: false,
        }
    }

    async fn count_tokens(
        &self,
        credential: &ChannelCredential,
        request: &UnifiedRequest,
        egress: Protocol,
        policy: &hermes_core_drivers::OutboundPolicy,
    ) -> Result<u32, DriverError> {
        self.anthropic
            .count_tokens(credential, request, egress, policy)
            .await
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
            Protocol::AnthropicMessages => {
                self.anthropic
                    .invoke(credential, physical_model, request, egress, policy)
                    .await
            }
            // 防御臂:Responses/Gemini 越集显式 Unsupported(SELENIUM_V1 D8)。
            p @ (Protocol::OpenAiResponses | Protocol::Gemini) => Err(DriverError::Unsupported(
                format!("{} is not implemented by vendor 'xiaomi'", p.as_str()),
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
            Protocol::AnthropicMessages => {
                self.anthropic
                    .invoke_stream(credential, physical_model, request, egress, policy)
                    .await
            }
            p @ (Protocol::OpenAiResponses | Protocol::Gemini) => Err(DriverError::Unsupported(
                format!("{} is not implemented by vendor 'xiaomi'", p.as_str()),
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

    /// ORION_V1 D2:协议腿前缀声明 —— openai 腿 `/v1`,anthropic 腿
    /// `/anthropic`;越集协议 None(防御)。
    fn protocol_base_suffix(&self, protocol: Protocol) -> Option<&'static str> {
        match protocol {
            Protocol::OpenAiCompletions => Some(OPENAI_LEG),
            Protocol::AnthropicMessages => Some(ANTHROPIC_LEG),
            Protocol::OpenAiResponses | Protocol::Gemini => None,
        }
    }
}

inventory::submit! {
    DriverRegistration {
        manifest: MANIFEST,
        build: |client| std::sync::Arc::new(XiaomiDriver::new(client)),
    }
}

inventory::submit! {
    hermes_core_drivers::DriverI18n {
        vendor: "xiaomi",
        json: include_str!("../i18n.json"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 声明 = 实现:双协议腿 + 按量/套餐双接入点(按量默启)。
    #[test]
    fn manifest_declares_dual_protocol_payplan_endpoints() {
        assert_eq!(
            MANIFEST.protocols,
            &[Protocol::OpenAiCompletions, Protocol::AnthropicMessages]
        );
        assert_eq!(MANIFEST.account_kinds, &[AccountKind::Key]);
        let builtin = MANIFEST.built_in.expect("xiaomi must be built-in");
        assert_eq!(builtin.endpoints.len(), 2);
        assert!(builtin.endpoints[0].enabled_by_default);
        assert!(!builtin.endpoints[1].enabled_by_default);
        assert_eq!(builtin.endpoints[0].url, "https://api.xiaomimimo.com");
        assert_eq!(
            builtin.endpoints[1].url,
            "https://token-plan-cn.xiaomimimo.com"
        );
    }

    /// wire 等价性:base + 腿前缀 + 脚手架路径 = 官方端点。
    #[test]
    fn protocol_legs_cover_declared_set() {
        let driver = XiaomiDriver::new(reqwest::Client::new());
        assert_eq!(driver.name(), "xiaomi");
        let base = "https://api.xiaomimimo.com";
        let s = |p| driver.protocol_base_suffix(p).unwrap_or("");
        assert_eq!(
            format!(
                "{base}{}{}",
                s(Protocol::OpenAiCompletions),
                "/chat/completions"
            ),
            "https://api.xiaomimimo.com/v1/chat/completions"
        );
        assert_eq!(
            format!("{base}{}{}", s(Protocol::AnthropicMessages), "/v1/messages"),
            "https://api.xiaomimimo.com/anthropic/v1/messages"
        );
        assert_eq!(
            format!("{base}{}{}", s(Protocol::OpenAiCompletions), "/models"),
            "https://api.xiaomimimo.com/v1/models"
        );
    }
}
