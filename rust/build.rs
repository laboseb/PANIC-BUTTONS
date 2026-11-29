// Compilation des ressources Windows : icone, manifeste, version, 4 voix.
//
// Deux pieges evites ici.
//
// 1. On teste la cible via CARGO_CFG_TARGET_OS, pas via #[cfg(windows)]. Dans
//    un build.rs, #[cfg(windows)] decrit la machine qui compile, pas la cible.
//    En compilation croisee depuis Linux, #[cfg(windows)] serait faux et les
//    ressources seraient silencieusement oubliees : un binaire sans icone, sans
//    manifeste DPI et sans sons, sans le moindre message.
//
// 2. L'absence de compilateur de ressources n'est fatale qu'en --release. Sur
//    une machine Windows sans MinGW ni SDK Windows, ni windres ni rc.exe n'est
//    disponible ; exiger l'un des deux empecherait `cargo test` de tourner, et
//    donc d'executer les 63 tests du coeur, qui n'ont pourtant aucun besoin de
//    ressources. En --release on refuse en revanche de produire un PANIC.exe
//    amputé de son manifeste : le niveau asInvoker et le DPI PerMonitorV2 en
//    dependent.

use embed_resource::CompilationResult;

fn main() {
    println!("cargo:rerun-if-changed=panic.rc");
    println!("cargo:rerun-if-changed=res/app.manifest");
    println!("cargo:rerun-if-changed=res/panic.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" {
        return;
    }
    let release = std::env::var("PROFILE").unwrap_or_default() == "release";

    match embed_resource::compile("panic.rc", embed_resource::NONE) {
        CompilationResult::Ok | CompilationResult::NotWindows => {}

        CompilationResult::NotAttempted(pourquoi) => {
            if release {
                panic!(
                    "panic.rc n'a pas pu etre compile : {pourquoi}\n\
                     Un PANIC.exe de production doit porter son manifeste.\n\
                     Installez un compilateur de ressources :\n  \
                     - Windows, chaine GNU : MSYS2 puis pacman -S mingw-w64-x86_64-binutils (windres)\n  \
                     - Windows, chaine MSVC : les outils de build Visual Studio (rc.exe)\n  \
                     - Linux : apt install mingw-w64-tools (x86_64-w64-mingw32-windres)\n\
                     Pour seulement lancer les tests, utilisez cargo test (sans --release)."
                );
            }
            println!(
                "cargo:warning=panic.rc non compile ({pourquoi}) : ce binaire de \
                 mise au point n'aura ni icone, ni manifeste, ni sons. Sans effet \
                 sur cargo test."
            );
        }

        CompilationResult::Failed(pourquoi) => {
            panic!("panic.rc a ete refuse par le compilateur de ressources : {pourquoi}");
        }
    }
}
