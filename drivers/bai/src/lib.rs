//! hermes-router-vendor-bai — B.AI 厂商驱动(CRAFT_V1 D5,用户要求⑤)。
//!
//! **内置三接入点(CRAFT_V1 D1/D5;用户要求⑤)**:manifest 声明三条内置
//! Base URL。NOBELIUM_V1 D2 改判:仅 `api.b.ai` 有参考实现(同类网关 `bai.js`),
//! `bairouter.io` / `baigateway.io` 无官方文档与参考实现、实测同 CNAME 指向同一
//! AWS 后端(同类网关 403)⇒ 两枚无证端点默认停用,补证后再启用;底座种入
//! channel_endpoints 后管理端仅可逐条启停,且强制至少一条启用
//! (409 `builtin_endpoint_last_active`)。
//!
//! **原生协议优先(CRAFT_V1 D5 拍板①)**:仅声明原生 openai-completions
//! 出口腿;目录发现复用 OpenAI 兼容 `GET /models`。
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

/// 三条内置 Base URL:仅 `api.b.ai` 有参考实现(同类网关 `bai.js`);
/// `bairouter`/`baigateway` 无官方文档与参考实现、2026-10-29 实测同 CNAME 指向同一
/// AWS 后端且返回 同类网关 403 ⇒ 按 NOBELIUM D2 默认停用,补证后再启用。
const BAI_BASE: &str = "https://api.b.ai/v1";
const BAI_ROUTER_BASE: &str = "https://api.bairouter.io/v1";
const BAI_GATEWAY_BASE: &str = "https://api.baigateway.io/v1";

static BUILTIN_ENDPOINTS: [BuiltinEndpointSpec; 3] = [
    BuiltinEndpointSpec {
        url: BAI_BASE,
        protocols: &[Protocol::OpenAiCompletions],
        enabled_by_default: true,
        only_account_kind: None,
    },
    BuiltinEndpointSpec {
        url: BAI_ROUTER_BASE,
        protocols: &[Protocol::OpenAiCompletions],
        enabled_by_default: false,
        only_account_kind: None,
    },
    BuiltinEndpointSpec {
        url: BAI_GATEWAY_BASE,
        protocols: &[Protocol::OpenAiCompletions],
        enabled_by_default: false,
        only_account_kind: None,
    },
];

static BUILTIN: BuiltinSpec = BuiltinSpec {
    endpoints: &BUILTIN_ENDPOINTS,
    user_agent: concat!("hermes-router-bai/", env!("CARGO_PKG_VERSION")),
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
    name: "bai",
    display_name: "B.AI",
    description: "B.AI 网关聚合;三内置接入点(默认启用 bairouter/baigateway)",
    tags: &[DriverTag::Open],
    website: Some("https://b.ai"),
    account_kinds: &[AccountKind::Key],
    // CRAFT_V1 D5 拍板①:仅声明原生协议,不做协议转换
    protocols: &[Protocol::OpenAiCompletions],
    // CRAFT_V1 D5:内置厂商无 vendor_config 字段
    form_schema: &[],
    // ORION_V1 D3:无弃置键
    ignored_config_keys: &[],
    credential_schema: &[],
    built_in: Some(&BUILTIN),
    // FORGE_V1 D1/D2/D4:无账号类型维度;内置 UA 既有优先级;无专属图标
    default_account_kind: None,
    default_config: &[],
    // BOHRIUM_V1 D5(令⑤):公有 API-Key 驱动 —— 凭据级代理可用(契约 §B1-5 公有列)
    egress_proxy_allowed: true,
    user_agent_policy: UserAgentPolicy::Driver,
    // LAWRENCIUM_V1 D4:icon_key None 入 ICON_NA_ALLOWLIST 豁免面
    // (lobe 资产池无 bai 品牌资产;前端通用图标兜底)。
    icon_key: None,
    client_envelope: None,
    // FOUNDRY_V1 D3:响应信封声明位(缺省 = 零改写)
    response_envelope: None,
    // KRYPTON_V1 D4:凭据获取形态(缺省 = 手贴 API Key)
    credential_acquisition: &[hermes_core_drivers::CredentialAcquisition::ApiKey],
    // HAFNIUM_V1 D4:出站传输档(缺省 = 共享缺省 client)
    transport: None,
};

/// B.AI 驱动:单 openai-completions 腿 + 三内置接入点(启停由池行承载)。
pub struct BaiDriver {
    openai: OpenAIDriver,
}

impl std::fmt::Debug for BaiDriver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BaiDriver")
    }
}

impl BaiDriver {
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            openai: OpenAIDriver::new(client),
        }
    }

    // NOVA_V1 D4:出站协议 = 调用期 `egress` 形参(单协议厂商,防御臂显式拒绝)。
}

#[async_trait]
impl Driver for BaiDriver {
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
                "protocol is not implemented by vendor 'bai'".into(),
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
                "protocol is not implemented by vendor 'bai'".into(),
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
        build: |client| std::sync::Arc::new(BaiDriver::new(client)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_declares_three_builtin_endpoints_with_default_states() {
        // NOBELIUM_V1 D2:仅 api.b.ai 有参考实现 ⇒ 默认启用;两枚无证端点默认停用。
        let builtin = MANIFEST.built_in.expect("bai must be built-in");
        assert_eq!(builtin.endpoints.len(), 3);
        assert_eq!(builtin.endpoints[0].url, BAI_BASE);
        assert!(
            builtin.endpoints[0].enabled_by_default,
            "api.b.ai 默认启用(唯一有参考实现)"
        );
        assert_eq!(builtin.endpoints[1].url, BAI_ROUTER_BASE);
        assert!(
            !builtin.endpoints[1].enabled_by_default,
            "bairouter 无参考实现/同后端 ⇒ 默认停用"
        );
        assert_eq!(builtin.endpoints[2].url, BAI_GATEWAY_BASE);
        assert!(
            !builtin.endpoints[2].enabled_by_default,
            "baigateway 无参考实现/同后端 ⇒ 默认停用"
        );
        for ep in builtin.endpoints {
            assert!(ep.protocols.contains(&Protocol::OpenAiCompletions));
            assert_eq!(ep.only_account_kind, None);
        }
        assert_eq!(MANIFEST.account_kinds, &[AccountKind::Key]);
        assert_eq!(MANIFEST.protocols, &[Protocol::OpenAiCompletions]);
        assert!(MANIFEST.form_schema.is_empty());
        assert!(builtin.user_agent.starts_with("hermes-router-bai/"));
    }

    #[test]
    fn driver_is_key_only_no_anonymous_fallback() {
        // 仅 Key 账号类型:零接入点/零凭据时不允许匿名兜底(409 credential_not_set)
        let driver = BaiDriver::new(reqwest::Client::new());
        assert!(driver
            .fallback_base_url(&ChannelCredential::default())
            .is_none());
        assert_eq!(driver.name(), "bai");
    }
}

// COBALT_V1 D11(V351):驱动自带国际化资源(inventory 增量注册;五语 i18n.json 编译期嵌入)。
inventory::submit! {
    hermes_core_drivers::DriverI18n {
        vendor: "bai",
        json: include_str!("../i18n.json"),
    }
}
