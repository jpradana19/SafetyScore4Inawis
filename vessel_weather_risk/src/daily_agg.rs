//! Daily UTC max aggregation of hourly EALD uint8 levels.
//!
//! Contract:
//! - Bucket hourly slices into calendar UTC days `[00:00, 24:00)`.
//! - Per pixel/class: `level_day = max(level_hour)` over valid (non-nodata) hours.
//! - Emit one slice stamped at `YYYY-MM-DD 00:00 UTC`.
//! - Partial days at forecast edges still aggregate available hours.

use std::collections::BTreeMap;

use anyhow::{bail, Result};
use ndarray::Array2;

use crate::score::SliceLevels;

/// Hours since 1970-01-01 00:00 UTC → floor to that day's 00:00 as hours-since-epoch.
pub fn utc_day_start_hours(time_hours_since_epoch: i32) -> i32 {
    const HOURS_PER_DAY: i32 = 24;
    let day = time_hours_since_epoch.div_euclid(HOURS_PER_DAY);
    day * HOURS_PER_DAY
}

/// Merge one hourly level into a running daily max (nodata ignored).
#[inline]
pub fn accumulate_max(day_level: &mut u8, hour_level: u8, nodata: u8) {
    if hour_level == nodata {
        return;
    }
    if *day_level == nodata || hour_level > *day_level {
        *day_level = hour_level;
    }
}

/// Daily aggregated levels: one UTC-midnight stamp + slice per unique day.
#[derive(Debug, Clone)]
pub struct DailyLevels {
    /// Hours since 1970-01-01 00:00 UTC (each value % 24 == 0).
    pub day_hours: Vec<i32>,
    pub levels: Vec<SliceLevels>,
}

fn empty_slice(shape: (usize, usize), nodata: u8) -> SliceLevels {
    SliceLevels {
        nelayan: Array2::from_elem(shape, nodata),
        tongkang: Array2::from_elem(shape, nodata),
        ferry: Array2::from_elem(shape, nodata),
        kapal_besar: Array2::from_elem(shape, nodata),
    }
}

fn merge_array(day: &mut Array2<u8>, hour: &Array2<u8>, nodata: u8) {
    debug_assert_eq!(day.dim(), hour.dim());
    for (d, &h) in day.iter_mut().zip(hour.iter()) {
        accumulate_max(d, h, nodata);
    }
}

/// Merge one hourly `SliceLevels` into the running day map (keyed by UTC day start).
pub fn merge_hour_into_days(
    days: &mut BTreeMap<i32, SliceLevels>,
    time_hours: f64,
    hour: &SliceLevels,
    nodata: u8,
) {
    let day0 = utc_day_start_hours(time_hours as i32);
    let entry = days
        .entry(day0)
        .or_insert_with(|| empty_slice(hour.nelayan.dim(), nodata));
    merge_array(&mut entry.nelayan, &hour.nelayan, nodata);
    merge_array(&mut entry.tongkang, &hour.tongkang, nodata);
    merge_array(&mut entry.ferry, &hour.ferry, nodata);
    merge_array(&mut entry.kapal_besar, &hour.kapal_besar, nodata);
}

/// Flatten ordered day map into `DailyLevels`.
pub fn finalize_days(days: BTreeMap<i32, SliceLevels>) -> Result<DailyLevels> {
    if days.is_empty() {
        bail!("no daily buckets after hourly aggregation");
    }
    let mut day_hours = Vec::with_capacity(days.len());
    let mut levels = Vec::with_capacity(days.len());
    for (day0, slice) in days {
        day_hours.push(day0);
        levels.push(slice);
    }
    Ok(DailyLevels { day_hours, levels })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ndarray::arr2;

    fn levels_from(v: u8) -> SliceLevels {
        let a = arr2(&[[v, v], [v, v]]);
        SliceLevels {
            nelayan: a.clone(),
            tongkang: a.clone(),
            ferry: a.clone(),
            kapal_besar: a,
        }
    }

    fn levels_pixel(nelayan: [[u8; 2]; 2]) -> SliceLevels {
        let a = arr2(&nelayan);
        SliceLevels {
            nelayan: a.clone(),
            tongkang: a.clone(),
            ferry: a.clone(),
            kapal_besar: a,
        }
    }

    #[test]
    fn utc_day_start_boundaries() {
        assert_eq!(utc_day_start_hours(0), 0);
        assert_eq!(utc_day_start_hours(23), 0);
        assert_eq!(utc_day_start_hours(24), 24);
        assert_eq!(utc_day_start_hours(25), 24);
        assert_eq!(utc_day_start_hours(-1), -24);
        assert_eq!(utc_day_start_hours(-24), -24);
    }

    #[test]
    fn accumulate_max_ignores_nodata_and_takes_max() {
        let nodata = 0u8;
        let mut d = nodata;
        accumulate_max(&mut d, nodata, nodata);
        assert_eq!(d, nodata);
        accumulate_max(&mut d, 2, nodata);
        assert_eq!(d, 2);
        accumulate_max(&mut d, 4, nodata);
        assert_eq!(d, 4);
        accumulate_max(&mut d, 3, nodata);
        assert_eq!(d, 4);
        accumulate_max(&mut d, nodata, nodata);
        assert_eq!(d, 4);
    }

    #[test]
    fn merge_buckets_by_utc_day_partial_ok() {
        let nodata = 0u8;
        let mut days = BTreeMap::new();

        // Day 0: only hours 0 and 5 (partial), max → 3
        merge_hour_into_days(&mut days, 0.0, &levels_from(2), nodata);
        merge_hour_into_days(&mut days, 5.0, &levels_from(3), nodata);
        // Day 1 (hour 24): all nodata → stays 0
        merge_hour_into_days(&mut days, 24.0, &levels_from(0), nodata);
        // Day 1 later: high
        merge_hour_into_days(&mut days, 30.0, &levels_from(4), nodata);

        let out = finalize_days(days).unwrap();
        assert_eq!(out.day_hours, vec![0, 24]);
        assert_eq!(out.levels.len(), 2);
        assert_eq!(out.levels[0].nelayan[[0, 0]], 3);
        assert_eq!(out.levels[1].nelayan[[0, 0]], 4);
        assert!(out.day_hours.iter().all(|h| h % 24 == 0));
    }

    #[test]
    fn all_invalid_day_stays_nodata() {
        let nodata = 0u8;
        let mut days = BTreeMap::new();
        merge_hour_into_days(&mut days, 12.0, &levels_from(0), nodata);
        merge_hour_into_days(&mut days, 13.0, &levels_from(0), nodata);
        let out = finalize_days(days).unwrap();
        assert_eq!(out.day_hours, vec![0]);
        assert_eq!(out.levels[0].ferry[[1, 1]], 0);
    }

    #[test]
    fn pixelwise_max_independent() {
        let nodata = 0u8;
        let mut days = BTreeMap::new();
        merge_hour_into_days(&mut days, 1.0, &levels_pixel([[2, 0], [0, 3]]), nodata);
        merge_hour_into_days(&mut days, 2.0, &levels_pixel([[0, 4], [2, 2]]), nodata);
        let out = finalize_days(days).unwrap();
        let n = &out.levels[0].nelayan;
        assert_eq!(n[[0, 0]], 2);
        assert_eq!(n[[0, 1]], 4);
        assert_eq!(n[[1, 0]], 2);
        assert_eq!(n[[1, 1]], 3);
    }
}
