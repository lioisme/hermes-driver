//! WO-156 D5:Hermes Driver 自持边界守卫(逻辑单源 = RD tools/boundary/edge_guard.rs;规则 = rules.txt;禁依赖 Hermes Router)。
fn main() {
    let manifest_dir =
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR set by cargo");
    let crate_name = std::env::var("CARGO_PKG_NAME").expect("CARGO_PKG_NAME set by cargo");
    include!("../../tools/boundary/edge_guard.rs");
}
