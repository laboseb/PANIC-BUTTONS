//! Compteur « PC redemarre depuis : … » — calculs purs.
//!
//! Le temps affiche est celui ecoule depuis le dernier VRAI demarrage du noyau
//! (`GetTickCount64`). Avec le demarrage rapide de Windows, une extinction
//! suivie d'un rallumage ne remet pas ce compteur a zero : seul un
//! redemarrage le fait. C'est precisement l'information utile.
//!
//! Formats repris de la table de chaines du binaire C++ :
//! `%d jour%s %d h %02d`, `%d h %02d`, `%d min`.

/// Niveau de couleur du compteur : vert sous 2 jours, orange de 2 a 7 jours,
/// rouge au-dela.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Fresh,
    Aging,
    Stale,
}

const MIN: u64 = 60;
const HOUR: u64 = 60 * MIN;
const DAY: u64 = 24 * HOUR;

/// Texte du compteur pour une duree en secondes.
pub fn format(secs: u64) -> String {
    let days = secs / DAY;
    let hours = (secs % DAY) / HOUR;
    let mins = (secs % HOUR) / MIN;
    if days > 0 {
        let s = if days > 1 { "s" } else { "" };
        if crate::i18n::en() {
            format!("{days} day{s} {hours} h {mins:02}")
        } else {
            format!("{days} jour{s} {hours} h {mins:02}")
        }
    } else if hours > 0 {
        format!("{hours} h {mins:02}")
    } else {
        format!("{mins} min")
    }
}

/// Niveau de couleur pour une duree en secondes.
pub fn level(secs: u64) -> Level {
    if secs < 2 * DAY {
        Level::Fresh
    } else if secs <= 7 * DAY {
        Level::Aging
    } else {
        Level::Stale
    }
}

/// Le seuil de redemarrage d'entretien (en heures, 0 = desactive) est-il
/// atteint ?
pub fn maintenance_due(secs: u64, threshold_hours: u32) -> bool {
    threshold_hours > 0 && secs >= threshold_hours as u64 * HOUR
}

/// Niveau de couleur, cale sur le seuil d'entretien : vert sous la moitie,
/// orange a partir de la moitie, rouge des que le seuil est atteint. Sans
/// seuil (0), les paliers fixes de [`level`].
pub fn level_for(secs: u64, threshold_hours: u32) -> Level {
    if threshold_hours == 0 {
        return level(secs);
    }
    let t = threshold_hours as u64 * HOUR;
    if secs >= t {
        Level::Stale
    } else if secs >= t / 2 {
        Level::Aging
    } else {
        Level::Fresh
    }
}

/// Duree courte, sans les minutes au-dela d'un jour : « 9 jours 4 h »,
/// « 7 h 05 », « 12 min ».
pub fn format_short(secs: u64) -> String {
    let days = secs / DAY;
    let hours = (secs % DAY) / HOUR;
    if days > 0 {
        let s = if days > 1 { "s" } else { "" };
        if crate::i18n::en() {
            format!("{days} day{s} {hours} h")
        } else {
            format!("{days} jour{s} {hours} h")
        }
    } else {
        format(secs)
    }
}

/// Seuil lisible en toutes lettres : « 5 jours », « 36 heures ».
pub fn threshold_label(hours: u32) -> String {
    if hours % 24 == 0 {
        let d = hours / 24;
        let s = if d > 1 { "s" } else { "" };
        if crate::i18n::en() {
            format!("{d} day{s}")
        } else {
            format!("{d} jour{s}")
        }
    } else {
        let s = if hours > 1 { "s" } else { "" };
        if crate::i18n::en() {
            format!("{hours} hour{s}")
        } else {
            format!("{hours} heure{s}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minutes_only() {
        assert_eq!(format(0), "0 min");
        assert_eq!(format(59 * MIN + 59), "59 min");
    }

    #[test]
    fn hours_and_minutes() {
        assert_eq!(format(HOUR), "1 h 00");
        assert_eq!(format(3 * HOUR + 5 * MIN), "3 h 05");
    }

    #[test]
    fn days_with_plural() {
        assert_eq!(format(DAY + 2 * HOUR + 7 * MIN), "1 jour 2 h 07");
        assert_eq!(format(6 * DAY), "6 jours 0 h 00");
    }

    #[test]
    fn color_thresholds() {
        assert_eq!(level(0), Level::Fresh);
        assert_eq!(level(2 * DAY - 1), Level::Fresh);
        assert_eq!(level(2 * DAY), Level::Aging);
        assert_eq!(level(7 * DAY), Level::Aging);
        assert_eq!(level(7 * DAY + 1), Level::Stale);
    }

    #[test]
    fn colors_follow_the_maintenance_threshold() {
        let t = 120; // 5 jours
        assert_eq!(level_for(0, t), Level::Fresh);
        assert_eq!(level_for(60 * HOUR - 1, t), Level::Fresh);
        assert_eq!(level_for(60 * HOUR, t), Level::Aging);
        assert_eq!(level_for(5 * DAY - 1, t), Level::Aging);
        assert_eq!(level_for(5 * DAY, t), Level::Stale);
        assert_eq!(level_for(3 * DAY, 0), level(3 * DAY));
    }

    #[test]
    fn maintenance_threshold() {
        assert!(!maintenance_due(10 * DAY, 0), "desactive");
        assert!(!maintenance_due(5 * DAY - 1, 120));
        assert!(maintenance_due(5 * DAY, 120));
        assert!(maintenance_due(36 * HOUR, 36));
    }

    #[test]
    fn short_texts() {
        assert_eq!(format_short(9 * DAY + 4 * HOUR + 59 * MIN), "9 jours 4 h");
        assert_eq!(format_short(7 * HOUR + 5 * MIN), "7 h 05");
        assert_eq!(threshold_label(120), "5 jours");
        assert_eq!(threshold_label(24), "1 jour");
        assert_eq!(threshold_label(36), "36 heures");
    }
}
