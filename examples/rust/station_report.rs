//! The tide station's radio bulletin.

use crate::gauge::{Centimetres, Gauge, Observe, Reading};

pub fn bulletin(gauge: &Gauge, crests: [Centimetres; 3]) -> String {
    match gauge.observe(crests) {
        Reading::Height(height) => format!("{}: {height} cm", gauge.station),
        Reading::Gap { reason } => format!("{}: {reason}", gauge.station),
    }
}
