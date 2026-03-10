//! Build script that compiles the grand_exchange contract before running tests.
//!
//! This ensures the ABI files are available for the `#[generate_contract_client(...)]` macro.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    build_contract(&manifest_dir);
}

fn build_contract(manifest_dir: &str) {
    let tests_dir = std::path::Path::new(manifest_dir);
    // Structure: {workspace}/{contract_name}-tests/ -> {workspace}/{contract_name}/
    let workspace_dir = tests_dir
        .parent()
        .expect("tests crate should have parent (workspace)");
    let contract_dir = workspace_dir.join("grand_exchange");

    // Rerun when contract source changes
    let src_dir = contract_dir.join("src");
    if src_dir.exists() {
        emit_rerun_if_changed_recursive(&src_dir);
    }
    let cargo_toml = contract_dir.join("Cargo.toml");
    if cargo_toml.exists() {
        println!("cargo:rerun-if-changed={}", cargo_toml.display());
    }

    let out_dir = match std::env::var("OUT_DIR") {
        Ok(v) => std::path::PathBuf::from(v),
        Err(_) => return,
    };

    run_genie_build(&contract_dir, &out_dir);
}

fn run_genie_build(
    contract_dir: &std::path::Path,
    out_dir: &std::path::Path,
) {
    let genie_target_dir = out_dir.join("genie_target_dir");

    println!(
        "cargo:warning=Building contract at {} using genie build",
        contract_dir.display()
    );

    // Command resolution order:
    // 1) GEN_CLI_PATH if provided (run: gen genie build ...)
    // 2) `gen` from PATH (run: gen genie build ...)
    // 3) fallback to cargo subcommand (run: cargo genie build ...)
    let gen_cli = resolve_gen_cli_path();
    let mut cmd = if let Some(gen_cli) = gen_cli {
        let mut cmd = std::process::Command::new(gen_cli);
        cmd.arg("genie").arg("build").arg(contract_dir);
        cmd
    } else {
        let mut cmd = std::process::Command::new("cargo");
        cmd.arg("genie").arg("build").arg(contract_dir);
        cmd
    };
    cmd.env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTFLAGS")
        .env("CARGO_TARGET_DIR", &genie_target_dir);

    println!("cargo:warning=Build command: {cmd:?}");

    let status = cmd.status().unwrap_or_else(|e| {
        panic!(
            "Contract build failed: could not execute genie build command ({e}). \
             Ensure one of these is available:\n\
             1) GEN_CLI_PATH points to a valid gen binary\n\
             2) gen is available on PATH\n\
             3) cargo-genie is installed: cargo install --path tools/cargo-genie"
        )
    });

    if !status.success() {
        panic!("Contract build failed with exit status: {status}");
    }
}

fn resolve_gen_cli_path() -> Option<String> {
    if let Ok(path) = std::env::var("GEN_CLI_PATH") {
        let path = path.trim().to_string();
        if !path.is_empty() {
            return Some(path);
        }
    }

    let gen_on_path = std::process::Command::new("gen")
        .arg("version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if gen_on_path {
        return Some("gen".to_string());
    }

    None
}

fn emit_rerun_if_changed_recursive(dir: &std::path::Path) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            emit_rerun_if_changed_recursive(&path);
        } else if path.is_file() {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
}
