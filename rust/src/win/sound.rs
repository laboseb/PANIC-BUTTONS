//! Annonces vocales, jouees directement depuis les ressources de l'executable
//! (RCDATA 201 a 204, WAV PCM 22050 Hz mono 16 bits).

use std::ptr::null_mut;

use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_sys::Win32::System::LibraryLoader::{
    FindResourceW, GetModuleHandleW, LoadResource, LockResource,
};

use panic_core::config::VoiceSex;
use panic_core::geom::ButtonKind;

const RT_RCDATA: u16 = 10;

/// Joue l'annonce d'un bouton. Sans effet pour le bouton vert, ou si la
/// ressource manque (binaire de mise au point sans ressources).
pub fn play(kind: ButtonKind, voice: VoiceSex) {
    let Some(id) = kind.voice_resource(voice.index()) else {
        return;
    };
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        // MAKEINTRESOURCE : l'identifiant numerique passe pour un pointeur.
        let res = FindResourceW(
            module,
            id as usize as *const u16,
            RT_RCDATA as usize as *const u16,
        );
        if res.is_null() {
            return;
        }
        let data = LoadResource(module, res);
        if data.is_null() {
            return;
        }
        let ptr = LockResource(data);
        if ptr.is_null() {
            return;
        }
        // Les ressources restent en memoire tant que le module est charge :
        // la lecture asynchrone depuis ce pointeur est donc sure.
        PlaySoundW(
            ptr as *const u16,
            null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

/// Coupe l'annonce en cours.
pub fn stop() {
    unsafe {
        PlaySoundW(std::ptr::null(), null_mut(), 0);
    }
}
