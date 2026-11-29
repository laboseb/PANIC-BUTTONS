#!/bin/sh
# Compilation croisee Linux -> Windows 64 bits de PANIC.
# (c) S. BAILLEUL + AI Claude Opus 5
#
# A n'utiliser QUE depuis Linux. Sous Windows : cargo build --release
#
# Prerequis :
#   apt install g++-mingw-w64-x86-64 binutils-mingw-w64-x86-64 mingw-w64-tools
#   rustup target add x86_64-pc-windows-gnu
#
# Les reglages passent par variables d'environnement plutot que par
# .cargo/config.toml, pour ne pas imposer un nom d'editeur de liens qui
# n'existe pas sous Windows.

set -e
cd "$(dirname "$0")"

CIBLE=x86_64-pc-windows-gnu

# --- verifications, avec un message utile plutot qu'une erreur de lien ------
for outil in x86_64-w64-mingw32-gcc x86_64-w64-mingw32-ar x86_64-w64-mingw32-windres; do
    if ! command -v "$outil" >/dev/null 2>&1; then
        echo "MANQUE : $outil"
        echo "  apt install g++-mingw-w64-x86-64 binutils-mingw-w64-x86-64 mingw-w64-tools"
        exit 1
    fi
done

if ! rustup target list --installed 2>/dev/null | grep -qx "$CIBLE"; then
    echo "MANQUE : la bibliotheque standard Rust pour $CIBLE"
    echo "  rustup target add $CIBLE"
    exit 1
fi

# --- reglages de la cible ---------------------------------------------------
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_AR=x86_64-w64-mingw32-ar
# Execution liee en statique : un seul .exe a deployer, comme la version C++
# compilee avec -static -static-libgcc -static-libstdc++.
# --no-insert-timestamp : deux compilations identiques donnent le meme fichier.
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-C target-feature=+crt-static -C link-args=-static-libgcc -C link-args=-Wl,--no-insert-timestamp"

cargo build --release --target "$CIBLE" "$@"

EXE="target/$CIBLE/release/PANIC.exe"
echo
echo "Resultat : $EXE"
ls -l "$EXE"
sha256sum "$EXE"
