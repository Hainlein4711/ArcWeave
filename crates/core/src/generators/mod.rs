pub mod nonplanar_vase;
pub mod strand_calib;

use crate::traits::PathGenerator;

pub use nonplanar_vase::NonPlanarVaseGenerator;
pub use strand_calib::StrandCalibGenerator;

/// Returns all built-in parametric generators.
pub fn builtin_generators() -> Vec<Box<dyn PathGenerator>> {
    vec![
        Box::new(NonPlanarVaseGenerator),
        Box::new(StrandCalibGenerator),
    ]
}

/// Finds a built-in generator by ID.
pub fn find_generator(id: &str) -> Option<Box<dyn PathGenerator>> {
    builtin_generators().into_iter().find(|g| g.id() == id)
}
