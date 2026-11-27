//! Battery voltage to percentage conversion.
//!
//! The Round Display divides the battery voltage onto A0/D0. The Seeed sample
//! uses 1850 mV as empty and 2450 mV as full; those values are battery- and
//! board-dependent, so keep them as named constants and calibrate in the field.

pub const EMPTY_MV: i32 = 1850;
pub const FULL_MV: i32 = 2450;

/// Converts a measured millivolt value to 0..=100 percent.
pub fn percent_from_millivolts(millivolts: i32) -> u8 {
    let span = i64::from(FULL_MV) - i64::from(EMPTY_MV);
    if span <= 0 {
        return 0;
    }
    let level = (i64::from(millivolts) - i64::from(EMPTY_MV)) * 100 / span;
    level.clamp(0, 100) as u8
}

/// Averages raw millivolt samples. Returns `None` for an empty slice.
pub fn average_millivolts(samples: &[u16]) -> Option<i32> {
    if samples.is_empty() {
        return None;
    }
    let sum: u64 = samples.iter().map(|sample| u64::from(*sample)).sum();
    Some((sum / samples.len() as u64) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentage_endpoints_and_midpoint() {
        assert_eq!(percent_from_millivolts(EMPTY_MV), 0);
        assert_eq!(percent_from_millivolts(FULL_MV), 100);
        assert_eq!(percent_from_millivolts(2150), 50);
    }

    #[test]
    fn percentage_clamps() {
        assert_eq!(percent_from_millivolts(0), 0);
        assert_eq!(percent_from_millivolts(5000), 100);
    }

    #[test]
    fn average_handles_empty_and_values() {
        assert_eq!(average_millivolts(&[]), None);
        assert_eq!(average_millivolts(&[2000, 2002]), Some(2001));
    }
}
