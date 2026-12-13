//! CityGML's city object types (`docs/schema-inference.md`, "CityGML nested
//! city objects").
//!
//! The types come from the CityGML 1.0, 2.0 and 3.0 schemas
//! ([`crate::citygml_types`], generated). A city object nested in another one
//! (a wall in a building, a window in a wall, a building part) is a layer of
//! its own besides being part of its feature's row.

use crate::QName;
use crate::citygml_types::CITY_OBJECTS;

/// City object types that are features of a city model, by local name:
/// their layers are the top-level features of that type, as for any GML.
/// Every other city object type is a nested type: its layer is every
/// element of that type, at any depth.
const TOP_LEVEL: &[&str] = &[
    "Bridge",
    "Building",
    "CityFurniture",
    "CityObjectGroup",
    "GenericCityObject",
    "GenericLogicalSpace",
    "GenericOccupiedSpace",
    "GenericUnoccupiedSpace",
    "LandUse",
    "OtherConstruction",
    "PlantCover",
    "Railway",
    "ReliefFeature",
    "Road",
    "SolitaryVegetationObject",
    "Square",
    "Track",
    "TransportationComplex",
    "Tunnel",
    "WaterBody",
    "Waterway",
];

/// A CityGML city object type. A name without a namespace (a layer asked
/// for by its local name) matches the local name of any.
pub fn is_city_object(name: &QName) -> bool {
    CITY_OBJECTS.iter().any(|(namespace, local)| {
        *local == &*name.local && name.ns.as_deref().is_none_or(|ns| ns == *namespace)
    })
}

/// A city object type that is usually inside another city object: a
/// thematic surface, an opening, a building part, a room, a traffic area,
/// a relief component, …
pub fn is_nested_type(name: &QName) -> bool {
    is_city_object(name) && !TOP_LEVEL.contains(&&*name.local)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILDING_2: &str = "http://www.opengis.net/citygml/building/2.0";

    #[test]
    fn walls_and_windows_are_nested_and_buildings_are_not() {
        let name = |local: &str| QName::new(Some(BUILDING_2), local);
        assert!(is_nested_type(&name("WallSurface")));
        assert!(is_nested_type(&name("Window")));
        assert!(is_nested_type(&name("BuildingPart")));
        assert!(is_city_object(&name("Building")));
        assert!(!is_nested_type(&name("Building")));
        assert!(!is_city_object(&name("Wall")));
        // CityGML 3.0's surfaces are in the construction module.
        let con = QName::new(
            Some("http://www.opengis.net/citygml/construction/3.0"),
            "WallSurface",
        );
        assert!(is_nested_type(&con));
        assert!(!is_nested_type(&QName::new(
            Some("http://example.com/ade"),
            "WallSurface"
        )));
        assert!(is_nested_type(&QName::new(None, "RoofSurface")));
    }

    #[test]
    fn every_top_level_type_is_a_city_object() {
        for local in TOP_LEVEL {
            assert!(is_city_object(&QName::new(None, local)), "{local}");
        }
    }
}
