//! Logit risk probability \(P\) and per-class EALD uint8 levels for one 2D slice.

use ndarray::Array2;

use crate::coefs::{ClassCoefs, CoefsConfig, CutpointsConfig};
use crate::risk_level::level_from_p;

/// Risk probability in \[0, 1\] from class coefficients.
/// Units: angin knot, gelombang m, arus cm/s.
#[inline]
pub fn risk_probability(coefs: &ClassCoefs, angin: f64, gelombang: f64, arus: f64) -> f64 {
    let z = coefs.intercept + coefs.angin * angin + coefs.gelombang * gelombang + coefs.arus * arus;
    1.0 / (1.0 + (-z).exp())
}

/// Per-class uint8 EALD levels for one time slice (wave grid).
#[derive(Debug, Clone)]
pub struct SliceLevels {
    pub nelayan: Array2<u8>,
    pub tongkang: Array2<u8>,
    pub ferry: Array2<u8>,
    pub kapal_besar: Array2<u8>,
}

#[inline]
fn is_invalid(v: f32, fill: f32) -> bool {
    v.is_nan() || (!fill.is_nan() && v == fill)
}

fn level_one(
    coefs: &ClassCoefs,
    angin: &Array2<f32>,
    hs: &Array2<f32>,
    arus: &Array2<f32>,
    valid: &Array2<bool>,
    cut: &CutpointsConfig,
) -> Array2<u8> {
    let (nlat, nlon) = angin.dim();
    let mut out = Array2::<u8>::from_elem((nlat, nlon), cut.encoding.nodata);
    for i in 0..nlat {
        for j in 0..nlon {
            if !valid[[i, j]] {
                continue;
            }
            let p = risk_probability(
                coefs,
                f64::from(angin[[i, j]]),
                f64::from(hs[[i, j]]),
                f64::from(arus[[i, j]]),
            );
            out[[i, j]] = level_from_p(p, cut);
        }
    }
    out
}

/// Build 4 class uint8 levels from angin (knot), hs (m), u/v current (cm/s components).
pub fn compute_slice_levels(
    angin_knot: &Array2<f32>,
    hs: &Array2<f32>,
    u: &Array2<f32>,
    v: &Array2<f32>,
    hs_fill: f32,
    coefs: &CoefsConfig,
    cut: &CutpointsConfig,
) -> SliceLevels {
    let (nlat, nlon) = hs.dim();
    let mut arus = Array2::<f32>::from_elem((nlat, nlon), f32::NAN);
    let mut valid = Array2::<bool>::from_elem((nlat, nlon), false);

    for i in 0..nlat {
        for j in 0..nlon {
            let h = hs[[i, j]];
            let a = angin_knot[[i, j]];
            let cu = u[[i, j]];
            let cv = v[[i, j]];
            if is_invalid(h, hs_fill) || a.is_nan() || cu.is_nan() || cv.is_nan() {
                continue;
            }
            arus[[i, j]] = (cu * cu + cv * cv).sqrt();
            valid[[i, j]] = true;
        }
    }

    SliceLevels {
        nelayan: level_one(&coefs.classes.nelayan, angin_knot, hs, &arus, &valid, cut),
        tongkang: level_one(&coefs.classes.tongkang, angin_knot, hs, &arus, &valid, cut),
        ferry: level_one(&coefs.classes.ferry, angin_knot, hs, &arus, &valid, cut),
        kapal_besar: level_one(
            &coefs.classes.kapal_besar,
            angin_knot,
            hs,
            &arus,
            &valid,
            cut,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coefs::{Classes, Encoding};

    fn test_coefs() -> CoefsConfig {
        CoefsConfig {
            version: "test".into(),
            ms_to_knot: 1.94384,
            classes: Classes {
                nelayan: ClassCoefs {
                    label: "Nelayan".into(),
                    intercept: -7.2818,
                    angin: 0.2851,
                    gelombang: 2.9762,
                    arus: 0.0425,
                },
                tongkang: ClassCoefs {
                    label: "Tongkang".into(),
                    intercept: -7.4916,
                    angin: 0.2564,
                    gelombang: 2.7330,
                    arus: 0.0432,
                },
                ferry: ClassCoefs {
                    label: "Ferry".into(),
                    intercept: -8.5064,
                    angin: 0.2840,
                    gelombang: 2.1571,
                    arus: 0.0320,
                },
                kapal_besar: ClassCoefs {
                    label: "Kapal Besar".into(),
                    intercept: -7.4801,
                    angin: 0.1453,
                    gelombang: 1.1492,
                    arus: 0.0284,
                },
            },
        }
    }

    fn test_cut() -> CutpointsConfig {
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
    fn calm_pixel_is_low_for_all_classes() {
        let coefs = test_coefs();
        let cut = test_cut();
        // Calm sea: 5 kt, 0.3 m, ~10 cm/s current → P well below 0.30
        let angin = Array2::from_elem((1, 1), 5.0f32);
        let hs = Array2::from_elem((1, 1), 0.3f32);
        let u = Array2::from_elem((1, 1), 10.0f32);
        let v = Array2::from_elem((1, 1), 0.0f32);
        let levels = compute_slice_levels(&angin, &hs, &u, &v, f32::NAN, &coefs, &cut);
        assert_eq!(levels.nelayan[[0, 0]], 2);
        assert_eq!(levels.tongkang[[0, 0]], 2);
        assert_eq!(levels.ferry[[0, 0]], 2);
        assert_eq!(levels.kapal_besar[[0, 0]], 2);
    }

    #[test]
    fn bmkg_nelayan_anchor_is_high() {
        let coefs = test_coefs();
        let cut = test_cut();
        // BMKG nelayan HIGH anchor: 15 kt, 1.25 m, A=0 → P≈0.67 → level 4
        let angin = Array2::from_elem((1, 1), 15.0f32);
        let hs = Array2::from_elem((1, 1), 1.25f32);
        let u = Array2::from_elem((1, 1), 0.0f32);
        let v = Array2::from_elem((1, 1), 0.0f32);
        let levels = compute_slice_levels(&angin, &hs, &u, &v, f32::NAN, &coefs, &cut);
        assert_eq!(levels.nelayan[[0, 0]], 4);
        // Same metocean: kapal_besar less sensitive → typically lower category
        assert!(levels.kapal_besar[[0, 0]] < levels.nelayan[[0, 0]]);
    }

    #[test]
    fn invalid_hs_is_nodata() {
        let coefs = test_coefs();
        let cut = test_cut();
        let angin = Array2::from_elem((1, 1), 10.0f32);
        let hs = Array2::from_elem((1, 1), -9999.0f32);
        let u = Array2::from_elem((1, 1), 0.0f32);
        let v = Array2::from_elem((1, 1), 0.0f32);
        let levels = compute_slice_levels(&angin, &hs, &u, &v, -9999.0, &coefs, &cut);
        assert_eq!(levels.nelayan[[0, 0]], 0);
        assert_eq!(levels.ferry[[0, 0]], 0);
    }

    #[test]
    fn wind_must_be_knot_not_raw_ms() {
        let coefs = test_coefs();
        // 10 m/s raw without conversion vs 10*1.94384 knot → different P
        let p_ms_as_if_knot = risk_probability(&coefs.classes.nelayan, 10.0, 1.0, 0.0);
        let p_knot = risk_probability(&coefs.classes.nelayan, 10.0 * 1.94384, 1.0, 0.0);
        assert!(p_knot > p_ms_as_if_knot);
        assert!((p_knot - p_ms_as_if_knot).abs() > 0.05);
    }
}
