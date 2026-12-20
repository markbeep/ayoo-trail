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

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

use h3o::CellIndex;
use rstar::{PointDistance, RTreeObject, AABB};
use tracing::{info, warn};

use crate::cellfile::{cell_path, partition, remove_cell, write_cell};
use crate::cells::{cell_of, cells_covering, cells_covering_multipolygon, cut_at_cells, edge_cell};
use crate::crs::Crs;
use crate::geodesy::{closest_on_segment, haversine_m, polyline_length_m};
use crate::graph::{AnchorKind, Bbox, GraphWriter, LatLon, StagedEdge};
use crate::heat;
use crate::view::{apply_view, build_view, ViewGrid};

use self::alti3d::Alti3dTiles;
use self::countries::Countries;
use self::dem::{apply_dem_where, AscGrid, DemStats, Fallback};
use self::glo30::Glo30Tiles;
use self::landcover::{apply_landcover, settlements};
use self::official::{
    apply_official_where, apply_tlm_where, read_official_gpkg, read_tlm_belag, read_tlm_shp,
    OFFICIAL_TOLERANCE_M,
};
use self::osm::{apply_hiking_relations, import_osm, OsmInput};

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

/// "demo" → Wattwil–Ziegelbrücke (ADR 0070); "ch" → all of Switzerland; "de" → Germany; "hu" → Hungary.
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
        "hu" => (
            "hu",
            45.6,
            48.7,
            16.0,
            23.0,
            Crs::Utm34,
            false,
            &["HU"][..],
            "hungary-latest.osm.pbf",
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

#[derive(Debug, Clone)]
pub struct RegionSpec {
    pub code: String,
    pub labels: Vec<[u8; 2]>,
    pub osm: PathBuf,
    pub clip_bbox: Option<Bbox>,
    pub crs: Crs,
}

#[derive(Debug, Clone)]
pub struct ImportConfig {
    pub data_dir: PathBuf,
    pub region: RegionSpec,
    pub regions: Vec<RegionSpec>,
    pub countries_geojson: PathBuf,
    pub alti3d: Option<PathBuf>,
    pub glo30: Option<PathBuf>,
    pub asc: Option<PathBuf>,
    pub official: Option<PathBuf>,
    pub tlm: Option<PathBuf>,
    pub force: bool,
    /// Recompute `<code>/view.bin` even when it exists (it depends only on the DEM).
    pub rebuild_view: bool,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct ImportSummary {
    pub skipped: bool,
    pub cells_written: usize,
    pub cells_removed: usize,
    pub nodes: usize,
    pub edges: usize,
    pub length_m: f64,
    pub anchors: usize,
    pub peaks: usize,
    pub viewpoints: usize,
    pub dem: DemStats,
}

fn is_swiss_label(label: [u8; 2]) -> bool {
    label == *b"CH" || label == *b"LI"
}

fn rebuild_cells(countries: &Countries, spec: &RegionSpec) -> Vec<CellIndex> {
    let mp = countries.multi_polygon(&spec.labels);
    let mut cells = cells_covering_multipolygon(&mp);
    if let Some(b) = spec.clip_bbox {
        let ring = [
            LatLon {
                lat: b.min_lat,
                lon: b.min_lon,
            },
            LatLon {
                lat: b.min_lat,
                lon: b.max_lon,
            },
            LatLon {
                lat: b.max_lat,
                lon: b.max_lon,
            },
            LatLon {
                lat: b.max_lat,
                lon: b.min_lon,
            },
            LatLon {
                lat: b.min_lat,
                lon: b.min_lon,
            },
        ];
        let clip = cells_covering(&ring);
        cells.retain(|c| clip.binary_search(c).is_ok());
    }
    cells
}

fn cells_bbox(cells: &[CellIndex]) -> Option<Bbox> {
    let mut b = Bbox {
        min_lat: f64::INFINITY,
        min_lon: f64::INFINITY,
        max_lat: f64::NEG_INFINITY,
        max_lon: f64::NEG_INFINITY,
    };
    for &c in cells {
        for v in c.boundary().iter() {
            b.min_lat = b.min_lat.min(v.lat());
            b.min_lon = b.min_lon.min(v.lng());
            b.max_lat = b.max_lat.max(v.lat());
            b.max_lon = b.max_lon.max(v.lng());
        }
    }
    (b.min_lat <= b.max_lat).then_some(b)
}

fn edge_midpoint(w: &GraphWriter, e: u32) -> LatLon {
    let geom = w.edge_geometry(e);
    if geom.is_empty() {
        return w.node_pos(w.edge_endpoints(e).0);
    }
    if geom.len() == 1 {
        return LatLon {
            lat: geom[0].0,
            lon: geom[0].1,
        };
    }
    let total = polyline_length_m(geom.iter().copied());
    if total <= 0.0 {
        return LatLon {
            lat: geom[0].0,
            lon: geom[0].1,
        };
    }
    let half = 0.5 * total;
    let mut acc = 0.0;
    for seg in geom.windows(2) {
        let p0 = LatLon {
            lat: seg[0].0,
            lon: seg[0].1,
        };
        let p1 = LatLon {
            lat: seg[1].0,
            lon: seg[1].1,
        };
        let seg_len = haversine_m(p0, p1);
        if acc + seg_len >= half {
            let t = ((half - acc) / seg_len).clamp(0.0, 1.0);
            return LatLon {
                lat: p0.lat + t * (p1.lat - p0.lat),
                lon: p0.lon + t * (p1.lon - p0.lon),
            };
        }
        acc += seg_len;
    }
    let last = geom[geom.len() - 1];
    LatLon {
        lat: last.0,
        lon: last.1,
    }
}

fn apply_swiss_dem(
    w: &mut GraphWriter,
    cfg: &ImportConfig,
    labels: &[[u8; 2]],
) -> Result<DemStats, ImportError> {
    let mask = |e: u32| is_swiss_label(labels[e as usize]);
    match (&cfg.alti3d, &cfg.glo30, &cfg.asc) {
        (Some(a), Some(g), _) => {
            let tiles = Alti3dTiles::open(a)?;
            let dem = Fallback(tiles, Glo30Tiles::open(g)?);
            let s = apply_dem_where(w, &dem, Crs::Lv95, mask);
            info!(
                tiles = dem.0.tile_count(),
                decodes = dem.0.decode_count(),
                "alti3d"
            );
            Ok(s)
        }
        (Some(a), None, _) => {
            let tiles = Alti3dTiles::open(a)?;
            let s = apply_dem_where(w, &tiles, Crs::Lv95, mask);
            info!(
                tiles = tiles.tile_count(),
                decodes = tiles.decode_count(),
                "alti3d"
            );
            Ok(s)
        }
        (None, _, Some(asc)) => Ok(apply_dem_where(
            w,
            &AscGrid::from_asc(asc)?,
            Crs::Lv95,
            mask,
        )),
        (None, Some(g), None) => Ok(apply_dem_where(w, &Glo30Tiles::open(g)?, Crs::Lv95, mask)),
        (None, None, None) => Err(ImportError::Format(
            "no DEM configured for CH/LI edges".into(),
        )),
    }
}

fn apply_other_dem(
    w: &mut GraphWriter,
    cfg: &ImportConfig,
    labels: &[[u8; 2]],
) -> Result<DemStats, ImportError> {
    let mask = |e: u32| !is_swiss_label(labels[e as usize]);
    match (&cfg.glo30, &cfg.asc) {
        (Some(g), _) => Ok(apply_dem_where(
            w,
            &Glo30Tiles::open(g)?,
            cfg.region.crs,
            mask,
        )),
        (None, Some(asc)) => Ok(apply_dem_where(
            w,
            &AscGrid::from_asc(asc)?,
            cfg.region.crs,
            mask,
        )),
        (None, None) => Err(ImportError::Format(
            "no DEM configured for non-CH/LI edges".into(),
        )),
    }
}

/// Builds `<code>/view.bin` from the region's DEM unless it exists (ADR 0027): swissALTI3D for
/// Swiss regions, GLO-30 elsewhere, the ASC grid in tests. It covers the clip box, else the
/// country polygons' bbox.
fn ensure_view(cfg: &ImportConfig, countries: &Countries) -> Result<(), ImportError> {
    use geo::BoundingRect;
    let dir = cfg.data_dir.join(&cfg.region.code);
    let path = dir.join("view.bin");
    if path.is_file() && !cfg.rebuild_view {
        info!(path = %path.display(), "view: reusing (--rebuild-view to recompute)");
        return Ok(());
    }
    let bbox = match cfg.region.clip_bbox {
        Some(b) => b,
        None => {
            let r = countries
                .multi_polygon(&cfg.region.labels)
                .bounding_rect()
                .ok_or_else(|| {
                    ImportError::Format(format!("no polygon for {}", cfg.region.code))
                })?;
            Bbox {
                min_lat: r.min().y,
                min_lon: r.min().x,
                max_lat: r.max().y,
                max_lon: r.max().x,
            }
        }
    };
    let swiss = cfg.region.labels.iter().any(|&l| is_swiss_label(l));
    let crs = cfg.region.crs;
    let grid = match (swiss, &cfg.alti3d, &cfg.glo30, &cfg.asc) {
        (true, Some(a), _, _) => build_view(&Alti3dTiles::open(a)?, crs, bbox),
        (false, _, Some(g), _) => build_view(&Glo30Tiles::open(g)?, crs, bbox),
        (_, _, _, Some(asc)) => build_view(&AscGrid::from_asc(asc)?, crs, bbox),
        _ => {
            return Err(ImportError::Format(
                "no DEM configured for the view scores".into(),
            ))
        }
    };
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join("view.bin.tmp");
    grid.write(&tmp)?;
    std::fs::rename(&tmp, &path)?;
    info!(path = %path.display(), "view: wrote");
    Ok(())
}

fn add_dem_stats(acc: &mut DemStats, s: DemStats) {
    acc.edges += s.edges;
    acc.samples += s.samples;
    acc.missing_samples += s.missing_samples;
    acc.vertices_added += s.vertices_added;
}

/// Imports `cfg.region` (plus shared border cells of covered neighbours), cuts ways at H3 res-5
/// cell boundaries, writes cell files under `$DATA_DIR/cells/`, and writes heat grids and
/// `meta.json` under `$DATA_DIR/<code>/` (ADR 0023).
pub fn import_region(cfg: &ImportConfig) -> Result<ImportSummary, ImportError> {
    let region_dir = cfg.data_dir.join(&cfg.region.code);
    let meta_path = region_dir.join("meta.json");
    if meta_path.is_file() && !cfg.force {
        return Ok(ImportSummary {
            skipped: true,
            ..Default::default()
        });
    }

    let start = Instant::now();
    let countries = Countries::open(&cfg.countries_geojson)?;
    let rebuild = rebuild_cells(&countries, &cfg.region);
    let rebuild_set: HashSet<CellIndex> = rebuild.iter().copied().collect();

    // Covered regions = existing meta.json matched against `cfg.regions`, plus `cfg.region`.
    let existing_metas = read_meta(&cfg.data_dir)?;
    let mut covered_labels: HashSet<[u8; 2]> = cfg.region.labels.iter().copied().collect();
    let mut neighbour_specs: Vec<&RegionSpec> = Vec::new();
    for m in &existing_metas {
        if m.code == cfg.region.code {
            continue;
        }
        if let Some(spec) = cfg.regions.iter().find(|r| r.code == m.code) {
            covered_labels.extend(spec.labels.iter().copied());
            let n_cells = rebuild_cells(&countries, spec);
            if n_cells.iter().any(|c| rebuild_set.contains(c)) && spec.osm != cfg.region.osm {
                neighbour_specs.push(spec);
            }
        } else {
            for s in &m.labels {
                let b = s.as_bytes();
                if b.len() == 2 {
                    covered_labels.insert([b[0], b[1]]);
                }
            }
        }
    }
    neighbour_specs.sort_by(|a, b| a.code.cmp(&b.code));

    let osm_date = std::fs::metadata(&cfg.region.osm)?
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);

    let keep_fn = |lat: f64, lon: f64| rebuild_set.contains(&cell_of(LatLon { lat, lon }));
    let input_bbox = cfg.region.clip_bbox.or_else(|| cells_bbox(&rebuild));
    let mut inputs = vec![OsmInput {
        path: &cfg.region.osm,
        keep: Some(&keep_fn),
        bbox: input_bbox,
    }];
    for spec in &neighbour_specs {
        inputs.push(OsmInput {
            path: &spec.osm,
            keep: Some(&keep_fn),
            bbox: input_bbox,
        });
    }

    let t = Instant::now();
    let (mut w, osm_stats, extras) = import_osm(&inputs, osm_date)?;
    info!(?osm_stats, inputs = inputs.len(), elapsed = ?t.elapsed(), "osm");

    let origin = cut_at_cells(&mut w);
    let in_hiking: Vec<bool> = origin
        .iter()
        .map(|&orig| extras.in_hiking[orig as usize])
        .collect();

    let mut kept_edges = Vec::with_capacity(w.edge_count());
    let mut kept_labels = Vec::with_capacity(w.edge_count());
    let mut kept_hiking = Vec::with_capacity(w.edge_count());
    for e in 0..w.edge_count() as u32 {
        if !rebuild_set.contains(&edge_cell(&w, e)) {
            continue;
        }
        let Some(label) = countries.label(edge_midpoint(&w, e)) else {
            continue;
        };
        if !covered_labels.contains(&label) {
            continue;
        }
        let (from, to) = w.edge_endpoints(e);
        kept_edges.push(StagedEdge {
            from,
            to,
            attrs: *w.edge_attrs(e),
            geometry: w.edge_geometry(e).to_vec(),
        });
        kept_labels.push(label);
        kept_hiking.push(in_hiking[e as usize]);
    }
    w.replace_edges(kept_edges);

    let has_swiss = kept_labels.iter().any(|&l| is_swiss_label(l));
    let has_other = kept_labels.iter().any(|&l| !is_swiss_label(l));

    let t = Instant::now();
    let mut dem_stats = DemStats::default();
    let region_is_swiss = cfg.region.labels.iter().any(|&l| is_swiss_label(l));
    if region_is_swiss {
        if has_other {
            add_dem_stats(&mut dem_stats, apply_other_dem(&mut w, cfg, &kept_labels)?);
        }
        if has_swiss {
            add_dem_stats(&mut dem_stats, apply_swiss_dem(&mut w, cfg, &kept_labels)?);
        }
    } else {
        if has_swiss {
            add_dem_stats(&mut dem_stats, apply_swiss_dem(&mut w, cfg, &kept_labels)?);
        }
        if has_other {
            add_dem_stats(&mut dem_stats, apply_other_dem(&mut w, cfg, &kept_labels)?);
        }
    }
    info!(?dem_stats, elapsed = ?t.elapsed(), "dem");

    if has_swiss {
        let mut clip = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for (e, &label) in kept_labels.iter().enumerate() {
            if !is_swiss_label(label) {
                continue;
            }
            for &(lat, lon, _) in w.edge_geometry(e as u32) {
                let (east, north) = Crs::Lv95.fwd(lat, lon);
                clip = [
                    clip[0].min(east - 1000.0),
                    clip[1].min(north - 1000.0),
                    clip[2].max(east + 1000.0),
                    clip[3].max(north + 1000.0),
                ];
            }
        }
        let swiss_mask = |e: u32| is_swiss_label(kept_labels[e as usize]);
        if let Some(ref official) = cfg.official {
            let t = Instant::now();
            let lines = read_official_gpkg(official, Some(clip))?;
            let marked = apply_official_where(&mut w, &lines, OFFICIAL_TOLERANCE_M, swiss_mask);
            info!(lines = lines.len(), marked, elapsed = ?t.elapsed(), "official");
        }
        if let Some(ref tlm) = cfg.tlm {
            let t = Instant::now();
            let dbf = tlm.with_extension("dbf");
            let belag = if dbf.exists() {
                read_tlm_belag(&dbf)?
            } else {
                warn!(path = %dbf.display(), "no TLM attribute file: surfaces stay OSM-only");
                Vec::new()
            };
            let lines = read_tlm_shp(tlm, Some(clip), &belag)?;
            let marked = apply_tlm_where(&mut w, &lines, OFFICIAL_TOLERANCE_M, swiss_mask);
            info!(lines = lines.len(), marked, elapsed = ?t.elapsed(), "tlm");
        }
    }
    if has_other {
        apply_hiking_relations(&mut w, &kept_hiking, |e| {
            !is_swiss_label(kept_labels[e as usize])
        });
    }

    let t = Instant::now();
    apply_landcover(&mut w, &extras, cfg.region.crs);
    info!(
        forest = extras.forest.len(),
        residential = extras.residential.len(),
        elapsed = ?t.elapsed(),
        "landcover"
    );

    // View scores (ADR 0136, 0026, 0027) come from each covered country's `view.bin`; this
    // import builds its own when missing. Each edge reads its own country's grid first.
    ensure_view(cfg, &countries)?;
    let t = Instant::now();
    let mut grids: Vec<(&[[u8; 2]], ViewGrid)> = Vec::new();
    for spec in std::iter::once(&cfg.region).chain(cfg.regions.iter()) {
        let fresh = grids.iter().all(|(l, _)| *l != spec.labels.as_slice());
        if !fresh || !spec.labels.iter().any(|l| covered_labels.contains(l)) {
            continue;
        }
        let path = cfg.data_dir.join(&spec.code).join("view.bin");
        match ViewGrid::open(&path) {
            Ok(g) => grids.push((&spec.labels, g)),
            Err(e) => warn!(path = %path.display(), error = %e, "no view scores for {}", spec.code),
        }
    }
    let refs: Vec<&ViewGrid> = grids.iter().map(|(_, g)| g).collect();
    apply_view(&mut w, &refs, |e| {
        grids
            .iter()
            .position(|(l, _)| l.contains(&kept_labels[e as usize]))
    });
    info!(grids = refs.len(), elapsed = ?t.elapsed(), "view");

    for &(pos, ele) in &extras.peaks {
        if rebuild_set.contains(&cell_of(pos))
            && countries
                .label(pos)
                .is_some_and(|l| covered_labels.contains(&l))
        {
            w.add_anchor(pos, AnchorKind::Peak, ele);
        }
    }
    for &pos in &extras.viewpoints {
        if rebuild_set.contains(&cell_of(pos))
            && countries
                .label(pos)
                .is_some_and(|l| covered_labels.contains(&l))
        {
            w.add_anchor(pos, AnchorKind::Viewpoint, 1.0);
        }
    }

    let cells_dir = cfg.data_dir.join("cells");
    let parts = partition(&w, |c| rebuild_set.contains(&c));
    let mut cells_written = 0usize;
    let mut cells_removed = 0usize;
    for &c in &rebuild {
        if let Some((cw, boundary)) = parts.get(&c) {
            write_cell(&cells_dir, c, cw, boundary)?;
            cells_written += 1;
        } else {
            if cell_path(&cells_dir, c).exists() {
                cells_removed += 1;
            }
            remove_cell(&cells_dir, c)?;
        }
    }

    let region_labels: HashSet<[u8; 2]> = cfg.region.labels.iter().copied().collect();
    let mut wgs_bb = Bbox {
        min_lat: f64::INFINITY,
        min_lon: f64::INFINITY,
        max_lat: f64::NEG_INFINITY,
        max_lon: f64::NEG_INFINITY,
    };
    let mut crs_bb = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for (e, &label) in kept_labels.iter().enumerate() {
        if !region_labels.contains(&label) {
            continue;
        }
        for &(lat, lon, _) in w.edge_geometry(e as u32) {
            wgs_bb.min_lat = wgs_bb.min_lat.min(lat);
            wgs_bb.min_lon = wgs_bb.min_lon.min(lon);
            wgs_bb.max_lat = wgs_bb.max_lat.max(lat);
            wgs_bb.max_lon = wgs_bb.max_lon.max(lon);
            let (east, north) = cfg.region.crs.fwd(lat, lon);
            crs_bb = [
                crs_bb[0].min(east),
                crs_bb[1].min(north),
                crs_bb[2].max(east),
                crs_bb[3].max(north),
            ];
        }
    }
    if wgs_bb.min_lat > wgs_bb.max_lat {
        wgs_bb = Bbox {
            min_lat: 0.0,
            min_lon: 0.0,
            max_lat: 0.0,
            max_lon: 0.0,
        };
    }

    std::fs::create_dir_all(&region_dir)?;
    let t = Instant::now();
    if crs_bb[0] <= crs_bb[2] {
        let bb = [
            crs_bb[0] - 1000.0,
            crs_bb[1] - 1000.0,
            crs_bb[2] + 1000.0,
            crs_bb[3] + 1000.0,
        ];
        for (name, grid) in [
            (
                "town.bin",
                heat::town_grid(&settlements(&extras), bb, cfg.region.crs),
            ),
            (
                "roads.bin",
                heat::road_grid(&extras.loud_roads, bb, cfg.region.crs),
            ),
        ] {
            let path = region_dir.join(name);
            let tmp = region_dir.join(format!("{name}.tmp"));
            grid.write(&tmp)?;
            std::fs::rename(&tmp, &path)?;
            info!(out = %path.display(), cells = grid.v.len(), "heat grid");
        }
    }
    info!(
        loud_roads = extras.loud_roads.len(),
        elapsed = ?t.elapsed(),
        "heat"
    );

    let mp = countries.multi_polygon(&cfg.region.labels);
    let meta = CountryMeta {
        code: cfg.region.code.clone(),
        bbox: wgs_bb,
        osm_date,
        labels: cfg
            .region
            .labels
            .iter()
            .map(|l| String::from_utf8_lossy(l).into_owned())
            .collect(),
        polygons: CountryMeta::rings_of(&mp),
    };
    let meta_tmp = region_dir.join("meta.json.tmp");
    std::fs::write(
        &meta_tmp,
        serde_json::to_vec(&meta).expect("serialize CountryMeta"),
    )?;
    std::fs::rename(&meta_tmp, &meta_path)?;
    info!(
        code = %cfg.region.code,
        cells_written,
        cells_removed,
        total = ?start.elapsed(),
        "written"
    );

    let mut used_nodes = vec![false; w.node_count()];
    let mut length_m = 0.0;
    for e in 0..w.edge_count() as u32 {
        let (from, to) = w.edge_endpoints(e);
        used_nodes[from as usize] = true;
        used_nodes[to as usize] = true;
        length_m += w.edge_attrs(e).length_m as f64;
    }
    let nodes = used_nodes.into_iter().filter(|&u| u).count();
    let anchors: Vec<_> = parts
        .values()
        .flat_map(|(cw, _)| cw.anchors().iter().copied())
        .collect();
    let peaks = anchors
        .iter()
        .filter(|a| a.kind == AnchorKind::Peak)
        .count();

    Ok(ImportSummary {
        skipped: false,
        cells_written,
        cells_removed,
        nodes,
        edges: w.edge_count(),
        length_m,
        anchors: anchors.len(),
        peaks,
        viewpoints: anchors.len() - peaks,
        dem: dem_stats,
    })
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
    fn hu_region_is_utm34_and_not_swiss() {
        let r = region("hu").unwrap();
        assert_eq!((r.crs, r.swiss, r.labels), (Crs::Utm34, false, &["HU"][..]));
        assert_eq!(r.osm, "hungary-latest.osm.pbf");
        // Budapest, Sopron (west), Záhony (east), Szeged (south), Hollóháza (north).
        for (lat, lon) in [
            (47.4979, 19.04),
            (47.685, 16.59),
            (48.41, 22.17),
            (46.253, 20.141),
            (48.54, 21.41),
        ] {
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
