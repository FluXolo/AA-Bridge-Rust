//! Astronomical Almanac solar altitude calculation matching `NightMode.kt`.

/// Sun below standard sunset altitude (-0.833 deg). Low-precision Astronomical Almanac formula.
pub fn is_night(latitude: f64, longitude: f64, epoch_millis: i64) -> bool {
    let n = (epoch_millis as f64) / 86_400_000.0 + 2_440_587.5 - 2_451_545.0;
    let mean_longitude = 280.460 + 0.985_647_4 * n;
    let anomaly = (357.528 + 0.985_600_3 * n).to_radians();
    let ecliptic_longitude =
        (mean_longitude + 1.915 * anomaly.sin() + 0.020 * (2.0 * anomaly).sin()).to_radians();
    let obliquity = (23.439 - 0.000_000_4 * n).to_radians();
    let declination = (obliquity.sin() * ecliptic_longitude.sin()).asin();
    let right_ascension = (obliquity.cos() * ecliptic_longitude.sin())
        .atan2(ecliptic_longitude.cos())
        .to_degrees();
    let sidereal_degrees = (18.697_374_558 + 24.065_709_824_419_08 * n) * 15.0;
    let hour_angle = (sidereal_degrees + longitude - right_ascension).to_radians();
    let lat = latitude.to_radians();
    let altitude = (lat.sin() * declination.sin()
        + lat.cos() * declination.cos() * hour_angle.cos())
    .asin()
    .to_degrees();
    altitude < -0.833
}

#[cfg(test)]
mod tests {
    use super::is_night;

    // 2026-11-07T00:00:00+02:00[Africa/Cairo] = 2026-11-06T22:00:00Z.
    // Verified: 2026-11-07T00:00:00Z = 1794009600_000 ms (1794009600s since epoch).
    fn cairo_ms(hour: i64, minute: i64) -> i64 {
        // 2026-11-07 is 20764 days after 1970-01-01:
        // (2026-1970)=56y; leap days 1972..2024 = 14 -> 56*365+14 = 20454 + Jan..Oct (304) + 6 = 20764.
        let utc_midnight_ms = 20_764i64 * 86_400_000;
        let cairo_offset_ms = 2 * 3_600_000; // +02:00
        utc_midnight_ms + (hour * 3_600_000 + minute * 60_000) - cairo_offset_ms
    }

    #[test]
    fn flips_within_minutes_of_cairo_real_sunrise_and_sunset() {
        let cases = [
            (6, 6, true),
            (6, 20, false),
            (12, 0, false),
            (16, 56, false),
            (17, 10, true),
            (23, 0, true),
        ];
        for (h, m, expected) in cases {
            assert_eq!(
                expected,
                is_night(30.04, 31.24, cairo_ms(h, m)),
                "mismatch at {h:02}:{m:02}"
            );
        }
    }
}
