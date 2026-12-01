//! Offline importer: builds `graph.bin` from OSM, the DEM, the official trail
//! network and OSM land cover.

pub mod alti3d;
pub mod ch1903;
pub mod countries;
pub mod dem;
pub mod glo30;
pub mod landcover;
pub mod official;
pub mod osm;

use std::path::Path;

use rstar::{PointDistance, RTreeObject, AABB};

use crate::crs::Crs;
use crate::geodesy::closest_on_segment;
use crate::graph::Bbox;

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("import I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("OSM XML: {0}")]
    Xml(String),
    #[error("OSM PBF: {0}")]
    Pbf(String),
    #[error("bad input: {0}")]
    Format(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub name: &'static str,
    pub bbox: Bbox,
    /// Projected grid for this shard's resampling and grids (ADR 0021).
    pub crs: Crs,
    /// Swiss inputs (swisstopo trails and TLM) apply; otherwise OSM hiking relations (ADR 0022).
    pub swiss: bool,
    /// ISO 3166-1 alpha-2 country codes (`ISO_A2_EH`) covered by this region.
    pub labels: &'static [&'static str],
    /// Default raw OSM extract filename under `$DATA_DIR/raw/`.
    pub osm: &'static str,
}

/// "demo" → Wattwil–Ziegelbrücke (D34); "ch" → all of Switzerland; "de" → Germany.
pub fn region(name: &str) -> Option<Region> {
    let (name, min_lat, max_lat, min_lon, max_lon, crs, swiss, labels, osm) = match name {
        "demo" => (
            "demo",
            47.10,
            47.34,
            8.95,
            9.22,
            Crs::Lv95,
            true,
            &["CH"][..],
            "switzerland-latest.osm.pbf",
        ),
        "ch" => (
            "ch",
            45.8,
            47.9,
            5.9,
            10.6,
            Crs::Lv95,
            true,
            &["CH", "LI"][..],
            "switzerland-latest.osm.pbf",
        ),
        "de" => (
            "de",
            47.2,
            55.1,
            5.8,
            15.1,
            Crs::Utm32,
            false,
            &["DE"][..],
            "germany-latest.osm.pbf",
        ),
        _ => return None,
    };
    Some(Region {
        name,
        crs,
        swiss,
        labels,
        osm,
        bbox: Bbox {
            min_lat,
            min_lon,
            max_lat,
            max_lon,
        },
    })
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CountryMeta {
    pub code: String,
    pub bbox: Bbox,
    pub osm_date: i64,
    pub labels: Vec<String>,
    /// Rings as `[lon, lat]`, outer ring first then holes.
    pub polygons: Vec<Vec<Vec<[f64; 2]>>>,
}

impl CountryMeta {
    pub fn to_multi_polygon(&self) -> geo::MultiPolygon<f64> {
        let ring = |r: &Vec<[f64; 2]>| {
            geo::LineString::from(r.iter().map(|&[x, y]| (x, y)).collect::<Vec<_>>())
        };
        geo::MultiPolygon(
            self.polygons
                .iter()
                .filter_map(|rings| {
                    let (outer, holes) = rings.split_first()?;
                    Some(geo::Polygon::new(
                        ring(outer),
                        holes.iter().map(ring).collect(),
                    ))
                })
                .collect(),
        )
    }

    /// Rings of `mp` as `[lon, lat]`, outer ring first then holes.
    pub fn rings_of(mp: &geo::MultiPolygon<f64>) -> Vec<Vec<Vec<[f64; 2]>>> {
        let ring = |r: &geo::LineString<f64>| r.coords().map(|c| [c.x, c.y]).collect();
        mp.0.iter()
            .map(|p| {
                std::iter::once(ring(p.exterior()))
                    .chain(p.interiors().iter().map(ring))
                    .collect()
            })
            .collect()
    }
}

/// Every `$DATA_DIR/*/meta.json`, sorted by `code`. A missing `data` dir gives an empty list.
pub fn read_meta(data: &Path) -> std::io::Result<Vec<CountryMeta>> {
    let dir = match std::fs::read_dir(data) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for entry in dir {
        let path = entry?.path().join("meta.json");
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                continue
            }
            Err(e) => return Err(e),
        };
        let meta: CountryMeta = serde_json::from_slice(&bytes).map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("{}: {e}", path.display()),
            )
        })?;
        out.push(meta);
    }
    out.sort_by(|a, b| a.code.cmp(&b.code));
    Ok(out)
}

/// An LV95 line segment tagged with the index of the line or polygon it belongs to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Seg {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub id: u32,
}

impl RTreeObject for Seg {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners(self.a, self.b)
    }
}

impl PointDistance for Seg {
    fn distance_2(&self, p: &[f64; 2]) -> f64 {
        let (c, _) = closest_on_segment(*p, self.a, self.b);
        (c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2)
    }
}

/// `crs` grid points every `spacing` meters or less along a (lat, lon, z) geometry,
/// both endpoints included.
pub(crate) fn sample_xy(geom: &[(f64, f64, f32)], spacing: f64, crs: Crs) -> Vec<[f64; 2]> {
    let lv: Vec<[f64; 2]> = geom
        .iter()
        .map(|&(la, lo, _)| {
            let (e, n) = crs.fwd(la, lo);
            [e, n]
        })
        .collect();
    let mut out: Vec<[f64; 2]> = lv.first().copied().into_iter().collect();
    for w in lv.windows(2) {
        let (a, b) = (w[0], w[1]);
        let k = ((b[0] - a[0]).hypot(b[1] - a[1]) / spacing).ceil().max(1.0) as usize;
        for j in 1..=k {
            let t = j as f64 / k as f64;
            out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn de_region_is_utm_and_not_swiss() {
        let r = region("de").unwrap();
        assert_eq!(r.crs, Crs::Utm32);
        assert!(!r.swiss);
        for (lat, lon) in [(52.52, 13.405), (47.874, 8.004)] {
            let b = r.bbox;
            assert!(
                (b.min_lat..=b.max_lat).contains(&lat) && (b.min_lon..=b.max_lon).contains(&lon)
            );
        }
    }

    #[test]
    fn ch_region_is_lv95() {
        for name in ["demo", "ch"] {
            let r = region(name).unwrap();
            assert_eq!(r.crs, Crs::Lv95);
            assert!(r.swiss);
        }
    }

    #[test]
    fn ch_region_covers_li() {
        let r = region("ch").unwrap();
        assert_eq!(r.labels, &["CH", "LI"]);
        assert_eq!(region("de").unwrap().labels, &["DE"]);
        assert_eq!(region("demo").unwrap().labels, &["CH"]);
    }

    #[test]
    fn country_meta_round_trips_polygons() {
        use geo::Contains;

        let dir = tempfile::tempdir().unwrap();
        let cc_dir = dir.path().join("aa");
        std::fs::create_dir_all(&cc_dir).unwrap();
        let meta = CountryMeta {
            code: "aa".to_string(),
            bbox: Bbox {
                min_lat: 47.1,
                min_lon: 8.6,
                max_lat: 47.5,
                max_lon: 9.1,
            },
            osm_date: 1_700_000_000,
            labels: vec!["AA".to_string()],
            polygons: vec![vec![vec![
                [8.6, 47.1],
                [9.1, 47.1],
                [9.1, 47.5],
                [8.6, 47.5],
                [8.6, 47.1],
            ]]],
        };
        std::fs::write(cc_dir.join("meta.json"), serde_json::to_vec(&meta).unwrap()).unwrap();

        let metas = read_meta(dir.path()).unwrap();
        assert_eq!(metas, vec![meta.clone()]);
        let mp = metas[0].to_multi_polygon();
        assert!(mp.contains(&geo::Point::new(8.8, 47.3)));
        assert!(!mp.contains(&geo::Point::new(9.3, 47.3)));
    }
}
