fn main() {
    // Stamp the relay handshake without changing Cargo package IDs on every CI run.
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=RR_RELEASE_VERSION");
    let version = std::env::var("RR_RELEASE_VERSION")
        .unwrap_or_else(|_| std::env::var("CARGO_PKG_VERSION").unwrap());
    assert!(
        version.split('.').count() == 3 && version.split('.').all(|n| n.parse::<u32>().is_ok())
    );
    println!("cargo:rustc-env=RR_BUILD_VERSION={version}");
}
