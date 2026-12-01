//! Country imports write H3 cells (ADR 0023, plan Task 5): border cells, uncovered
//! neighbours, deterministic re-imports and refreshes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use trail_calc::assemble::assemble_around;
use trail_calc::cellfile::open_cell;
use trail_calc::cells::cell_of;
use trail_calc::cost::Profile;
use trail_calc::crs::Crs;
use trail_calc::graph::{flags, Graph, LatLon};
use trail_calc::import::countries::Countries;
use trail_calc::import::{import_region, read_meta, ImportConfig, RegionSpec};
use trail_calc::route::{route, Visited};

const COUNTRIES: &str = "tests/fixtures/countries.geojson";
const ELEV: f32 = 700.0;

fn spec(code: &str, label: [u8; 2], osm: &str) -> RegionSpec {
    RegionSpec {
        code: code.to_string(),
        labels: vec![label],
        osm: PathBuf::from("tests/fixtures").join(osm),
        clip_bbox: None,
        crs: Crs::Lv95,
    }
}

fn aa() -> RegionSpec {
    spec("aa", *b"AA", "two_countries_a.osm")
}

fn bb() -> RegionSpec {
    spec("bb", *b"BB", "two_countries_b.osm")
}

/// A flat LV95 grid at `ELEV` over the whole fixture area.
fn write_asc(dir: &Path) -> PathBuf {
    let p = dir.join("flat.asc");
    std::fs::write(
        &p,
        format!(
            "ncols 2\nnrows 2\nxllcorner 2700000\nyllcorner 1200000\ncellsize 50000\n\
             NODATA_value -9999\n{ELEV} {ELEV}\n{ELEV} {ELEV}\n"
        ),
    )
    .unwrap();
    p
}

struct World {
    _tmp: tempfile::TempDir,
    data: PathBuf,
    asc: PathBuf,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let asc = write_asc(tmp.path());
        World {
            _tmp: tmp,
            data,
            asc,
        }
    }

    fn import(&self, region: RegionSpec) {
        let cfg = ImportConfig {
            data_dir: self.data.clone(),
            region,
            regions: vec![aa(), bb()],
            countries_geojson: PathBuf::from(COUNTRIES),
            alti3d: None,
            glo30: None,
            asc: Some(self.asc.clone()),
            official: None,
            tlm: None,
            force: true,
            rebuild_view: false,
        };
        let s = import_region(&cfg).unwrap();
        assert!(!s.skipped);
        assert!(s.cells_written > 0);
    }

    fn cells(&self) -> PathBuf {
        self.data.join("cells")
    }

    /// Every cell file, by path relative to `cells/`, with its bytes.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = BTreeMap::new();
        let root = self.cells();
        for parent in std::fs::read_dir(&root).unwrap() {
            for f in std::fs::read_dir(parent.unwrap().path()).unwrap() {
                let p = f.unwrap().path();
                out.insert(
                    p.strip_prefix(&root).unwrap().to_path_buf(),
                    std::fs::read(&p).unwrap(),
                );
            }
        }
        out
    }
}

fn at(lat: f64, lon: f64) -> LatLon {
    LatLon { lat, lon }
}

/// The ladder crosses the AA/BB border (lon 9.1) here.
fn border() -> LatLon {
    at(47.301, 9.1)
}

/// Country label of each edge's geometry midpoint vertex pair.
fn labels(g: &Graph, c: &Countries) -> Vec<Option<[u8; 2]>> {
    (0..g.edge_count() as u32)
        .map(|e| {
            let geom: Vec<_> = g.edge_geometry(e).collect();
            let (a, b) = (geom[0], geom[geom.len() - 1]);
            c.label(at((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0))
        })
        .collect()
}

fn routes(g: &Graph, a: LatLon, b: LatLon) -> bool {
    let (Some(sa), Some(sb)) = (g.snap(a), g.snap(b)) else {
        return false;
    };
    route(
        g,
        &Profile::default(),
        sa,
        sb,
        &Visited::new(g.edge_count()),
    )
    .is_some()
}

#[test]
fn border_cells_hold_both_sides() {
    let w = World::new();
    w.import(aa());
    w.import(bb());
    let countries = Countries::open(Path::new(COUNTRIES)).unwrap();

    let cell = open_cell(&w.cells(), cell_of(border()))
        .unwrap()
        .expect("border cell written");
    let g = &cell.graph;
    let ls = labels(g, &countries);
    assert!(ls.contains(&Some(*b"AA")), "border cell has AA edges");
    assert!(ls.contains(&Some(*b"BB")), "border cell has BB edges");

    // BB rebuilt the border cell last: AA edges still carry AA's hiking relation (from
    // AA's extract) and the DEM.
    let aa_edges: Vec<u32> = (0..g.edge_count() as u32)
        .filter(|&e| ls[e as usize] == Some(*b"AA"))
        .collect();
    let paths: Vec<u32> = aa_edges
        .iter()
        .copied()
        .filter(|&e| g.edge_attrs(e).highway == trail_calc::graph::Highway::Path)
        .collect();
    assert!(!paths.is_empty());
    for &e in &paths {
        let a = g.edge_attrs(e);
        assert_eq!(a.official_category, 1, "edge {e} lost its hiking relation");
        assert_ne!(a.flags & flags::IN_TLM, 0);
    }
    for &e in &aa_edges {
        assert!(
            g.edge_geometry(e).all(|(_, _, z)| (z - ELEV).abs() < 1.0),
            "edge {e} has no DEM"
        );
    }
    assert!(g.anchors().iter().any(|a| a.pos.lon < 9.1), "AA peak kept");
    assert!(g.anchors().iter().any(|a| a.pos.lon > 9.1), "BB peak kept");

    let asm = assemble_around(&w.cells(), border(), 3000.0)
        .unwrap()
        .unwrap();
    assert!(routes(&asm, at(47.300, 9.083), at(47.302, 9.119)));

    let metas = read_meta(&w.data).unwrap();
    let codes: Vec<&str> = metas.iter().map(|m| m.code.as_str()).collect();
    assert_eq!(codes, ["aa", "bb"]);
    assert_eq!(metas[0].labels, ["AA"]);
    assert!(!metas[0].polygons.is_empty());
    assert!(w.data.join("aa/town.bin").is_file());
    assert!(w.data.join("aa/roads.bin").is_file());
}

#[test]
fn uncovered_side_is_dropped() {
    let w = World::new();
    w.import(aa());
    let countries = Countries::open(Path::new(COUNTRIES)).unwrap();

    let cell = open_cell(&w.cells(), cell_of(border()))
        .unwrap()
        .expect("border cell written");
    let ls = labels(&cell.graph, &countries);
    assert!(ls.contains(&Some(*b"AA")));
    assert!(
        ls.iter().all(|l| *l == Some(*b"AA")),
        "only AA edges in the border cell: {ls:?}"
    );
    assert!(
        cell.graph.anchors().iter().all(|a| a.pos.lon < 9.1),
        "BB peak dropped"
    );

    let asm = assemble_around(&w.cells(), border(), 3000.0)
        .unwrap()
        .unwrap();
    assert!(routes(&asm, at(47.300, 9.083), at(47.302, 9.097)));
    assert!(asm.snap_within(at(47.302, 9.119), 100.0).is_none());
}

#[test]
fn reimport_is_byte_identical() {
    let w = World::new();
    w.import(aa());
    let first = w.files();
    assert!(first.len() >= 2, "interior and border cells");
    w.import(aa());
    assert_eq!(w.files(), first);
}

#[test]
fn refresh_leaves_other_cells_untouched() {
    let w = World::new();
    w.import(aa());
    w.import(bb());
    let before = w.files();
    let bb_interior = trail_calc::cellfile::cell_path(&w.cells(), cell_of(at(47.3, 9.41)));
    let rel = bb_interior.strip_prefix(w.cells()).unwrap().to_path_buf();
    assert!(before.contains_key(&rel), "BB interior cell exists");
    let mtime_before = std::fs::metadata(&bb_interior).unwrap().modified().unwrap();

    w.import(aa());
    let after = w.files();
    assert_eq!(after.get(&rel), before.get(&rel));
    assert_eq!(
        std::fs::metadata(&bb_interior).unwrap().modified().unwrap(),
        mtime_before
    );
    assert_eq!(
        after.keys().collect::<Vec<_>>(),
        before.keys().collect::<Vec<_>>()
    );
}

/// One 100 km LV95 cell of `score` over the whole fixture area, as `<code>/view.bin`.
fn write_view(data: &Path, code: &str, score: u8) {
    use trail_calc::view::{GridBytes, ViewGrid};
    let dir = data.join(code);
    std::fs::create_dir_all(&dir).unwrap();
    ViewGrid {
        crs: Crs::Lv95,
        e0: 2_650_000.0,
        n0: 1_300_000.0,
        cell: 100_000.0,
        w: 1,
        h: 1,
        v: GridBytes::Owned(vec![score]),
    }
    .write(&dir.join("view.bin"))
    .unwrap();
}

#[test]
fn import_bakes_each_country_view_into_its_edges() {
    let w = World::new();
    write_view(&w.data, "aa", 40);
    write_view(&w.data, "bb", 200);
    w.import(aa());
    w.import(bb());
    let countries = Countries::open(Path::new(COUNTRIES)).unwrap();

    let g = open_cell(&w.cells(), cell_of(border()))
        .unwrap()
        .unwrap()
        .graph;
    assert!(g.has_view());
    for (e, l) in labels(&g, &countries).into_iter().enumerate() {
        let want = match l {
            Some(l) if &l == b"AA" => 40,
            Some(l) if &l == b"BB" => 200,
            _ => continue,
        };
        assert_eq!(g.edge_attrs(e as u32).view, want, "edge {e} {l:?}");
    }
    assert!((0..g.node_count() as u32).all(|n| g.node_view(n) != 0));
}

#[test]
fn import_builds_a_missing_view_bin_and_keeps_an_existing_one() {
    let w = World::new();
    w.import(aa());
    let path = w.data.join("aa/view.bin");
    let built = std::fs::read(&path).expect("import wrote aa/view.bin");
    let at_start = || {
        assemble_around(&w.cells(), at(47.300, 9.083), 3000.0)
            .unwrap()
            .unwrap()
    };
    assert!(at_start().has_view(), "scores baked from the fresh grid");

    write_view(&w.data, "aa", 40);
    w.import(aa());
    assert_ne!(
        std::fs::read(&path).unwrap(),
        built,
        "existing view.bin is reused"
    );
    let g = at_start();
    assert!((0..g.edge_count() as u32).all(|e| g.edge_attrs(e).view == 40));
}
