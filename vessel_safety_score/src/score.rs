//! Logit safety-score for one 2D metocean slice (transient per time step).

use ndarray::Array2;

use crate::coefs::{ClassCoefs, CoefsConfig};

#[derive(Debug, Clone)]
pub struct SliceScores {
    pub nelayan: Array2<f32>,
    pub tongkang: Array2<f32>,
    pub ferry: Array2<f32>,
    pub kapal_besar: Array2<f32>,
}

#[inline]
fn is_invalid(v: f32, fill: f32) -> bool {
    v.is_nan() || (!fill.is_nan() && v == fill)
}

#[inline]
pub fn safety_score(coefs: &ClassCoefs, angin: f64, gelombang: f64, arus: f64) -> f64 {
    let z = coefs.intercept + coefs.angin * angin + coefs.gelombang * gelombang + coefs.arus * arus;
    let p = 1.0 / (1.0 + (-z).exp());
    (1.0 - p) * 100.0
}

fn score_one(
    coefs: &ClassCoefs,
    angin: &Array2<f32>,
    hs: &Array2<f32>,
    arus: &Array2<f32>,
    valid: &Array2<bool>,
) -> Array2<f32> {
    let (nlat, nlon) = angin.dim();
    let mut out = Array2::<f32>::from_elem((nlat, nlon), f32::NAN);
    for i in 0..nlat {
        for j in 0..nlon {
            if !valid[[i, j]] {
                continue;
            }
            out[[i, j]] = safety_score(
                coefs,
                f64::from(angin[[i, j]]),
                f64::from(hs[[i, j]]),
                f64::from(arus[[i, j]]),
            ) as f32;
        }
    }
    out
}

/// Build 4 class scores from angin (knot), hs (m), u/v current (cm/s components).
pub fn compute_slice_scores(
    angin_knot: &Array2<f32>,
    hs: &Array2<f32>,
    u: &Array2<f32>,
    v: &Array2<f32>,
    hs_fill: f32,
    coefs: &CoefsConfig,
) -> SliceScores {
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

    SliceScores {
        nelayan: score_one(&coefs.classes.nelayan, angin_knot, hs, &arus, &valid),
        tongkang: score_one(&coefs.classes.tongkang, angin_knot, hs, &arus, &valid),
        ferry: score_one(&coefs.classes.ferry, angin_knot, hs, &arus, &valid),
        kapal_besar: score_one(&coefs.classes.kapal_besar, angin_knot, hs, &arus, &valid),
    }
}
