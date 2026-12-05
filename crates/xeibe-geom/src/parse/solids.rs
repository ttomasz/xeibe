//! `Solid`, `CompositeSolid`, `MultiSolid` and GML 3.2's `Shell`, read as the
//! polygons that bound them (`docs/geometry.md`, "Solids"): WKB's simple
//! types have no solid, so a solid is the MultiPolygon of its shells' faces.

use xeibe_core::reader::GmlReader;

use super::{Elem, Parser, Scope};
use crate::error::Error;
use crate::model::{Geometry, MultiSurface, Surface};

impl Parser<'_> {
    /// A solid element (`Solid`, `CompositeSolid`) as the surfaces of its
    /// boundary.
    pub(super) fn solid_surfaces(
        &mut self,
        reader: &mut GmlReader<'_>,
        elem: Elem,
        scope: Scope,
    ) -> crate::Result<Vec<Surface>> {
        let surfaces = match elem.local() {
            "Solid" if elem.name.is_gml() => self.solid(reader, &elem, scope)?,
            "CompositeSolid" if elem.name.is_gml() => self.composite_solid(reader, &elem, scope)?,
            _ => return Err(self.wrong_kind(reader, &elem, "a solid")),
        };
        if elem.attrs.href.is_some() && surfaces.iter().all(|s| s.dim().is_none()) {
            return Err(Error::ByReference {
                location: reader.location(),
            });
        }
        Ok(surfaces)
    }

    /// `Solid`: the faces of its `exterior` shell, then those of its
    /// `interior` shells (cavities), in document order. A shell is a GML 3.2
    /// `Shell`, or in GML 3.1 any surface (usually a `CompositeSurface`).
    fn solid(
        &mut self,
        reader: &mut GmlReader<'_>,
        elem: &Elem,
        scope: Scope,
    ) -> crate::Result<Vec<Surface>> {
        let scope = self.enter(elem, scope);
        let mut surfaces = Vec::new();
        while let Some(child) = self.next_child(reader)? {
            if child.is("exterior") || child.is("interior") {
                self.members(reader, &child, scope, |parser, reader, member, scope| {
                    surfaces.extend(parser.surfaces(reader, member, scope)?);
                    Ok(())
                })?;
            } else {
                self.skip(reader)?;
            }
        }
        Ok(surfaces)
    }

    /// `CompositeSolid`: the faces of its member solids.
    fn composite_solid(
        &mut self,
        reader: &mut GmlReader<'_>,
        elem: &Elem,
        scope: Scope,
    ) -> crate::Result<Vec<Surface>> {
        let scope = self.enter(elem, scope);
        let mut surfaces = Vec::new();
        while let Some(child) = self.next_child(reader)? {
            if child.is("solidMember") || child.is("solidMembers") {
                self.members(reader, &child, scope, |parser, reader, member, scope| {
                    surfaces.extend(parser.solid_surfaces(reader, member, scope)?);
                    Ok(())
                })?;
            } else {
                self.skip(reader)?;
            }
        }
        Ok(surfaces)
    }

    /// `MultiSolid`: the faces of its member solids, as one MultiPolygon.
    pub(super) fn multi_solid(
        &mut self,
        reader: &mut GmlReader<'_>,
        elem: &Elem,
        scope: Scope,
    ) -> crate::Result<Geometry> {
        let mut surfaces = self.composite_solid(reader, elem, scope)?;
        surfaces.retain(|surface| surface.dim().is_some());
        Ok(Geometry::MultiSurface(MultiSurface(surfaces)).simplify_types())
    }
}
