//! RADON_V1 D2:单驱动契约 —— 注册/清单/目录声明/五语 i18n。
use hermes_core_drivers::{registrations, CatalogSource};
use hermes_driver_sensenova as _;

#[test]
fn vendor_is_registered_with_manifest() {
    let reg = registrations()
        .find(|r| r.manifest.name == "sensenova")
        .expect("vendor registration must be linked");
    assert_eq!(reg.manifest.name, "sensenova");
    assert!(!reg.manifest.protocols.is_empty());
    let driver = (reg.build)(reqwest::Client::new());
    assert_eq!(driver.name(), "sensenova");
    assert_eq!(driver.manifest().name, "sensenova");
    let source = driver.catalog_source();
    assert!(
        source != CatalogSource::Unsupported || !driver.capabilities().list_models,
        "driver {} claims catalog capability without a source",
        driver.name()
    );
    // NOBELIUM_V1 D2:官方文档基座(旧 api.sensenova.cn 实测 404)。
    assert_eq!(
        driver.default_base_url(),
        Some("https://token.sensenova.cn/v1")
    );
    // 快照退役(有真实目录端点 + 7 枚零外部来源)。
    assert!(driver.catalog_snapshot().is_none());
}

#[test]
fn i18n_is_embedded_for_all_five_locales() {
    let raw = hermes_core_drivers::driver_i18n("sensenova").expect("i18n");
    let v: serde_json::Value = serde_json::from_str(raw).unwrap();
    for code in ["zh", "en", "ja", "ko", "pt"] {
        assert!(v.get(code).is_some(), "missing locale {code}");
    }
}
