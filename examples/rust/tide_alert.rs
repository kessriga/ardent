//! Check the gauge against the high-water mark.

use crate::gauge::{Centimetres, Gauge, Observe, Reading};

pub fn at_warning_mark(gauge: &Gauge, crests: [Centimetres; 3], mark: Centimetres) -> Option<bool> {
    match gauge.observe(crests) {
        Reading::Height(height) => Some(height >= mark),
        Reading::Gap { .. } => None,
    }
}
