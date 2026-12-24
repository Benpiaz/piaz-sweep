//! Sizes as people read them.

/// Bytes per KB: 1000 on macOS, like Finder; 1024 elsewhere, like Explorer.
pub const UNIT: u64 = if cfg!(target_os = "macos") { 1000 } else { 1024 };

/// A short size such as `1.24 GB`.
pub fn size(bytes: u64) -> String {
    if bytes < UNIT {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / UNIT as f64;
    let mut unit = 0;
    while value >= UNIT as f64 && unit < 3 {
        value /= UNIT as f64;
        unit += 1;
    }
    let digits = if value >= 100.0 {
        0
    } else if value >= 10.0 || unit < 2 {
        1
    } else {
        2
    };
    format!("{value:.digits$} {}", ["KB", "MB", "GB", "TB"][unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_unit_and_precision() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(UNIT - 1), format!("{} B", UNIT - 1));
        assert_eq!(size(UNIT * 3 / 2), "1.5 KB");
        assert_eq!(size(UNIT.pow(3) * 5 / 4), "1.25 GB");
        assert_eq!(size(UNIT.pow(3) * 250), "250 GB");
        assert_eq!(size(UNIT.pow(5)), format!("{UNIT} TB"));
    }
}
