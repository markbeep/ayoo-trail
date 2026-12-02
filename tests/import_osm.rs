use std::path::Path;

use trail_calc::graph::{flags, Bbox, Graph, GraphWriter, Highway, Surface};
use trail_calc::import::osm::{
    apply_hiking_relations, import_osm, ImportStats, OsmExtras, OsmInput,
};

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new("tests/fixtures").join(name)
}

fn read_one(name: &str, bbox: Option<Bbox>) -> (GraphWriter, ImportStats, OsmExtras) {
    let p = fixture(name);
    import_osm(
        &[OsmInput {
            path: &p,
            keep: None,
            bbox,
        }],
        0,
    )
    .unwrap()
}

/// The single edge with highway class `hw`.
fn edge_of(w: &GraphWriter, hw: Highway) -> Option<u32> {
    (0..w.edge_count() as u32).find(|&e| w.edge_attrs(e).highway == hw)
}

#[test]
fn splits_at_junctions_and_skips_non_walkable() {
    let (w, stats, _extras) = read_one("tiny.osm", None);
    assert_eq!(stats.edges, 2);
    let g = Graph::from_bytes(w.finish()).unwrap();
    assert_eq!(g.edge_count(), 2);
    assert_eq!(g.edge_geometry(0).count(), 3);
}

#[test]
fn closed_way_does_not_create_a_self_loop() {
    let (w, _stats, _extras) = read_one("loop.osm", None);
    let g = Graph::from_bytes(w.finish()).unwrap();
    assert!(g.edge_count() >= 2);
    for e in 0..g.edge_count() as u32 {
        assert_ne!(g.edge_from(e), g.edge_to(e));
    }
    // The ring's closing segment 4 -> 1 is kept: total length is the full perimeter.
    let total: f64 = (0..g.edge_count() as u32).map(|e| g.edge_len_m(e)).sum();
    assert!(total > 370.0, "perimeter {total}"); // 2 x 76 m + 2 x 111 m
}

#[test]
fn maps_osm_tags_and_penalizes_unknown() {
    let (w, _stats, _extras) = read_one("tags.osm", None);
    let g = Graph::from_bytes(w.finish()).unwrap();
    assert_eq!(g.edge_attrs(0).surface, Surface::Unknown);
    assert_eq!(g.edge_attrs(0).sac, 0);
    assert_ne!(g.edge_attrs(0).flags & flags::MISSING_TAGS, 0);
}

#[test]
fn infers_surface_from_highway() {
    let (w, _stats, _extras) = read_one("infer.osm", None);
    let a = w.edge_attrs(edge_of(&w, Highway::Residential).unwrap());
    assert_eq!(a.surface, Surface::Asphalt);
    assert_ne!(a.flags & flags::SURFACE_INFERRED, 0);
    assert_eq!(a.flags & flags::MISSING_TAGS, 0);

    let a = w.edge_attrs(edge_of(&w, Highway::Track).unwrap());
    assert_eq!(a.surface, Surface::Dirt);
    assert_ne!(a.flags & flags::SURFACE_INFERRED, 0);

    let a = w.edge_attrs(edge_of(&w, Highway::Path).unwrap());
    assert_eq!(a.surface, Surface::Unknown);
    assert_ne!(a.flags & flags::MISSING_TAGS, 0);
    assert_eq!(a.flags & flags::SURFACE_INFERRED, 0);

    let a = w.edge_attrs(edge_of(&w, Highway::Footway).unwrap());
    assert_eq!(a.flags & flags::MISSING_TAGS, 0);
}

#[test]
fn access_and_area_rules() {
    let (w, stats, _extras) = read_one("infer.osm", None);
    assert!(edge_of(&w, Highway::Service).is_none(), "access=private");
    assert!(
        edge_of(&w, Highway::Bridleway).is_some(),
        "access=private foot=yes"
    );
    assert!(edge_of(&w, Highway::Cycleway).is_none(), "foot=no");
    assert!(edge_of(&w, Highway::Pedestrian).is_none(), "area=yes");
    assert_eq!(stats.ways_skipped, 3);
    assert_eq!(stats.ways_used, 5);
}

#[test]
fn forest_multipolygon_with_hole() {
    let (_w, stats, extras) = read_one("forest_mp.osm", None);
    assert_eq!(stats.rings_failed, 0);
    assert_eq!(extras.forest.len(), 1, "meadow is not forest");
    let p = &extras.forest[0];
    assert_eq!(p.exterior().0.len(), 5);
    assert_eq!(p.interiors().len(), 1);
    // x = lon, y = lat
    assert!(p
        .exterior()
        .0
        .iter()
        .all(|c| (7.9999..=8.0101).contains(&c.x)));
    assert!(p
        .exterior()
        .0
        .iter()
        .all(|c| (46.9999..=47.0101).contains(&c.y)));
}

#[test]
fn place_node_is_not_a_settlement() {
    // ADR 0113: a hamlet/village/town node used to become a 300 m–2 km circle; only mapped areas count now.
    let (_w, _stats, extras) = read_one("forest_mp.osm", None);
    assert!(extras.residential.is_empty());
}

#[test]
fn bbox_keeps_ways_touching_the_region() {
    // Only node 2 (lon 7.401) of way 10 is inside; way 11 (lon 7.402..7.403) is outside.
    let bbox = Bbox {
        min_lat: 46.89,
        min_lon: 7.4005,
        max_lat: 46.91,
        max_lon: 7.4015,
    };
    let (w, stats, _extras) = read_one("tiny.osm", Some(bbox));
    assert_eq!(stats.ways_used, 1);
    assert_eq!(stats.ways_skipped, 1);
    assert_eq!(w.edge_count(), 1);
    assert_eq!(w.edge_attrs(0).highway, Highway::Path);
    assert_eq!(w.edge_geometry(0).len(), 3, "whole way kept");
}

#[test]
fn keeps_loud_roads_as_noise_lines_without_edges() {
    let (w, _stats, extras) = read_one("loud.osm", None);
    let mut weights: Vec<f32> = extras
        .loud_roads
        .iter()
        .map(|(l, wt)| {
            assert_eq!(l.len(), 2);
            *wt
        })
        .collect();
    weights.sort_by(f32::total_cmp);
    assert_eq!(weights, [0.3, 1.0]);
    // The path and the tertiary road are walkable; the motorway is not an edge.
    assert_eq!(w.edge_count(), 2);
    assert!(edge_of(&w, Highway::Tertiary).is_some());
}

/// (IN_TLM, official category) per way, in fixture order (ways 10..14 are one edge each).
fn hiking_marks(hiking: bool) -> Vec<(bool, u8)> {
    let (mut w, _, extras) = read_one("hiking.osm", None);
    assert_eq!(extras.in_hiking, [true, false, false, true, true]);
    if hiking {
        apply_hiking_relations(&mut w, &extras.in_hiking, |_| true);
    }
    (0..w.edge_count() as u32)
        .map(|e| {
            let a = w.edge_attrs(e);
            (a.flags & flags::IN_TLM != 0, a.official_category)
        })
        .collect()
}

#[test]
fn hiking_relations_mark_ways() {
    assert_eq!(
        hiking_marks(true),
        [(true, 2), (false, 0), (true, 0), (true, 1), (true, 3)]
    );
}

#[test]
fn hiking_relations_off_changes_nothing() {
    assert!(hiking_marks(false).iter().all(|&m| m == (false, 0)));
}

#[test]
fn multi_input_deduplicates_shared_elements() {
    let a = fixture("two_countries_a.osm");
    let b = fixture("two_countries_b.osm");
    let (w, stats, extras) = import_osm(
        &[
            OsmInput {
                path: &a,
                keep: None,
                bbox: None,
            },
            OsmInput {
                path: &b,
                keep: None,
                bbox: None,
            },
        ],
        0,
    )
    .unwrap();
    // Shared overlap columns (k = 4..=6) exist in both files and must be emitted once.
    assert_eq!(stats.ways_used, 37); // 31 ladder ways + 3 AA interior + 3 BB interior
    assert_eq!(w.edge_count(), stats.edges as usize);
    assert_eq!(extras.peaks.len(), 2);
}

#[test]
fn apply_hiking_relations_respects_mask() {
    let (mut w, _, extras) = read_one("hiking.osm", None);
    apply_hiking_relations(&mut w, &extras.in_hiking, |e| e >= 3);
    assert_eq!(w.edge_attrs(0).official_category, 0);
    assert_eq!(w.edge_attrs(0).flags & flags::IN_TLM, 0);
    assert_eq!(w.edge_attrs(2).flags & flags::IN_TLM, 0);
    assert_eq!(w.edge_attrs(3).official_category, 1);
    assert_ne!(w.edge_attrs(3).flags & flags::IN_TLM, 0);
    assert_eq!(w.edge_attrs(4).official_category, 3);
}
