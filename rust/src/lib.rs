//! # panic_core — le coeur de PANIC, sans aucun appel Win32
//!
//! Ce que fait cette bibliotheque :
//!   * [`config`] : le type [`config::Config`], ses valeurs par defaut, et la
//!     table unique des cles de configuration (registre, ligne de commande,
//!     stratégies de groupe parlent tous la meme langue).
//!   * [`cli`]    : l'analyse de la ligne de commande (`--config cle=valeur`).
//!   * [`policy`] : la superposition des stratégies GPO sur la configuration,
//!     et la liste des reglages verrouilles (grises dans l'interface).
//!   * [`geom`]   : la geometrie proportionnelle des boutons.
//!   * [`arm`]    : la machine a etats des protections (capot, glace).
//!   * [`uptime`] : le compteur « PC redemarre depuis ».
//!   * [`updates`] : rappels de redemarrage quand des mises a jour attendent.
//!
//! Ce qu'elle ne fait PAS : ouvrir une fenetre, dessiner, lire le registre,
//! eteindre le PC. Tout cela vit dans le binaire `PANIC`, sous `#[cfg(windows)]`.
//!
//! Interet de cette separation : la totalite des regles metier est testable
//! par `cargo test` sur n'importe quelle machine, sans Windows et sans Wine.
//!
//! (c) S. BAILLEUL + AI Claude Opus 5

pub mod arm;
pub mod cli;
pub mod config;
pub mod geom;
pub mod i18n;
pub mod policy;
pub mod updates;
pub mod uptime;

/// Version affichee partout (interface, aide, journal, setup).
pub const VERSION: &str = "1.6.0B";

pub use config::{BtnSize, Config, GreenAction, Guard, Lang, UiMode, UpdateMode, VoiceSex};
