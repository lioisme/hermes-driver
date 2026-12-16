//! NIHONIUM_V1 D7:单驱动契约 —— 注册/清单/目录声明/五语 i18n + Token-only 断言。
use hermes_core_drivers::{registrations, CatalogSource, CredentialAcquisition};
use hermes_driver_modelscope as _;

#[test]
fn vendor_is_registered_with_manifest() {
    let reg = registrations()
        .find(|r| r.manifest.name == "modelscope")
        .expect("vendor registration must be linked");
    assert_eq!(reg.manifest.name, "modelscope");
    assert!(!reg.manifest.protocols.is_empty());
    let driver = (reg.build)(reqwest::Client::new());
    assert_eq!(driver.name(), "modelscope");
    assert_eq!(driver.manifest().name, "modelscope");
    let source = driver.catalog_source();
    assert!(
        source != CatalogSource::Unsupported || !driver.capabilities().list_models,
        "driver {} claims catalog capability without a source",
        driver.name()
    );
    assert_eq!(
        driver.default_base_url(),
        Some("https://api-inference.modelscope.cn/v1")
    );
}

/// NIHONIUM_V1 D7(WO-112 令②):纯 Access Token 直填 —— 手贴档且**零 OAuth
/// 注册**(业主点名「可以仅仅实现 Token 提交方式」的唯一例外;五家 OAuth
/// 私有商的令牌单轨禁令不适用于本家)。
#[test]
fn modelscope_is_token_only_with_no_oauth_minting() {
    let reg = registrations()
        .find(|r| r.manifest.name == "modelscope")
        .expect("vendor registration must be linked");
    let acq = reg.manifest.credential_acquisition;
    assert_eq!(acq, &[CredentialAcquisition::Token], "声明面必须仅 Token");
    assert!(
        acq.iter().all(|a| a.is_paste()),
        "Token 直填必须走手贴写路径"
    );
    let oauth = hermes_core_drivers::upstream_oauth_registrations().find(|r| {
        r.provider.vendor() == "modelscope" || r.provider.vendor_aliases().contains(&"modelscope")
    });
    assert!(oauth.is_none(), "modelscope 不得注册上游 OAuth 提供方");
}

#[test]
fn i18n_is_embedded_for_all_five_locales() {
    let raw = hermes_core_drivers::driver_i18n("modelscope").expect("i18n");
    let v: serde_json::Value = serde_json::from_str(raw).unwrap();
    for code in ["zh", "en", "ja", "ko", "pt"] {
        assert!(v.get(code).is_some(), "missing locale {code}");
    }
}
