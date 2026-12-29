//! Build script for the Strandis desktop shell.
//!
//! Compiles the default GitHub repository slug used by the updater and runs
//! the standard Tauri build steps.

/// Repository slug compiled into the binary when `STRANDIS_GITHUB_REPO` is unset.
const DEFAULT_REPOSITORY: &str = "MerinHolt/Strandis";

fn main() {
    println!("cargo:rerun-if-env-changed=STRANDIS_GITHUB_REPO");
    let repository = resolve_repository();
    // Runtime validation turns an invalid override into an `updateCheckFailed`
    // error instead of silently pointing updates at a different repository.
    println!("cargo:rustc-env=STRANDIS_GITHUB_REPO={repository}");
    tauri_build::build();
}

fn resolve_repository() -> String {
    match std::env::var("STRANDIS_GITHUB_REPO") {
        Ok(value) => {
            let trimmed = value.trim();
            if trimmed.chars().any(char::is_whitespace) {
                // Never emit a multi-line cargo directive; keep a single-line
                // invalid value so runtime validation reports `updateCheckFailed`.
                "invalid repository override".to_string()
            } else {
                trimmed.to_string()
            }
        }
        Err(_) => DEFAULT_REPOSITORY.to_string(),
    }
}
