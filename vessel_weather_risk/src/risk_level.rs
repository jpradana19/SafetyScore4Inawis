//! EALD cutpoints → uint8 map encoding.

use crate::coefs::CutpointsConfig;

/// Map risk probability \(P\) to product uint8 (0 / 2 / 3 / 4).
#[inline]
pub fn level_from_p(p: f64, cut: &CutpointsConfig) -> u8 {
    if !p.is_finite() {
        return cut.encoding.nodata;
    }
    if p >= cut.high {
        cut.encoding.high
    } else if p >= cut.low {
        cut.encoding.moderate
    } else {
        cut.encoding.low
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coefs::Encoding;

    fn cut() -> CutpointsConfig {
        CutpointsConfig {
            method: "EALD-BMKG-2026".into(),
            temporal_aggregation: "daily_max_utc".into(),
            low: 0.30,
            high: 0.60,
            encoding: Encoding {
                nodata: 0,
                low: 2,
                moderate: 3,
                high: 4,
            },
        }
    }

    #[test]
    fn level_from_p_boundaries() {
        let c = cut();
        assert_eq!(level_from_p(0.0, &c), 2);
        assert_eq!(level_from_p(0.299999, &c), 2);
        assert_eq!(level_from_p(0.30, &c), 3);
        assert_eq!(level_from_p(0.599999, &c), 3);
        assert_eq!(level_from_p(0.60, &c), 4);
        assert_eq!(level_from_p(1.0, &c), 4);
        assert_eq!(level_from_p(f64::NAN, &c), 0);
        assert_eq!(level_from_p(f64::INFINITY, &c), 0);
    }
}
