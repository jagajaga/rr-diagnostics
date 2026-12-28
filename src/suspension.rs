//! Offline comparison of paired standard-height measurements, in whole mm.
//! GAP IIDTool v40 tables 24–30. No sensor constants or writes.
#[derive(Clone, Debug, PartialEq, serde::Serialize, uniffi::Record)]
pub struct AxleComparison {
    pub baseline_mm: i32,
    pub left_offset_mm: i32,
    pub right_offset_mm: i32,
    pub measured_spread_mm: i32,
    pub indicated_spread_mm: i32,
    pub residual_mm: i32,
    pub below_three_mm: bool,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, uniffi::Record)]
pub struct HeightComparison {
    pub front: AxleComparison,
    pub rear: AxleComparison,
}

#[uniffi::export]
pub fn compare_heights(
    year: u16,
    measured_mm: Vec<i16>,
    indicated_mm: Vec<i16>,
) -> Option<HeightComparison> {
    // Limit this analysis to the era covered by the L322-specific manual.
    // These are input type checks, not thresholds for a roadworthy vehicle.
    if !(2006..=2009).contains(&year)
        || measured_mm.len() != 4
        || indicated_mm.len() != 4
        || measured_mm.iter().any(|&v| v <= 0)
    {
        return None;
    }
    let axle = |i: usize, baseline| {
        let left = i32::from(measured_mm[i]);
        let right = i32::from(measured_mm[i + 1]);
        let measured = left - right;
        let indicated = i32::from(indicated_mm[i]) - i32::from(indicated_mm[i + 1]);
        let residual = indicated - measured;
        AxleComparison {
            baseline_mm: baseline,
            left_offset_mm: left - baseline,
            right_offset_mm: right - baseline,
            measured_spread_mm: measured,
            indicated_spread_mm: indicated,
            residual_mm: residual,
            below_three_mm: residual.abs() < 3,
        }
    };
    Some(HeightComparison {
        front: axle(0, 493),
        rear: axle(2, 483),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn height_residuals_are_signed_and_separate_from_baselines() {
        let result = compare_heights(2008, vec![491, 495, 480, 486], vec![-3, -1, -1, 2]).unwrap();
        assert_eq!(result.front.left_offset_mm, -2);
        assert_eq!(result.front.right_offset_mm, 2);
        assert_eq!(result.front.indicated_spread_mm, -2);
        assert_eq!(result.front.measured_spread_mm, -4);
        assert_eq!(result.front.residual_mm, 2);
        assert!(result.front.below_three_mm);
        assert_eq!(result.rear.left_offset_mm, -3);
        assert_eq!(result.rear.residual_mm, 3);
        assert!(!result.rear.below_three_mm);
        let swapped = compare_heights(2006, vec![495, 491, 486, 480], vec![-1, -3, 2, -1]).unwrap();
        assert_eq!(swapped.front.residual_mm, -2);
        assert!(swapped.front.below_three_mm);
        assert_eq!(swapped.rear.residual_mm, -3);
        assert!(!swapped.rear.below_three_mm);
        let even = compare_heights(2009, vec![510; 4], vec![0; 4]).unwrap();
        assert_eq!(even.front.left_offset_mm, 17);
        assert_eq!(even.rear.right_offset_mm, 27);
        assert_eq!(even.front.residual_mm, 0);
    }
    #[test]
    fn height_input_contract() {
        for y in [0, 2005, 2010, 2012] {
            assert!(compare_heights(y, vec![493; 4], vec![1; 4]).is_none());
        }
        for m in [vec![493; 3], vec![493; 5], vec![0; 4], vec![-10; 4]] {
            assert!(compare_heights(2008, m, vec![0; 4]).is_none());
        }
        assert!(compare_heights(2008, vec![493; 4], vec![0; 3]).is_none());
        let limit = compare_heights(
            2008,
            vec![i16::MAX, 1, 1, 1],
            vec![i16::MIN, i16::MAX, 0, 0],
        )
        .unwrap();
        assert_eq!(limit.front.residual_mm, -98301);
    }
}
