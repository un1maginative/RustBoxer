//! Games whose rules forbid input broadcasting. Add new entries here.

/// True if a window with this title must never send or receive broadcast input
pub fn is_blocked_title(title: &str) -> bool {
    // EVE Online
    title == "EVE" || title.starts_with("EVE - ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_only_listed_games() {
        assert!(is_blocked_title("EVE"));
        assert!(is_blocked_title("EVE - Test"));
        assert!(!is_blocked_title("Everquest"));
    }
}
