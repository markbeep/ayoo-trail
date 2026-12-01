//! Country boundary lookup and polygons from Natural Earth admin-0 GeoJSON (ADR 0023).
//!
//! Parsed directly with `serde_json`: `FeatureCollection` of `Polygon` / `MultiPolygon`
//! features, labelled by `ISO_A2_EH`. Features without a two-letter code (`"-99"`) are skipped.

use std::collections::BTreeMap;
use std::path::Path;

use geo::{Contains, Coord, LineString, MultiPolygon, Point, Polygon};
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::RTree;
use serde_json::Value;

use super::ImportError;
use crate::graph::LatLon;

/// Index into `Countries::polys`.
type Entry = GeomWithData<Rectangle<[f64; 2]>, usize>;

pub struct Countries {
    by_code: BTreeMap<[u8; 2], Vec<MultiPolygon<f64>>>,
    /// (code, polygon), one per polygon of every feature.
    polys: Vec<([u8; 2], Polygon<f64>)>,
    tree: RTree<Entry>,
}

fn bad(path: &Path, m: &str) -> ImportError {
    ImportError::Format(format!("{}: {m}", path.display()))
}

fn ring(v: &Value) -> Option<LineString<f64>> {
    let coords = v
        .as_array()?
        .iter()
        .map(|c| {
            let c = c.as_array()?;
            Some(Coord {
                x: c.first()?.as_f64()?,
                y: c.get(1)?.as_f64()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(LineString::from(coords))
}

fn polygon(v: &Value) -> Option<Polygon<f64>> {
    let mut rings = v.as_array()?.iter().map(ring);
    let outer = rings.next()??;
    let holes = rings.collect::<Option<Vec<_>>>()?;
    Some(Polygon::new(outer, holes))
}

fn code_of(props: &Value) -> Option<[u8; 2]> {
    let s = props.get("ISO_A2_EH")?.as_str()?.as_bytes();
    (s.len() == 2 && s.iter().all(u8::is_ascii_uppercase)).then(|| [s[0], s[1]])
}

impl Countries {
    pub fn open(path: &Path) -> Result<Countries, ImportError> {
        let text = std::fs::read_to_string(path)?;
        let doc: Value =
            serde_json::from_str(&text).map_err(|e| bad(path, &format!("bad GeoJSON: {e}")))?;
        let features = doc
            .get("features")
            .and_then(Value::as_array)
            .ok_or_else(|| bad(path, "not a FeatureCollection"))?;
        let mut by_code: BTreeMap<[u8; 2], Vec<MultiPolygon<f64>>> = BTreeMap::new();
        for f in features {
            let Some(code) = f.get("properties").and_then(code_of) else {
                continue;
            };
            let Some(geom) = f.get("geometry") else {
                continue;
            };
            let coords = geom.get("coordinates");
            let mp = match (geom.get("type").and_then(Value::as_str), coords) {
                (Some("Polygon"), Some(c)) => {
                    MultiPolygon(vec![polygon(c).ok_or_else(|| bad(path, "bad Polygon"))?])
                }
                (Some("MultiPolygon"), Some(c)) => MultiPolygon(
                    c.as_array()
                        .ok_or_else(|| bad(path, "bad MultiPolygon"))?
                        .iter()
                        .map(polygon)
                        .collect::<Option<Vec<_>>>()
                        .ok_or_else(|| bad(path, "bad MultiPolygon"))?,
                ),
                _ => continue,
            };
            by_code.entry(code).or_default().push(mp);
        }
        let mut polys = Vec::new();
        for (code, mps) in &by_code {
            for mp in mps {
                polys.extend(mp.0.iter().map(|p| (*code, p.clone())));
            }
        }
        let entries = polys
            .iter()
            .enumerate()
            .filter_map(|(i, (_, p))| {
                let r = geo::BoundingRect::bounding_rect(p)?;
                Some(GeomWithData::new(
                    Rectangle::from_corners([r.min().x, r.min().y], [r.max().x, r.max().y]),
                    i,
                ))
            })
            .collect();
        Ok(Countries {
            by_code,
            polys,
            tree: RTree::bulk_load(entries),
        })
    }

    /// The country whose polygon contains `p`. Ties (overlaps) go to the lowest polygon index.
    pub fn label(&self, p: LatLon) -> Option<[u8; 2]> {
        let pt = Point::new(p.lon, p.lat);
        self.tree
            .locate_all_at_point(&[p.lon, p.lat])
            .map(|e| e.data)
            .filter(|&i| self.polys[i].1.contains(&pt))
            .min()
            .map(|i| self.polys[i].0)
    }

    pub fn polygons(&self, code: [u8; 2]) -> &[MultiPolygon<f64>] {
        self.by_code.get(&code).map_or(&[], Vec::as_slice)
    }

    /// Every polygon of every listed country.
    pub fn multi_polygon(&self, labels: &[[u8; 2]]) -> MultiPolygon<f64> {
        MultiPolygon(
            labels
                .iter()
                .flat_map(|&c| self.polygons(c))
                .flat_map(|mp| mp.0.iter().cloned())
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_picks_containing_country() {
        let c = Countries::open(Path::new("tests/fixtures/countries.geojson")).unwrap();
        assert_eq!(
            c.label(LatLon {
                lat: 47.3,
                lon: 8.8
            }),
            Some(*b"AA")
        );
        assert_eq!(
            c.label(LatLon {
                lat: 47.3,
                lon: 9.3
            }),
            Some(*b"BB")
        );
        assert_eq!(
            c.label(LatLon {
                lat: 48.0,
                lon: 9.0
            }),
            None
        );
        assert_eq!(c.polygons(*b"AA").len(), 1);
        assert!(c.polygons(*b"ZZ").is_empty());
        assert_eq!(c.multi_polygon(&[*b"AA", *b"BB"]).0.len(), 2);
    }

    #[test]
    fn skips_non_two_letter_codes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("c.geojson");
        std::fs::write(
            &p,
            r#"{"type":"FeatureCollection","features":[{"type":"Feature","properties":{"ISO_A2_EH":"-99"},
            "geometry":{"type":"MultiPolygon","coordinates":[[[[0,0],[1,0],[1,1],[0,1],[0,0]]]]}}]}"#,
        )
        .unwrap();
        let c = Countries::open(&p).unwrap();
        assert_eq!(c.label(LatLon { lat: 0.5, lon: 0.5 }), None);
    }
}
