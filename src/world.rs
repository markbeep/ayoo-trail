//! Continuous cell map (ADR 0023): opens country metadata and mmapped grids at startup
//! without loading graphs, then assembles only the H3 cells a request needs.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use geo::Contains;

use crate::assemble::{assemble_around_cancellable, assemble_cells_cancellable, AssembleError};
use crate::cells::cells_covering;
use crate::geodesy::LocalProjection;
use crate::graph::{Bbox, Graph, LatLon};
use crate::import::read_meta;
use crate::transit::{LazyTransit, Transit};
use crate::view::ViewGrid;

pub const MARGIN: f64 = 1.5;
const MAX_SPAN_M: f64 = 100_000.0;
const MIN_SEMI_MINOR_M: f64 = 2_000.0;
const ROUTE_PAD_M: f64 = 2_000.0;
const ELLIPSE_SIDES: usize = 32;

pub struct World {
    pub cells: PathBuf,
    pub countries: Vec<Country>,
}

pub struct Country {
    pub code: String,
    pub bbox: Bbox,
    pub osm_date: i64,
    pub polygons: geo::MultiPolygon<f64>,
    pub view: Option<Arc<ViewGrid>>,
    pub town: Option<Arc<ViewGrid>>,
    pub roads: Option<Arc<ViewGrid>>,
    pub transit: LazyTransit,
}

#[derive(Debug, thiserror::Error)]
pub enum WorldError {
    #[error("waypoints too far apart")]
    TooWide,
    #[error("world I/O: {0}")]
    Io(#[from] io::Error),
    #[error("cancelled")]
    Cancelled,
}

impl From<AssembleError> for WorldError {
    fn from(e: AssembleError) -> Self {
        match e {
            AssembleError::Io(e) => WorldError::Io(e),
            AssembleError::Cancelled => WorldError::Cancelled,
        }
    }
}

fn check_span(
    pts: impl Iterator<Item = LatLon>,
) -> Result<(LocalProjection, [f64; 2], [f64; 2]), WorldError> {
    let mut min_lat = f64::MAX;
    let mut max_lat = f64::MIN;
    let mut min_lon = f64::MAX;
    let mut max_lon = f64::MIN;
    for p in pts {
        min_lat = min_lat.min(p.lat);
        max_lat = max_lat.max(p.lat);
        min_lon = min_lon.min(p.lon);
        max_lon = max_lon.max(p.lon);
    }
    let proj = LocalProjection::new(0.5 * (min_lat + max_lat));
    let lo = proj.project(LatLon {
        lat: min_lat,
        lon: min_lon,
    });
    let hi = proj.project(LatLon {
        lat: max_lat,
        lon: max_lon,
    });
    if (hi[0] - lo[0]).abs() > MAX_SPAN_M || (hi[1] - lo[1]).abs() > MAX_SPAN_M {
        return Err(WorldError::TooWide);
    }
    Ok((proj, lo, hi))
}

impl World {
    /// Open `$DATA_DIR/cells` and per-country metadata + mmapped grids. Touch no cell files
    /// and do not read `transit.bin`. If `cells/` does not exist, returns an empty `World`.
    pub fn open(data: &Path) -> io::Result<World> {
        let cells = data.join("cells");
        if !cells.is_dir() {
            return Ok(World {
                cells,
                countries: Vec::new(),
            });
        }
        let metas = read_meta(data)?;
        let countries = metas
            .into_iter()
            .map(|meta| {
                let dir = data.join(&meta.code);
                let grid = |file: &str| match ViewGrid::open(&dir.join(file)) {
                    Ok(v) => Some(Arc::new(v)),
                    Err(e) => {
                        tracing::warn!(country = %meta.code, error = %e, "no {file}, running without it");
                        None
                    }
                };
                let polygons = meta.to_multi_polygon();
                let (view, town, roads) = (grid("view.bin"), grid("town.bin"), grid("roads.bin"));
                Country {
                    polygons,
                    code: meta.code,
                    bbox: meta.bbox,
                    osm_date: meta.osm_date,
                    view,
                    town,
                    roads,
                    transit: LazyTransit::from_path(dir.join("transit.bin")),
                }
            })
            .collect();
        Ok(World { cells, countries })
    }

    pub fn view_grids(&self) -> Vec<&ViewGrid> {
        self.countries
            .iter()
            .filter_map(|c| c.view.as_deref())
            .collect()
    }

    pub fn graph_for_loop(&self, start: LatLon, distance_m: f64) -> io::Result<Option<Graph>> {
        match self.graph_for_loop_cancellable(start, distance_m, &AtomicBool::new(false)) {
            Ok(g) => Ok(g),
            Err(WorldError::Io(e)) => Err(e),
            Err(WorldError::Cancelled | WorldError::TooWide) => unreachable!(),
        }
    }

    pub fn graph_for_loop_cancellable(
        &self,
        start: LatLon,
        distance_m: f64,
        cancel: &AtomicBool,
    ) -> Result<Option<Graph>, WorldError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(WorldError::Cancelled);
        }
        let radius = MARGIN * 0.5 * distance_m;
        let Some(g) = assemble_around_cancellable(&self.cells, start, radius, cancel)? else {
            return Ok(None);
        };
        if cancel.load(Ordering::Relaxed) || !g.try_set_view(&self.view_grids(), cancel) {
            return Err(WorldError::Cancelled);
        }
        Ok(Some(g))
    }

    pub fn graph_for_ab(
        &self,
        start: LatLon,
        stops: &[LatLon],
        distance_m: f64,
    ) -> Result<Option<Graph>, WorldError> {
        self.graph_for_ab_cancellable(start, stops, distance_m, &AtomicBool::new(false))
    }

    pub fn graph_for_ab_cancellable(
        &self,
        start: LatLon,
        stops: &[LatLon],
        distance_m: f64,
        cancel: &AtomicBool,
    ) -> Result<Option<Graph>, WorldError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(WorldError::Cancelled);
        }
        if stops.is_empty() {
            return self.graph_for_loop_cancellable(start, distance_m, cancel);
        }
        let pts: Vec<LatLon> = std::iter::once(start)
            .chain(stops.iter().copied())
            .collect();
        check_span(pts.iter().copied())?;
        let budget = MARGIN * distance_m;
        let mut cells = Vec::new();
        for w in pts.windows(2) {
            if cancel.load(Ordering::Relaxed) {
                return Err(WorldError::Cancelled);
            }
            let (p0, p1) = (w[0], w[1]);
            let proj = LocalProjection::new(0.5 * (p0.lat + p1.lat));
            let q0 = proj.project(p0);
            let q1 = proj.project(p1);
            let (cx, cy) = (0.5 * (q0[0] + q1[0]), 0.5 * (q0[1] + q1[1]));
            let (dx, dy) = (q1[0] - q0[0], q1[1] - q0[1]);
            let d = dx.hypot(dy);
            let c = 0.5 * d;
            let a = (0.5 * budget).max(c + MIN_SEMI_MINOR_M);
            let b = if budget > d {
                (0.25 * (budget * budget - d * d))
                    .sqrt()
                    .max(MIN_SEMI_MINOR_M)
            } else {
                MIN_SEMI_MINOR_M
            };
            let (ux, uy) = if d > 0.0 {
                (dx / d, dy / d)
            } else {
                (1.0, 0.0)
            };
            let (nx, ny) = (-uy, ux);
            let ring: Vec<LatLon> = (0..ELLIPSE_SIDES)
                .map(|i| {
                    let th = std::f64::consts::TAU * (i as f64) / (ELLIPSE_SIDES as f64);
                    let (lx, ly) = (a * th.cos(), b * th.sin());
                    proj.unproject([cx + lx * ux + ly * nx, cy + lx * uy + ly * ny])
                })
                .collect();
            cells.extend(cells_covering(&ring));
        }
        cells.sort_unstable();
        cells.dedup();
        let Some(g) = assemble_cells_cancellable(&self.cells, &cells, cancel)? else {
            return Ok(None);
        };
        if cancel.load(Ordering::Relaxed) || !g.try_set_view(&self.view_grids(), cancel) {
            return Err(WorldError::Cancelled);
        }
        Ok(Some(g))
    }

    pub fn graph_for_route(&self, waypoints: &[LatLon]) -> Result<Option<Graph>, WorldError> {
        self.graph_for_route_cancellable(waypoints, &AtomicBool::new(false))
    }

    pub fn graph_for_route_cancellable(
        &self,
        waypoints: &[LatLon],
        cancel: &AtomicBool,
    ) -> Result<Option<Graph>, WorldError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(WorldError::Cancelled);
        }
        if waypoints.is_empty() {
            return Ok(None);
        }
        let (proj, lo, hi) = check_span(waypoints.iter().copied())?;
        let (x0, y0) = (lo[0] - ROUTE_PAD_M, lo[1] - ROUTE_PAD_M);
        let (x1, y1) = (hi[0] + ROUTE_PAD_M, hi[1] + ROUTE_PAD_M);
        let ring = [
            proj.unproject([x0, y0]),
            proj.unproject([x1, y0]),
            proj.unproject([x1, y1]),
            proj.unproject([x0, y1]),
        ];
        let cells = cells_covering(&ring);
        let Some(g) = assemble_cells_cancellable(&self.cells, &cells, cancel)? else {
            return Ok(None);
        };
        if cancel.load(Ordering::Relaxed) || !g.try_set_view(&self.view_grids(), cancel) {
            return Err(WorldError::Cancelled);
        }
        Ok(Some(g))
    }

    pub fn transit_for(&self, p: LatLon) -> Option<Arc<Transit>> {
        let pt = geo::Point::new(p.lon, p.lat);
        self.countries
            .iter()
            .find(|c| c.polygons.contains(&pt))
            .and_then(|c| c.transit.get())
    }

    pub fn has_transit(&self) -> bool {
        self.countries.iter().any(|c| c.transit.is_present())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_for_cancellable_returns_cancelled_when_flagged() {
        let w = World {
            cells: PathBuf::new(),
            countries: vec![],
        };
        let cancel = AtomicBool::new(true);
        let p = LatLon {
            lat: 46.9,
            lon: 7.4,
        };
        let q = LatLon {
            lat: 46.91,
            lon: 7.41,
        };
        assert!(matches!(
            w.graph_for_loop_cancellable(p, 5000.0, &cancel),
            Err(WorldError::Cancelled)
        ));
        assert!(matches!(
            w.graph_for_ab_cancellable(p, &[q], 5000.0, &cancel),
            Err(WorldError::Cancelled)
        ));
        assert!(matches!(
            w.graph_for_route_cancellable(&[p, q], &cancel),
            Err(WorldError::Cancelled)
        ));
    }
}
