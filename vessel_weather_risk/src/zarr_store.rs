//! Filesystem Zarr helpers: wave / flow / atmos slices + bilinear regrid.

use std::path::Path;
use std::sync::Arc;

use anyhow::{bail, Context, Result};
use ndarray::{Array2, ArrayD};
use zarrs::array::{Array, ArraySubset};
use zarrs::filesystem::FilesystemStore;

pub fn open_fs_store(path: &Path) -> Result<Arc<FilesystemStore>> {
    let store = FilesystemStore::new(path)
        .with_context(|| format!("FilesystemStore::new({})", path.display()))?;
    Ok(Arc::new(store))
}

pub fn zpath(name: &str) -> String {
    format!("/{name}")
}

fn squeeze_to_2d(arr: ArrayD<f32>) -> Result<Array2<f32>> {
    let shape = arr.shape().to_vec();
    match shape.len() {
        2 => arr.into_dimensionality::<ndarray::Ix2>().context("cast 2D"),
        3 if shape[0] == 1 => Ok(arr.into_shape_with_order((shape[1], shape[2]))?),
        4 if shape[0] == 1 && shape[1] == 1 => Ok(arr.into_shape_with_order((shape[2], shape[3]))?),
        _ => bail!("expected squeezable 2D array, got shape {shape:?}"),
    }
}

fn to_f32_array(data: ArrayD<f64>) -> ArrayD<f32> {
    data.mapv(|v| v as f32)
}

pub fn read_coord_f64(store: &Arc<FilesystemStore>, name: &str) -> Result<Vec<f64>> {
    let arr = Array::open(store.clone(), &zpath(name)).with_context(|| format!("open /{name}"))?;
    let subset = arr.subset_all();
    if let Ok(data) = arr.retrieve_array_subset_ndarray::<f64>(&subset) {
        return Ok(data.iter().copied().collect());
    }
    if let Ok(data) = arr.retrieve_array_subset_ndarray::<f32>(&subset) {
        return Ok(data.iter().map(|v| f64::from(*v)).collect());
    }
    if let Ok(data) = arr.retrieve_array_subset_ndarray::<i32>(&subset) {
        return Ok(data.iter().map(|v| f64::from(*v)).collect());
    }
    if let Ok(data) = arr.retrieve_array_subset_ndarray::<i64>(&subset) {
        return Ok(data.iter().map(|v| *v as f64).collect());
    }
    bail!("unsupported dtype for coord {name}")
}

/// Read CF `units` attribute from a coordinate array, if present.
pub fn read_coord_units(store: &Arc<FilesystemStore>, name: &str) -> Option<String> {
    let arr = Array::open(store.clone(), &zpath(name)).ok()?;
    arr.attributes()
        .get("units")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

/// Convert atmos time values to hours-since-1970-01-01 (same as wave/flow).
/// Handles units like `hours since 2026-11-19` (baserun-relative).
pub fn atmos_time_to_unix_hours(raw: &[f64], units: &str, wave_t0: f64) -> Result<Vec<f64>> {
    let units_l = units.to_ascii_lowercase();
    if units_l.contains("1970") {
        return Ok(raw.to_vec());
    }
    if let Some(rest) = units_l.strip_prefix("hours since ") {
        let date = rest.trim().split('t').next().unwrap_or(rest).trim();
        // YYYY-MM-DD or YYYY-MM-DD HH:MM:SS
        let naive = if date.len() >= 19 {
            chrono::NaiveDateTime::parse_from_str(&date[..19], "%Y-%m-%d %H:%M:%S").or_else(|_| {
                chrono::NaiveDateTime::parse_from_str(&date[..19], "%Y-%m-%dT%H:%M:%S")
            })
        } else {
            chrono::NaiveDate::parse_from_str(&date[..10], "%Y-%m-%d")
                .map(|d| d.and_hms_opt(0, 0, 0).unwrap())
        };
        if let Ok(ndt) = naive {
            let epoch =
                chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(ndt, chrono::Utc);
            let base = epoch.timestamp() as f64 / 3600.0;
            return Ok(raw.iter().map(|h| base + *h).collect());
        }
    }
    // Fallback: treat as hours offset from wave start
    eprintln!(
        "[vessel_weather_risk] WARN atmos time units `{units}` unparsed — offset by wave_t0={wave_t0}"
    );
    Ok(raw.iter().map(|h| wave_t0 + *h).collect())
}

pub fn read_wave_slice_2d(
    store: &Arc<FilesystemStore>,
    var: &str,
    time_index: u64,
) -> Result<Array2<f32>> {
    let arr = Array::open(store.clone(), &zpath(var)).with_context(|| format!("open /{var}"))?;
    let shape = arr.shape();
    if shape.len() != 3 {
        bail!("{var} expected rank 3 [time,lat,lon], got {shape:?}");
    }
    if time_index >= shape[0] {
        bail!("time_index {time_index} out of range for {var}");
    }
    let subset =
        ArraySubset::new_with_ranges(&[time_index..(time_index + 1), 0..shape[1], 0..shape[2]]);
    let data = arr
        .retrieve_array_subset_ndarray::<f32>(&subset)
        .with_context(|| format!("read {var} time={time_index}"))?;
    squeeze_to_2d(data)
}

pub fn read_flow_slice_2d(
    store: &Arc<FilesystemStore>,
    var: &str,
    time_index: u64,
    depth_index: u64,
) -> Result<Array2<f32>> {
    let arr = Array::open(store.clone(), &zpath(var)).with_context(|| format!("open /{var}"))?;
    let shape = arr.shape();
    if shape.len() != 4 {
        bail!("{var} expected rank 4 [time,depth,lat,lon], got {shape:?}");
    }
    if time_index >= shape[0] || depth_index >= shape[1] {
        bail!("index out of range for {var}");
    }
    let subset = ArraySubset::new_with_ranges(&[
        time_index..(time_index + 1),
        depth_index..(depth_index + 1),
        0..shape[2],
        0..shape[3],
    ]);
    let data_f32 = if let Ok(data) = arr.retrieve_array_subset_ndarray::<f32>(&subset) {
        data
    } else {
        let data = arr
            .retrieve_array_subset_ndarray::<f64>(&subset)
            .with_context(|| format!("read {var} f64"))?;
        to_f32_array(data)
    };
    squeeze_to_2d(data_f32)
}

pub fn read_atmos_slice_2d(
    store: &Arc<FilesystemStore>,
    var: &str,
    time_index: u64,
) -> Result<Array2<f32>> {
    read_wave_slice_2d(store, var, time_index)
}

pub fn nearest_time_index(time_hours: &[f64], target_hours: f64) -> usize {
    if time_hours.is_empty() {
        return 0;
    }
    let mut best = 0usize;
    let mut best_dist = (time_hours[0] - target_hours).abs();
    for (i, &t) in time_hours.iter().enumerate().skip(1) {
        let d = (t - target_hours).abs();
        if d < best_dist {
            best = i;
            best_dist = d;
        }
    }
    best
}

/// Find atmos indices t0,t1 bracketing `t` (hours). None if outside range.
pub fn atmos_bracket(atmos_time: &[f64], t: f64) -> Option<(usize, usize, f64)> {
    if atmos_time.is_empty() {
        return None;
    }
    let first = atmos_time[0];
    let last = *atmos_time.last().unwrap();
    if t < first || t > last {
        return None;
    }
    // Find rightmost i where atmos_time[i] <= t
    let mut i1 = 0usize;
    for (i, &at) in atmos_time.iter().enumerate() {
        if at <= t {
            i1 = i;
        } else {
            break;
        }
    }
    if (atmos_time[i1] - t).abs() < 1e-9 {
        return Some((i1, i1, 0.0));
    }
    if i1 + 1 >= atmos_time.len() {
        return Some((i1, i1, 0.0));
    }
    let i0 = i1;
    let i1 = i0 + 1;
    let t0 = atmos_time[i0];
    let t1 = atmos_time[i1];
    let a = if (t1 - t0).abs() < 1e-12 {
        0.0
    } else {
        (t - t0) / (t1 - t0)
    };
    Some((i0, i1, a))
}

/// Monotonic direction of a 1D coordinate axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisOrientation {
    Ascending,
    Descending,
}

impl AxisOrientation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ascending => "ascending",
            Self::Descending => "descending",
        }
    }
}

/// Detect strictly monotonic orientation. Fails hard on short/flat/NaN/non-monotonic axes.
pub fn axis_orientation(coords: &[f64]) -> Result<AxisOrientation> {
    if coords.len() < 2 {
        bail!("coordinate axis length {} < 2", coords.len());
    }
    if coords.iter().any(|c| !c.is_finite()) {
        bail!("coordinate axis contains non-finite values");
    }
    let first = coords[0];
    let last = *coords.last().unwrap();
    let span = last - first;
    if span.abs() < 1e-12 {
        bail!("coordinate axis span ~0 (first={first}, last={last})");
    }
    let ascending = span > 0.0;
    for w in coords.windows(2) {
        let d = w[1] - w[0];
        if d.abs() < 1e-15 {
            bail!("coordinate axis has duplicate consecutive values");
        }
        if ascending && d <= 0.0 {
            bail!("coordinate axis claimed ascending but is non-monotonic");
        }
        if !ascending && d >= 0.0 {
            bail!("coordinate axis claimed descending but is non-monotonic");
        }
    }
    Ok(if ascending {
        AxisOrientation::Ascending
    } else {
        AxisOrientation::Descending
    })
}

/// Bracket `x` on a monotonic axis.
///
/// Returns `(i0, t)` where the sample uses array neighbors `(i0, i0+1)` and
/// `coord ≈ (1-t)*coords[i0] + t*coords[i0+1]`. Valid for ascending **and**
/// descending axes. Values outside the domain clamp to the nearer edge.
pub fn bracket_1d(coords: &[f64], x: f64) -> Result<(usize, f64)> {
    let orient = axis_orientation(coords)?;
    let n = coords.len();
    debug_assert!(n >= 2);

    // Outside domain → clamp to edge pair.
    let (lo, hi) = match orient {
        AxisOrientation::Ascending => (coords[0], coords[n - 1]),
        AxisOrientation::Descending => (coords[n - 1], coords[0]),
    };
    if x <= lo {
        return Ok(match orient {
            AxisOrientation::Ascending => (0, 0.0),
            AxisOrientation::Descending => (n - 2, 1.0),
        });
    }
    if x >= hi {
        return Ok(match orient {
            AxisOrientation::Ascending => (n - 2, 1.0),
            AxisOrientation::Descending => (0, 0.0),
        });
    }

    // Binary search with orientation-aware ordering. On an exact hit, prefer the
    // pair that starts at the hit (`i0=hit, t=0`) when possible so identity
    // regrids stay node-aligned.
    let found = match orient {
        AxisOrientation::Ascending => {
            coords.binary_search_by(|c| c.partial_cmp(&x).unwrap_or(std::cmp::Ordering::Equal))
        }
        AxisOrientation::Descending => {
            coords.binary_search_by(|c| x.partial_cmp(c).unwrap_or(std::cmp::Ordering::Equal))
        }
    };

    let (i0, t) = match found {
        Ok(i) if i < n - 1 => (i, 0.0),
        Ok(i) => (i - 1, 1.0), // exact hit on last node
        Err(0) => (0, 0.0),
        Err(i) if i >= n => (n - 2, 1.0),
        Err(i_hi) => {
            let i0 = i_hi - 1;
            let den = coords[i0 + 1] - coords[i0];
            let t = if den.abs() < 1e-15 {
                0.0
            } else {
                ((x - coords[i0]) / den).clamp(0.0, 1.0)
            };
            (i0, t)
        }
    };
    Ok((i0, t))
}

/// Precomputed bilinear weights from source (atmos) grid → dest (wave) points.
///
/// Invariant: sample uses array neighbors `(i0, i0+1)` / `(j0, j0+1)` with
/// `wy`/`wx` the weight toward the `+1` index. Works for ascending or descending
/// source axes.
#[derive(Clone)]
pub struct RegridMap {
    pub i0: Vec<usize>,
    pub j0: Vec<usize>,
    pub wy: Vec<f32>,
    pub wx: Vec<f32>,
    pub nlat_dst: usize,
    pub nlon_dst: usize,
    pub src_lat_orient: AxisOrientation,
    pub src_lon_orient: AxisOrientation,
}

impl RegridMap {
    pub fn build(
        src_lat: &[f64],
        src_lon: &[f64],
        dst_lat: &[f64],
        dst_lon: &[f64],
    ) -> Result<Self> {
        let src_lat_orient = axis_orientation(src_lat).context("src_lat orientation")?;
        let src_lon_orient = axis_orientation(src_lon).context("src_lon orientation")?;

        let nlat_dst = dst_lat.len();
        let nlon_dst = dst_lon.len();
        if nlat_dst == 0 || nlon_dst == 0 {
            bail!("destination grid is empty ({nlat_dst}x{nlon_dst})");
        }
        let n = nlat_dst * nlon_dst;
        let mut i0 = vec![0usize; n];
        let mut j0 = vec![0usize; n];
        let mut wy = vec![0f32; n];
        let mut wx = vec![0f32; n];

        // Precompute lat brackets once per row.
        let mut lat_brackets = Vec::with_capacity(nlat_dst);
        for &y in dst_lat {
            lat_brackets
                .push(bracket_1d(src_lat, y).with_context(|| format!("bracket lat y={y}"))?);
        }
        let mut lon_brackets = Vec::with_capacity(nlon_dst);
        for &x in dst_lon {
            lon_brackets
                .push(bracket_1d(src_lon, x).with_context(|| format!("bracket lon x={x}"))?);
        }

        for iy in 0..nlat_dst {
            let (ia, ty) = lat_brackets[iy];
            for ix in 0..nlon_dst {
                let (ja, tx) = lon_brackets[ix];
                let k = iy * nlon_dst + ix;
                i0[k] = ia;
                j0[k] = ja;
                wy[k] = ty as f32;
                wx[k] = tx as f32;
            }
        }

        Ok(Self {
            i0,
            j0,
            wy,
            wx,
            nlat_dst,
            nlon_dst,
            src_lat_orient,
            src_lon_orient,
        })
    }

    pub fn apply(&self, src: &Array2<f32>) -> Array2<f32> {
        let (nsy, nsx) = src.dim();
        let mut out = Array2::<f32>::from_elem((self.nlat_dst, self.nlon_dst), f32::NAN);
        for iy in 0..self.nlat_dst {
            for ix in 0..self.nlon_dst {
                let k = iy * self.nlon_dst + ix;
                let ia = self.i0[k];
                let ja = self.j0[k];
                let ib = (ia + 1).min(nsy.saturating_sub(1));
                let jb = (ja + 1).min(nsx.saturating_sub(1));
                let ty = self.wy[k] as f64;
                let tx = self.wx[k] as f64;
                let v00 = src[[ia, ja]];
                let v01 = src[[ia, jb]];
                let v10 = src[[ib, ja]];
                let v11 = src[[ib, jb]];
                if v00.is_nan() || v01.is_nan() || v10.is_nan() || v11.is_nan() {
                    // nearest valid
                    let mut best = f32::NAN;
                    let mut best_w = -1.0f64;
                    for (w, vv) in [
                        ((1.0 - ty) * (1.0 - tx), v00),
                        ((1.0 - ty) * tx, v01),
                        (ty * (1.0 - tx), v10),
                        (ty * tx, v11),
                    ] {
                        if !vv.is_nan() && w >= best_w {
                            best_w = w;
                            best = vv;
                        }
                    }
                    out[[iy, ix]] = best;
                } else {
                    let a = f64::from(v00) * (1.0 - tx) + f64::from(v01) * tx;
                    let b = f64::from(v10) * (1.0 - tx) + f64::from(v11) * tx;
                    out[[iy, ix]] = (a * (1.0 - ty) + b * ty) as f32;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ndarray::Array2;

    fn linspace(start: f64, stop: f64, n: usize) -> Vec<f64> {
        if n == 1 {
            return vec![start];
        }
        let step = (stop - start) / (n as f64 - 1.0);
        (0..n).map(|i| start + step * i as f64).collect()
    }

    #[test]
    fn orientation_ascending_descending_and_errors() {
        assert_eq!(
            axis_orientation(&[1.0, 2.0, 3.0]).unwrap(),
            AxisOrientation::Ascending
        );
        assert_eq!(
            axis_orientation(&[3.0, 2.0, 1.0]).unwrap(),
            AxisOrientation::Descending
        );
        assert!(axis_orientation(&[1.0]).is_err());
        assert!(axis_orientation(&[1.0, 1.0]).is_err());
        assert!(axis_orientation(&[1.0, 3.0, 2.0]).is_err());
        assert!(axis_orientation(&[3.0, 1.0, 2.0]).is_err());
        assert!(axis_orientation(&[1.0, f64::NAN, 3.0]).is_err());
    }

    #[test]
    fn bracket_ascending_and_descending() {
        let asc = linspace(-15.0, 15.0, 31); // step 1
        let (i0, t) = bracket_1d(&asc, 0.0).unwrap();
        assert_eq!(i0, 15);
        assert!((t - 0.0).abs() < 1e-12);
        let (i0, t) = bracket_1d(&asc, 0.25).unwrap();
        assert_eq!(i0, 15);
        assert!((t - 0.25).abs() < 1e-12);

        let desc: Vec<f64> = asc.iter().rev().copied().collect();
        let (i0, t) = bracket_1d(&desc, 0.0).unwrap();
        // desc[15] == 0.0
        assert!(((1.0 - t) * desc[i0] + t * desc[i0 + 1] - 0.0).abs() < 1e-12);
        let (i0, t) = bracket_1d(&desc, -5.0).unwrap();
        assert!(((1.0 - t) * desc[i0] + t * desc[i0 + 1] + 5.0).abs() < 1e-12);
        let (i0, t) = bracket_1d(&desc, 5.0).unwrap();
        assert!(((1.0 - t) * desc[i0] + t * desc[i0 + 1] - 5.0).abs() < 1e-12);
    }

    #[test]
    fn bracket_clamps_outside_domain() {
        let asc = vec![0.0, 1.0, 2.0];
        assert_eq!(bracket_1d(&asc, -10.0).unwrap(), (0, 0.0));
        assert_eq!(bracket_1d(&asc, 10.0).unwrap(), (1, 1.0));

        let desc = vec![2.0, 1.0, 0.0];
        assert_eq!(bracket_1d(&desc, -10.0).unwrap(), (1, 1.0)); // south/low edge at last
        assert_eq!(bracket_1d(&desc, 10.0).unwrap(), (0, 0.0)); // high edge at first
    }

    #[test]
    fn regrid_ascending_identity() {
        let lat = linspace(-2.0, 2.0, 5);
        let lon = linspace(100.0, 104.0, 5);
        let map = RegridMap::build(&lat, &lon, &lat, &lon).unwrap();
        let mut src = Array2::<f32>::zeros((5, 5));
        for i in 0..5 {
            for j in 0..5 {
                src[[i, j]] = (i * 10 + j) as f32;
            }
        }
        let out = map.apply(&src);
        for i in 0..5 {
            for j in 0..5 {
                assert!(
                    (out[[i, j]] - src[[i, j]]).abs() < 1e-4,
                    "identity fail at {i},{j}: {} vs {}",
                    out[[i, j]],
                    src[[i, j]]
                );
            }
        }
    }

    #[test]
    fn regrid_descending_lat_linear_field_no_equator_seam() {
        // OFS-like: lat descending, lon ascending.
        let src_lat = linspace(25.0, -25.0, 101); // step 0.5
        let src_lon = linspace(70.0, 165.0, 96);
        let dst_lat = linspace(-15.0, 15.0, 61); // step 0.5, includes 0
        let dst_lon = linspace(90.0, 145.0, 56);

        let map = RegridMap::build(&src_lat, &src_lon, &dst_lat, &dst_lon).unwrap();
        assert_eq!(map.src_lat_orient, AxisOrientation::Descending);
        assert_eq!(map.src_lon_orient, AxisOrientation::Ascending);

        // Field f(lat,lon) = lat on source grid.
        let mut src = Array2::<f32>::zeros((src_lat.len(), src_lon.len()));
        for (i, &y) in src_lat.iter().enumerate() {
            for j in 0..src_lon.len() {
                src[[i, j]] = y as f32;
            }
        }
        let out = map.apply(&src);

        // Values should match destination lat; no fake equator jump.
        let eq = dst_lat
            .iter()
            .position(|&y| (y - 0.0).abs() < 1e-9)
            .expect("dst includes equator");
        for (i, &y) in dst_lat.iter().enumerate() {
            for j in 0..dst_lon.len() {
                let got = out[[i, j]];
                assert!(
                    (got as f64 - y).abs() < 1e-3,
                    "linear lat field mismatch at lat={y}: got {got}"
                );
            }
        }
        // Neighbor jump across equator must be ~dst step, not a hemisphere flip.
        let jump: Vec<f32> = (0..dst_lon.len())
            .map(|j| (out[[eq, j]] - out[[eq - 1, j]]).abs())
            .collect();
        let median = {
            let mut v = jump;
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            v[v.len() / 2]
        };
        let step = (dst_lat[eq] - dst_lat[eq - 1]).abs() as f32;
        assert!(
            median < step * 2.0 + 1e-3,
            "equator seam detected: median |Δ|={median}, expected ~{step}"
        );
    }

    #[test]
    fn regrid_constant_field() {
        let src_lat = linspace(10.0, -10.0, 21);
        let src_lon = linspace(90.0, 110.0, 21);
        let dst_lat = linspace(-5.0, 5.0, 11);
        let dst_lon = linspace(95.0, 105.0, 11);
        let map = RegridMap::build(&src_lat, &src_lon, &dst_lat, &dst_lon).unwrap();
        let src = Array2::<f32>::from_elem((src_lat.len(), src_lon.len()), 7.5);
        let out = map.apply(&src);
        for v in out.iter() {
            assert!((v - 7.5).abs() < 1e-5, "got {v}");
        }
    }

    #[test]
    fn regrid_rejects_non_monotonic() {
        let bad_lat = vec![1.0, 2.0, 1.5];
        let lon = vec![90.0, 91.0, 92.0];
        let dst_lat = vec![1.2];
        let dst_lon = vec![90.5];
        assert!(RegridMap::build(&bad_lat, &lon, &dst_lat, &dst_lon).is_err());
    }

    #[test]
    fn regrid_lon_descending() {
        let src_lat = linspace(-5.0, 5.0, 11);
        let src_lon = linspace(110.0, 90.0, 21); // descending lon
        let dst_lat = linspace(-2.0, 2.0, 5);
        let dst_lon = linspace(95.0, 105.0, 5);
        let map = RegridMap::build(&src_lat, &src_lon, &dst_lat, &dst_lon).unwrap();
        assert_eq!(map.src_lon_orient, AxisOrientation::Descending);

        let mut src = Array2::<f32>::zeros((src_lat.len(), src_lon.len()));
        for i in 0..src_lat.len() {
            for (j, &x) in src_lon.iter().enumerate() {
                src[[i, j]] = x as f32;
            }
        }
        let out = map.apply(&src);
        for j in 0..dst_lon.len() {
            let got = out[[2, j]]; // mid lat
            assert!(
                (got as f64 - dst_lon[j]).abs() < 1e-3,
                "lon field mismatch: got {got} want {}",
                dst_lon[j]
            );
        }
    }

    #[test]
    fn descending_lat_brackets_match_target() {
        let src_lat = linspace(25.0, -25.0, 501); // 0.1° like OFS atmos
        for &y in &[-15.0_f64, -5.0, -0.025, 0.0, 0.025, 5.0, 14.975] {
            let (i0, t) = bracket_1d(&src_lat, y).unwrap();
            let approx = (1.0 - t) * src_lat[i0] + t * src_lat[i0 + 1];
            assert!(
                (approx - y).abs() < 1e-9,
                "y={y} mapped to {approx} (i0={i0}, t={t})"
            );
        }
    }
}
