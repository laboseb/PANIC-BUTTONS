// PANIC — boutons d'arret et de redemarrage d'urgence, Windows 10 et 11
// (c) S. BAILLEUL + AI Claude Opus 5
//
// Point d'entree. Toute la logique sans Windows vit dans la bibliotheque
// `panic_core` (couverte par `cargo test`) ; toute la partie Windows vit dans
// le module `win`, compile seulement pour Windows.
//
// En version release, PANIC est une application graphique, sans console.
// En version de mise au point (cargo run), la console est conservee.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    let code = win::run();
    std::process::exit(code);
}

/// Hors Windows, seule la face « ligne de commande » existe : elle permet de
/// verifier l'analyse des arguments et le format de --show-config.
#[cfg(not(windows))]
fn main() {
    use panic_core::cli::{self, Action};
    use panic_core::config::{self, Config};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let parsed = cli::parse(&args);
    match parsed.action {
        Action::Help => {
            print!("{}", cli::usage());
            return;
        }
        Action::Version => {
            println!("PANIC {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        _ => {}
    }
    let mut cfg = Config::default();
    let refused = parsed.apply_to(&mut cfg);
    for e in &parsed.errors {
        eprintln!("ligne de commande : {e}");
    }
    for e in &refused {
        eprintln!("ligne de commande : {e}");
    }
    if parsed.action == Action::ShowConfig {
        print!("{}", cfg.show_config(&|_| false));
    } else {
        println!(
            "reglages qui seraient ecrits sous HKCU\\{} :",
            config::REG_USER_KEY
        );
        for (name, value) in cfg.to_registry() {
            println!("  {name:<12} = {value}");
        }
        println!("(hors Windows : aucune interface, aucun acces au registre)");
    }
    if parsed.has_errors() || !refused.is_empty() {
        std::process::exit(2);
    }
}
