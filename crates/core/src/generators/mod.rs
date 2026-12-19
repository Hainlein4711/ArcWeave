pub mod hybrid_vessel;
pub mod mesh_top;
pub mod mesh_vase;
pub mod nonplanar_dome;
pub mod nonplanar_vase;
pub mod strand_calib;
pub mod strand_wall;

use crate::traits::PathGenerator;

pub use hybrid_vessel::HybridVesselGenerator;
pub use mesh_top::MeshTopGenerator;
pub use mesh_vase::MeshVaseGenerator;
pub use nonplanar_dome::NonPlanarDomeGenerator;
pub use nonplanar_vase::NonPlanarVaseGenerator;
pub use strand_calib::StrandCalibGenerator;
pub use strand_wall::StrandWallGenerator;

/// Returns all built-in parametric generators.
pub fn builtin_generators() -> Vec<Box<dyn PathGenerator>> {
    vec![
        Box::new(NonPlanarVaseGenerator),
        Box::new(StrandWallGenerator),
        Box::new(HybridVesselGenerator),
        Box::new(StrandCalibGenerator),
        Box::new(MeshVaseGenerator),
        Box::new(MeshTopGenerator),
        Box::new(NonPlanarDomeGenerator),
    ]
}

/// Finds a built-in generator by ID.
pub fn find_generator(id: &str) -> Option<Box<dyn PathGenerator>> {
    builtin_generators().into_iter().find(|g| g.id() == id)
}
