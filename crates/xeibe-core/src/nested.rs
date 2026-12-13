//! Nested types: feature types that are layers of their own wherever they
//! are inside another feature (`docs/schema-inference.md`, "Nested types").
//!
//! CityGML's city objects nested in a city model's features (a wall in a
//! building, [`crate::citygml`]) and IndoorGML's features nested in its
//! one `IndoorFeatures` (a room, a node of the graph, [`crate::indoorgml`]).
//! Each element of a nested type is a row of its type's layer, with the
//! `gml:id` and type of the nearest object around it that is a
//! [parent type](is_parent_type) and of the top-level feature.

use crate::{QName, citygml, indoorgml};

/// A type whose layer is every element of the type, at any depth.
pub fn is_nested_type(name: &QName) -> bool {
    citygml::is_nested_type(name) || indoorgml::is_nested_type(name)
}

/// A type whose elements are the parents of the nested elements inside
/// them (`parent.@id`): any CityGML city object, any IndoorGML nested type.
/// IndoorGML's containers (`PrimalSpaceFeatures`, `MultiLayeredGraph`) are
/// none, so a room's parent is the document's `IndoorFeatures` and a
/// node's its `SpaceLayer`.
pub fn is_parent_type(name: &QName) -> bool {
    citygml::is_city_object(name) || indoorgml::is_nested_type(name)
}
