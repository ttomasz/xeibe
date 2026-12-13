//! IndoorGML's feature types (`docs/schema-inference.md`, "IndoorGML").
//!
//! An IndoorGML document is one feature, `IndoorFeatures`, with no
//! collection around it: its rooms (`CellSpace`), their boundaries
//! (`CellSpaceBoundary`), the graph's nodes (`State`) and edges
//! (`Transition`) are nested in it, several levels down. The splitter reads
//! such a root as the document's one feature, and each nested type is a
//! layer of its own, as CityGML's walls are ([`crate::nested`]).
//!
//! The types are those of the core and navigation schemas of IndoorGML 1.0
//! and 1.1 (the same in both): every element in the substitution group of
//! `gml:AbstractFeature`, directly or through `CellSpace` and
//! `CellSpaceBoundary`.

use crate::{QName, ns};

/// The core module's feature types.
const CORE: &[&str] = &[
    "CellSpace",
    "CellSpaceBoundary",
    "IndoorFeatures",
    "InterLayerConnection",
    "MultiLayeredGraph",
    "PrimalSpaceFeatures",
    "SpaceLayer",
    "State",
    "Transition",
];

/// The navigation module's feature types.
const NAVIGATION: &[&str] = &[
    "AnchorBoundary",
    "AnchorSpace",
    "ConnectionBoundary",
    "ConnectionSpace",
    "GeneralSpace",
    "NavigableBoundary",
    "NavigableSpace",
    "Route",
    "RouteNode",
    "RouteSegment",
    "TransferBoundary",
    "TransferSpace",
    "TransitionSpace",
];

/// Feature types that only hold others: the document (`IndoorFeatures`),
/// the primal space's container and the graph's. They are no layers of
/// their own, which would repeat the whole document as lists.
const CONTAINERS: &[&str] = &["IndoorFeatures", "MultiLayeredGraph", "PrimalSpaceFeatures"];

/// An IndoorGML feature type. A name without a namespace (a layer asked
/// for by its local name) matches the local name of any.
pub fn is_feature_type(name: &QName) -> bool {
    let local = &*name.local;
    match name.ns.as_deref() {
        None => CORE.contains(&local) || NAVIGATION.contains(&local),
        Some(uri) if ns::INDOORGML_CORE.contains(&uri) => CORE.contains(&local),
        Some(uri) if ns::INDOORGML_NAVIGATION.contains(&uri) => NAVIGATION.contains(&local),
        Some(_) => false,
    }
}

/// An IndoorGML feature type that is a layer wherever it is nested: a
/// room, a boundary, a node, an edge, a space layer, a route, …
pub fn is_nested_type(name: &QName) -> bool {
    is_feature_type(name) && !CONTAINERS.contains(&&*name.local)
}

/// The root element of an IndoorGML document, which is its one feature.
pub fn is_root_feature(name: &QName) -> bool {
    &*name.local == "IndoorFeatures"
        && name
            .ns
            .as_deref()
            .is_some_and(|uri| ns::INDOORGML_CORE.contains(&uri))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORE_11: &str = "http://www.opengis.net/indoorgml/1.1/core";
    const NAVI_10: &str = "http://www.opengis.net/indoorgml/1.0/navigation";

    #[test]
    fn rooms_and_nodes_are_nested_and_containers_are_not() {
        let core = |local: &str| QName::new(Some(CORE_11), local);
        assert!(is_nested_type(&core("CellSpace")));
        assert!(is_nested_type(&core("State")));
        assert!(is_nested_type(&core("SpaceLayer")));
        assert!(is_feature_type(&core("PrimalSpaceFeatures")));
        assert!(!is_nested_type(&core("PrimalSpaceFeatures")));
        assert!(!is_nested_type(&core("IndoorFeatures")));
        assert!(!is_feature_type(&core("cellSpaceMember")));
        assert!(is_nested_type(&QName::new(Some(NAVI_10), "GeneralSpace")));
        // Each module's types in its own namespace only.
        assert!(!is_nested_type(&core("GeneralSpace")));
        assert!(!is_nested_type(&QName::new(
            Some("http://indoorgml.net/repository/NonNaviSpace"),
            "CellSpace"
        )));
        assert!(is_nested_type(&QName::new(None, "Transition")));
    }

    #[test]
    fn the_root_feature_is_indoor_features_in_a_core_namespace() {
        for core in ns::INDOORGML_CORE {
            assert!(is_root_feature(&QName::new(Some(core), "IndoorFeatures")));
        }
        assert!(!is_root_feature(&QName::new(None, "IndoorFeatures")));
        assert!(!is_root_feature(&QName::new(
            Some(NAVI_10),
            "IndoorFeatures"
        )));
    }
}
