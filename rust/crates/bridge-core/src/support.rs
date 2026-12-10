//! Support prompt constants & rules (`SupportAsk.kt`).

pub const INSTAPAY_URL: &str = "https://ipn.eg/S/alimorgangranite/instapay/0efSwz";
pub const PAYPAL_URL: &str = "https://paypal.me/alimorgaan";
pub const INTERVAL_MS: i64 = 30 * 24 * 60 * 60 * 1000;
pub const CAR_PAGE_INTERVAL_MS: i64 = 7 * 24 * 60 * 60 * 1000;
pub const INSTAPAY_COLOR: u32 = 0xFF55_2B78;
pub const PAYPAL_GOLD: u32 = 0xFFFF_C439;

pub fn in_egypt(
    sim_country: Option<&str>,
    network_country: Option<&str>,
    timezone_id: &str,
) -> bool {
    if let Some(sim) = sim_country.filter(|s| !s.trim().is_empty()) {
        return sim.eq_ignore_ascii_case("eg");
    }
    if let Some(net) = network_country.filter(|s| !s.trim().is_empty()) {
        return net.eq_ignore_ascii_case("eg");
    }
    timezone_id == "Africa/Cairo"
}

pub fn is_due(helped: bool, supported: bool, last_shown_at: i64, now: i64, interval: i64) -> bool {
    helped
        && !supported
        && (last_shown_at == 0 || now < last_shown_at || now - last_shown_at >= interval)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_only_for_helped_non_supporters_every_thirty_days() {
        assert!(!is_due(false, false, 0, 1_000, INTERVAL_MS));
        assert!(!is_due(true, true, 0, 1_000, INTERVAL_MS));
        assert!(is_due(true, false, 0, 1_000, INTERVAL_MS));
        assert!(!is_due(
            true,
            false,
            1_000,
            1_000 + INTERVAL_MS - 1,
            INTERVAL_MS
        ));
        assert!(is_due(true, false, 1_000, 1_000 + INTERVAL_MS, INTERVAL_MS));
    }

    #[test]
    fn clock_moved_backwards_still_asks() {
        assert!(is_due(true, false, 1_000_000, 500_000, INTERVAL_MS));
    }

    #[test]
    fn egypt_comes_from_sim_then_network_then_timezone() {
        assert!(in_egypt(Some("EG"), None, "UTC"));
        assert!(!in_egypt(Some("ae"), Some("eg"), "Africa/Cairo"));
        assert!(in_egypt(None, Some("eg"), "UTC"));
        assert!(in_egypt(Some(""), Some(" "), "Africa/Cairo"));
        assert!(!in_egypt(None, None, "Europe/London"));
    }

    #[test]
    fn car_page_comes_back_weekly() {
        assert!(!is_due(
            true,
            false,
            1_000,
            1_000 + CAR_PAGE_INTERVAL_MS - 1,
            CAR_PAGE_INTERVAL_MS
        ));
        assert!(is_due(
            true,
            false,
            1_000,
            1_000 + CAR_PAGE_INTERVAL_MS,
            CAR_PAGE_INTERVAL_MS
        ));
    }
}
