//! Flovia driver contract: registration, declared surface, catalog capability,
//! and five-language i18n.
use hermes_core_drivers::{
    registrations, AccountKind, CatalogSource, CredentialAcquisition, Protocol,
};
use hermes_driver_flovia as _;

#[test]
fn vendor_is_registered_with_manifest() {
    let reg = registrations()
        .find(|r| r.manifest.name == "flovia")
        .expect("vendor registration must be linked");
    assert_eq!(reg.manifest.name, "flovia");
    assert_eq!(reg.manifest.protocols, &[Protocol::OpenAiCompletions]);
    assert_eq!(reg.manifest.account_kinds, &[AccountKind::Key]);
    assert_eq!(
        reg.manifest.credential_acquisition,
        &[CredentialAcquisition::ApiKey]
    );
    let builtin = reg.manifest.built_in.expect("flovia must be built-in");
    assert_eq!(builtin.endpoints.len(), 1);
    assert_eq!(builtin.endpoints[0].url, "https://api.flovia.dev/mcp");
    assert!(builtin.endpoints[0].enabled_by_default);

    let driver = (reg.build)(reqwest::Client::new());
    assert_eq!(driver.name(), "flovia");
    assert_eq!(driver.manifest().name, "flovia");
    assert!(driver.capabilities().list_models);
    assert_ne!(
        driver.catalog_source(),
        CatalogSource::Unsupported,
        "flovia lists models through MCP tools/list"
    );
}

#[test]
fn i18n_is_embedded_for_all_five_locales() {
    let raw = hermes_core_drivers::driver_i18n("flovia").expect("i18n");
    let value: serde_json::Value = serde_json::from_str(raw).unwrap();
    for code in ["zh", "en", "ja", "ko", "pt"] {
        assert!(
            value[code]["display_name"].is_string(),
            "missing display_name for {code}"
        );
        assert!(
            value[code]["description"].is_string(),
            "missing description for {code}"
        );
    }
}
