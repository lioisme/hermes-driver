// WO-156 D5:Hermes Driver 自持编译期边界 —— 由每个驱动 `build.rs` 经 include! 引入。
// 规则本文件只声明不变量(人类可读),机判由本块执行:
//   1) 成员包名一律 `hermes-driver-*`;
//   2) RD 的任何 Cargo.toml 禁出现 `hermes-router`(文件头也不许);
//   3) RD 对 `hermes-core-*` 的依赖必须逐条登记在根 `[workspace.dependencies]`。
//
// 找不到 `tools/boundary/rules.txt` = 打包到 RD 仓之外的副本 ⇒ no-op(同 RC 守卫语义)。
// 整体为一个块表达式(`include!` 表达式位只收单表达式)。
{
    let boundary_root = std::path::Path::new(&manifest_dir)
        .ancestors()
        .find(|dir| dir.join("tools/boundary/rules.txt").is_file());
    let Some(root) = boundary_root else {
        return;
    };
    assert!(
        crate_name.starts_with("hermes-driver-"),
        "boundary: RD member must be named hermes-driver-*, got {crate_name}"
    );
    let root_manifest = root.join("Cargo.toml");
    let crate_manifest = std::path::Path::new(&manifest_dir).join("Cargo.toml");
    println!("cargo:rerun-if-changed={}", root_manifest.display());
    println!("cargo:rerun-if-changed={}", crate_manifest.display());

    let root_text = std::fs::read_to_string(&root_manifest).expect("boundary: read RD root manifest");
    assert!(
        !root_text.contains("hermes-router"),
        "boundary: RD root manifest references Hermes Router"
    );
    let text =
        std::fs::read_to_string(&crate_manifest).expect("boundary: read member manifest");
    assert!(
        !text.contains("hermes-router"),
        "boundary: {crate_name} references Hermes Router (only Hermes Core is allowed)"
    );
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, _)) = line.split_once('=') else {
            continue;
        };
        // `hermes-core-x.workspace = true` 形态:取包名段
        let key = key.trim().split('.').next().unwrap_or_default();
        if key.starts_with("hermes-core-") {
            let registered = root_text.lines().any(|row| {
                let row = row.trim_start();
                row.starts_with(&format!("{key} ")) || row.starts_with(&format!("{key}="))
            });
            assert!(
                registered,
                "boundary: {crate_name} depends on {key} which is not in RD workspace.dependencies"
            );
        }
        if let Some(path) = line.split("path = \"").nth(1) {
            let path = path.split('"').next().unwrap_or_default();
            assert!(
                !path.contains("hermes-router"),
                "boundary: {crate_name} path dependency escapes into Hermes Router: {path}"
            );
        }
    }
}
