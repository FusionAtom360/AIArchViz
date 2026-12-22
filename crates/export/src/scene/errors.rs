//! What the Scene Package says about a bad material or texture set, and
//! about an asset exported in its Proxy form.

use archviz_core::{MaterialProblem, Reason, TextureProblem, expected_color_space};

pub(super) fn material_problem_text(p: &MaterialProblem) -> String {
    match p {
        MaterialProblem::UnknownAsset { material, asset } => {
            format!("material {material} names an unknown asset {asset}")
        }
        MaterialProblem::NotATextureSet { material, asset } => {
            format!("material {material} names asset {asset}, which is not a texture set")
        }
        MaterialProblem::Fidelity {
            material,
            material_fidelity,
        } => format!(
            "material {material} claims fidelity {material_fidelity:?}, which its texture set \
             does not have"
        ),
        MaterialProblem::TileSizeNotPositive { material } => {
            format!("material {material} has a tile size that is not positive")
        }
    }
}

pub(super) fn texture_problem_text(p: &TextureProblem) -> String {
    match p {
        TextureProblem::WrongKind => "the asset is not a texture set".to_string(),
        TextureProblem::NoBaseColor => "it has no base color map".to_string(),
        TextureProblem::EmptyMap(kind) => format!("its {} map has no pixels", kind.name()),
        TextureProblem::PixelSize {
            kind,
            expected,
            found,
        } => format!(
            "its {} map is {} x {} px where the others are {} x {} px",
            kind.name(),
            found[0],
            found[1],
            expected[0],
            expected[1]
        ),
        TextureProblem::ColorSpace { kind, found } => format!(
            "its {} map is {found:?}, but that kind is {:?}",
            kind.name(),
            expected_color_space(*kind)
        ),
        TextureProblem::Hash => "its content hash is not the hash of its maps".to_string(),
    }
}

/// Why an asset exports in its Proxy form, for the Proposed-items list.
pub(super) fn packaging_why(reason: Reason) -> Option<&'static str> {
    match reason {
        Reason::PackagingNotPermitted => Some("its license does not permit packaging"),
        Reason::PackagingUnknown => Some("whether its license permits packaging is not known"),
        Reason::LicenseRestricted => Some("its license class is Restricted"),
        Reason::LicenseUnknown => Some("its license class is Unknown and has no override note"),
        Reason::ProposedDefault
        | Reason::Missing
        | Reason::Underconstrained
        | Reason::DrawnWithoutRail => None,
    }
}
