//! LIVERMORIUM_V1 D2:单驱动契约 —— 注册/清单/双线声明/Locked UA/五语 i18n + Key-only 零 OAuth 负控。
use hermes_core_drivers::{registrations, CatalogSource, CredentialAcquisition, UserAgentPolicy};
use hermes_driver_agentrouter as _;

#[test]
fn vendor_is_registered_with_manifest() {
    let reg = registrations()
        .find(|r| r.manifest.name == "agentrouter")
        .expect("vendor registration must be linked");
    assert_eq!(reg.manifest.name, "agentrouter");
    assert!(!reg.manifest.protocols.is_empty());
    let driver = (reg.build)(reqwest::Client::new());
    assert_eq!(driver.name(), "agentrouter");
    assert_eq!(driver.manifest().name, "agentrouter");
    let source = driver.catalog_source();
    assert!(
        source != CatalogSource::Unsupported || !driver.capabilities().list_models,
        "driver {} claims catalog capability without a source",
        driver.name()
    );
    // Q-2 双线路默启 ⇒ 缺省 base url = 首个启用线(海外线)。
    assert_eq!(
        driver.default_base_url(),
        Some("https://agentrouter.org/v1")
    );
}

/// LIVERMORIUM 令①:UA 指纹恒为编程类型 —— Locked 档钉值即唯一出站指纹
/// (渠道/透传改写无效),与台账 `FINGERPRINT_BASELINE_V1.md` agentrouter 行同律。
#[test]
fn user_agent_is_locked_to_coding_client_fingerprint() {
    let reg = registrations()
        .find(|r| r.manifest.name == "agentrouter")
        .expect("vendor registration must be linked");
    assert_eq!(
        reg.manifest.user_agent_policy,
        UserAgentPolicy::Locked {
            value: "Cline/3.8.5"
        }
    );
    let builtin = reg.manifest.built_in.expect("agentrouter must be built-in");
    assert_eq!(builtin.user_agent, "Cline/3.8.5");
    assert_eq!(builtin.catalog_user_agent, Some("Cline/3.8.5"));
}

/// 手贴 API Key 单轨 —— 零 OAuth 铸造腿(上游只认 Bearer Key,无扫码/无设备码)。
#[test]
fn agentrouter_is_key_only_with_no_oauth_minting() {
    let reg = registrations()
        .find(|r| r.manifest.name == "agentrouter")
        .expect("vendor registration must be linked");
    let acq = reg.manifest.credential_acquisition;
    assert_eq!(acq, &[CredentialAcquisition::ApiKey], "声明面必须仅 ApiKey");
    assert!(
        acq.iter().all(|a| a.is_paste()),
        "ApiKey 手贴必须走手贴写路径"
    );
    let oauth = hermes_core_drivers::upstream_oauth_registrations().find(|r| {
        r.provider.vendor() == "agentrouter" || r.provider.vendor_aliases().contains(&"agentrouter")
    });
    assert!(oauth.is_none(), "agentrouter 不得注册上游 OAuth 提供方");
}

#[test]
fn i18n_is_embedded_for_all_five_locales() {
    let raw = hermes_core_drivers::driver_i18n("agentrouter").expect("i18n");
    let v: serde_json::Value = serde_json::from_str(raw).unwrap();
    for code in ["zh", "en", "ja", "ko", "pt"] {
        assert!(v.get(code).is_some(), "missing locale {code}");
    }
}
