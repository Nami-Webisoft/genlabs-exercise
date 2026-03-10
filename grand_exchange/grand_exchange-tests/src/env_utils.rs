/// Asserts that the `gen` validator CLI binary is available.
///
/// Checks `GEN_CLI_PATH` environment variable first, then falls back to looking
/// for `gen` in `PATH`. Panics with an actionable error message if not found.
#[cfg(test)]
pub(crate) fn assert_gen_cli_available() {
    let cli_path = std::env::var("GEN_CLI_PATH").unwrap_or_else(|_| "gen".to_string());
    let path = std::path::Path::new(&cli_path);

    let found = if path.components().count() > 1 {
        path.exists()
    } else {
        std::process::Command::new("which")
            .arg(&cli_path)
            .output()
            .is_ok_and(|o| o.status.success())
    };

    assert!(
        found,
        "\n\n\
        ════════════════════════════════════════════════════════════════\n\
        Gen validator CLI not found!\n\n\
        Tests require the 'gen' validator binary.\n\n\
        Option 1: Set the GEN_CLI_PATH environment variable:\n\
        \n    GEN_CLI_PATH=/path/to/gen cargo test -p grand_exchange-tests\n\n\
        Option 2: Add 'gen' to your PATH\n\
        ════════════════════════════════════════════════════════════════\n"
    );
}
