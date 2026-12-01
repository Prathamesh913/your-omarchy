//! Resolve window classes to names and icons, for debugging a machine's themes.
//!
//! `cargo run -p your-omarchy --example icons -- org.omarchy.terminal rpcs3`

fn main() {
    let paths = your_omarchy_core::Paths::discover();
    for class in std::env::args().skip(1) {
        let app = your_omarchy_core::icons::lookup(&paths, &class);
        println!(
            "{class}\n  name: {}\n  icon: {}",
            app.name,
            app.icon
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "none".into())
        );
    }
}
