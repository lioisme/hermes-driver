//! UNBITRIUM_V1 D6:单驱动契约 —— 注册/清单/目录声明/五语 i18n + 双协议腿断言。
use hermes_core_drivers::{registrations, CatalogSource, Protocol};
use hermes_driver_moss as _;

#[test]
fn vendor_is_registered_with_manifest() {
    let reg = registrations()
        .find(|r| r.manifest.name == "moss")
        .expect("vendor registration must be linked");
    assert_eq!(reg.manifest.name, "moss");
    assert!(!reg.manifest.protocols.is_empty());
    let driver = (reg.build)(reqwest::Client::new());
    assert_eq!(driver.name(), "moss");
    assert_eq!(driver.manifest().name, "moss");
    let source = driver.catalog_source();
    assert!(
        source != CatalogSource::Unsupported || !driver.capabilities().list_models,
        "driver {} claims catalog capability without a source",
        driver.name()
    );
    assert_eq!(driver.default_base_url(), Some("https://api.mosi.cn/v1"));
}

/// D6 wire 事实钉值(WO-150 T6 改判):三原生协议腿(chat + responses +
/// anthropic-messages,`/v1/messages` 路由在册);Gemini 无原生(其余入口
/// 方言走网关转换,业主令②)。
#[test]
fn moss_declares_triple_native_legs_and_no_oauth_minting() {
    let reg = registrations()
        .find(|r| r.manifest.name == "moss")
        .expect("vendor registration must be linked");
    assert_eq!(
        reg.manifest.protocols,
        &[
            Protocol::OpenAiCompletions,
            Protocol::OpenAiResponses,
            Protocol::AnthropicMessages,
        ]
    );
    let oauth = hermes_core_drivers::upstream_oauth_registrations()
        .find(|r| r.provider.vendor() == "moss" || r.provider.vendor_aliases().contains(&"moss"));
    assert!(
        oauth.is_none(),
        "moss 不得注册上游 OAuth 提供方(Key-only 开放驱动)"
    );
}

#[test]
fn i18n_is_embedded_for_all_five_locales() {
    let raw = hermes_core_drivers::driver_i18n("moss").expect("i18n");
    let v: serde_json::Value = serde_json::from_str(raw).unwrap();
    for code in ["zh", "en", "ja", "ko", "pt"] {
        assert!(v.get(code).is_some(), "missing locale {code}");
    }
}
