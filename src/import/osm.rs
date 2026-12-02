//! OSM stage of the importer: walkable ways become graph edges; land-cover
//! polygons, peaks and viewpoints are returned for the later stages.
//!
//! XML (fixtures) and PBF (real extracts) feed the same three passes:
//! relations → ways → nodes, which is the order a PBF stores them in. Several
//! extracts (a country plus covered neighbours, ADR 0023) are read pass by pass,
//! and elements they share are merged by OSM id.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use geo::{BoundingRect, Intersects, LineString, Point, Polygon};

use super::ImportError;
use crate::geodesy::polyline_length_m;
use crate::graph::{flags, Bbox, EdgeAttrs, GraphWriter, Highway, LatLon, Surface};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct ImportStats {
    pub nodes: u64,
    pub edges: u64,
    pub ways_used: u64,
    pub ways_skipped: u64,
    pub rings_failed: u64,
}

#[derive(Debug, Default, Clone)]
pub struct OsmExtras {
    /// x = lon, y = lat; holes kept as interiors.
    pub forest: Vec<Polygon<f64>>,
    /// Settlement polygons (landuse residential, commercial, industrial, retail; ADR 0113).
    pub residential: Vec<Polygon<f64>>,
    /// `natural=peak` with `ele` (1.0 when missing or unparseable).
    pub peaks: Vec<(LatLon, f32)>,
    /// `tourism=viewpoint`.
    pub viewpoints: Vec<LatLon>,
    /// Loud roads for the noise overlay (ADR 0019), walkable or not, with their weight.
    pub loud_roads: Vec<(Vec<LatLon>, f32)>,
    /// Per edge: its way is a member of an OSM `route=hiking` relation (ADR 0022).
    pub in_hiking: Vec<bool>,
}

/// One extract to read. `keep` and `bbox` both limit what is used from it: a walkable
/// way, loud road, peak or viewpoint must touch the area (`bbox`, then `keep`), and land
/// cover must overlap `bbox`. With `keep`, ways are pre-filtered by an extra node pass,
/// so a neighbour's ways outside the area are never held in memory.
pub struct OsmInput<'a> {
    pub path: &'a Path,
    pub keep: Option<&'a dyn Fn(f64, f64) -> bool>,
    pub bbox: Option<Bbox>,
}

impl OsmInput<'_> {
    fn inside(&self, lat: f64, lon: f64) -> bool {
        self.bbox.is_none_or(|b| {
            (b.min_lat..=b.max_lat).contains(&lat) && (b.min_lon..=b.max_lon).contains(&lon)
        }) && self.keep.is_none_or(|k| k(lat, lon))
    }

    fn overlaps(&self, p: &Polygon<f64>) -> bool {
        self.bbox.is_none_or(|b| {
            p.bounding_rect().is_some_and(|r| {
                r.min().x <= b.max_lon
                    && r.max().x >= b.min_lon
                    && r.min().y <= b.max_lat
                    && r.max().y >= b.min_lat
            })
        })
    }
}

/// Edge flags and official category from OSM hiking relations on the edges `mask` selects
/// (ADR 0022): a hiking-relation member, or any way that is not a plain path, counts as
/// mapped (`IN_TLM`); members also get an official category from their SAC scale.
pub fn apply_hiking_relations(w: &mut GraphWriter, in_hiking: &[bool], mask: impl Fn(u32) -> bool) {
    for e in 0..w.edge_count() as u32 {
        if !mask(e) {
            continue;
        }
        let hiking = in_hiking.get(e as usize).copied().unwrap_or(false);
        let a = w.edge_attrs_mut(e);
        let plain = matches!(
            a.highway,
            Highway::Path | Highway::Footway | Highway::Bridleway | Highway::Steps
        );
        if hiking || !plain {
            a.flags |= flags::IN_TLM;
        }
        if hiking {
            a.official_category = match a.sac {
                0 | 1 => 1,
                2 | 3 => 2,
                _ => 3,
            };
        }
    }
}

type Tags<'a> = Vec<(&'a str, &'a str)>;

enum Elem<'a> {
    Node {
        id: i64,
        lat: f64,
        lon: f64,
        tags: Tags<'a>,
    },
    Way {
        id: i64,
        refs: Vec<i64>,
        tags: Tags<'a>,
    },
    /// Way members only, as (way id, role).
    Relation {
        id: i64,
        members: Vec<(i64, &'a str)>,
        tags: Tags<'a>,
    },
}

/// One full read of the input, handing every element to the callback.
type Pass<'s> = dyn FnMut(&mut dyn FnMut(Elem<'_>)) -> Result<(), ImportError> + 's;

/// `.pbf` is read with osmpbf (streamed, once per pass); anything else is XML,
/// loaded whole. Elements shared by several inputs are used once (by OSM id).
pub fn import_osm(
    inputs: &[OsmInput],
    osm_date: i64,
) -> Result<(GraphWriter, ImportStats, OsmExtras), ImportError> {
    let is_pbf = |p: &Path| p.extension().is_some_and(|e| e == "pbf");
    let texts = inputs
        .iter()
        .map(|i| {
            (!is_pbf(i.path))
                .then(|| std::fs::read_to_string(i.path))
                .transpose()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let docs = texts
        .iter()
        .map(|t| {
            t.as_deref()
                .map(roxmltree::Document::parse)
                .transpose()
                .map_err(|e| ImportError::Xml(e.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut passes: Vec<Box<Pass<'_>>> = inputs
        .iter()
        .zip(&docs)
        .map(|(input, doc)| match doc {
            Some(doc) => Box::new(move |f: &mut dyn FnMut(Elem<'_>)| xml_pass(doc, f)) as Box<Pass>,
            None => {
                let path = input.path;
                Box::new(move |f: &mut dyn FnMut(Elem<'_>)| pbf_pass(path, f))
            }
        })
        .collect();
    run(&mut passes, inputs, osm_date)
}

fn pbf_pass(path: &Path, f: &mut dyn FnMut(Elem<'_>)) -> Result<(), ImportError> {
    use osmpbf::{Element, RelMemberType};
    let pbf = |e: osmpbf::Error| ImportError::Pbf(e.to_string());
    let reader = osmpbf::ElementReader::from_path(path).map_err(pbf)?;
    reader
        .for_each(|e| match e {
            Element::Node(n) => f(Elem::Node {
                id: n.id(),
                lat: n.lat(),
                lon: n.lon(),
                tags: n.tags().collect(),
            }),
            Element::DenseNode(n) => f(Elem::Node {
                id: n.id(),
                lat: n.lat(),
                lon: n.lon(),
                tags: n.tags().collect(),
            }),
            Element::Way(w) => f(Elem::Way {
                id: w.id(),
                refs: w.refs().collect(),
                tags: w.tags().collect(),
            }),
            Element::Relation(r) => f(Elem::Relation {
                id: r.id(),
                members: r
                    .members()
                    .filter(|m| m.member_type == RelMemberType::Way)
                    .map(|m| (m.member_id, m.role().unwrap_or("")))
                    .collect(),
                tags: r.tags().collect(),
            }),
        })
        .map_err(pbf)
}

fn xml_pass(doc: &roxmltree::Document, f: &mut dyn FnMut(Elem<'_>)) -> Result<(), ImportError> {
    fn num<T: std::str::FromStr>(n: roxmltree::Node, k: &str) -> Result<T, ImportError> {
        n.attribute(k).and_then(|v| v.parse().ok()).ok_or_else(|| {
            let id = n.attribute("id").unwrap_or("?");
            ImportError::Format(format!(
                "{} {id}: missing or bad `{k}`",
                n.tag_name().name()
            ))
        })
    }
    for n in doc.root_element().children().filter(|n| n.is_element()) {
        let children = |name: &'static str| n.children().filter(move |c| c.has_tag_name(name));
        let tags = || {
            children("tag")
                .filter_map(|c| Some((c.attribute("k")?, c.attribute("v")?)))
                .collect()
        };
        match n.tag_name().name() {
            "node" => f(Elem::Node {
                id: num(n, "id")?,
                lat: num(n, "lat")?,
                lon: num(n, "lon")?,
                tags: tags(),
            }),
            "way" => f(Elem::Way {
                id: num(n, "id")?,
                refs: children("nd")
                    .map(|c| num(c, "ref"))
                    .collect::<Result<_, _>>()?,
                tags: tags(),
            }),
            "relation" => f(Elem::Relation {
                id: num(n, "id")?,
                members: children("member")
                    .filter(|c| c.attribute("type") == Some("way"))
                    .map(|c| Ok((num(c, "ref")?, c.attribute("role").unwrap_or(""))))
                    .collect::<Result<_, ImportError>>()?,
                tags: tags(),
            }),
            _ => {}
        }
    }
    Ok(())
}

fn tag<'a>(tags: &[(&str, &'a str)], k: &str) -> Option<&'a str> {
    tags.iter().find(|t| t.0 == k).map(|t| t.1)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Cover {
    Forest,
    Residential,
}

fn cover(tags: &[(&str, &str)]) -> Option<Cover> {
    let landuse = tag(tags, "landuse");
    if landuse == Some("forest") || tag(tags, "natural") == Some("wood") {
        Some(Cover::Forest)
    } else if matches!(
        landuse,
        Some("residential" | "commercial" | "industrial" | "retail")
    ) {
        Some(Cover::Residential)
    } else {
        None
    }
}

/// Noise weight of a road for the loud-roads overlay (ADR 0019), `None` for quiet ways.
/// Starting points to tune.
fn loud_weight(highway: &str) -> Option<f32> {
    Some(match highway.trim_end_matches("_link") {
        "tertiary" => 0.3,
        "secondary" => 0.6,
        "primary" => 0.8,
        "trunk" | "motorway" => 1.0,
        _ => return None,
    })
}

/// The highway class, or `None` when the way is not walkable.
fn walkable(highway: &str, tags: &[(&str, &str)]) -> Option<Highway> {
    let h = match highway {
        "path" => Highway::Path,
        "footway" => Highway::Footway,
        "bridleway" => Highway::Bridleway,
        "steps" => Highway::Steps,
        "track" => Highway::Track,
        "cycleway" => Highway::Cycleway,
        "pedestrian" => Highway::Pedestrian,
        "living_street" => Highway::LivingStreet,
        "service" => Highway::Service,
        "residential" => Highway::Residential,
        "unclassified" => Highway::Unclassified,
        "tertiary" | "tertiary_link" => Highway::Tertiary,
        "secondary" | "secondary_link" => Highway::Secondary,
        "primary" | "primary_link" => Highway::Primary,
        _ => return None,
    };
    let foot = tag(tags, "foot");
    if tag(tags, "area") == Some("yes") || foot == Some("no") {
        return None;
    }
    if matches!(tag(tags, "access"), Some("no" | "private"))
        && !matches!(foot, Some("yes" | "designated" | "permissive"))
    {
        return None;
    }
    Some(h)
}

/// Tag → attribute mapping (ADR 0067). `length_m` is filled per edge.
fn edge_attrs(highway: Highway, tags: &[(&str, &str)]) -> EdgeAttrs {
    use Surface as S;
    let mut f = 0;
    let surface = match tag(tags, "surface") {
        Some("asphalt") => Some(S::Asphalt),
        Some(
            "concrete" | "concrete:plates" | "concrete:lanes" | "paving_stones" | "sett"
            | "cobblestone" | "unhewn_cobblestone" | "paved" | "metal" | "wood",
        ) => Some(S::Paved),
        Some("compacted" | "fine_gravel") => Some(S::Compacted),
        Some("gravel" | "pebblestone" | "unpaved") => Some(S::Gravel),
        Some("dirt" | "earth" | "ground" | "mud" | "sand" | "woodchips") => Some(S::Dirt),
        Some("grass" | "grass_paver") => Some(S::Grass),
        Some("rock" | "stone") => Some(S::Rock),
        _ => None,
    };
    let surface = surface.unwrap_or_else(|| {
        let s = match highway {
            Highway::Path
            | Highway::Footway
            | Highway::Bridleway
            | Highway::Steps
            | Highway::Cycleway
            | Highway::Other => S::Unknown,
            Highway::Track => match tag(tags, "tracktype") {
                Some("grade1") => S::Paved,
                Some("grade2") => S::Compacted,
                Some("grade4") => S::Dirt,
                Some("grade5") => S::Grass,
                _ => S::Gravel,
            },
            _ => S::Asphalt,
        };
        if s != S::Unknown {
            f |= flags::SURFACE_INFERRED;
        }
        s
    });
    let sac = match tag(tags, "sac_scale") {
        Some("hiking") => 1,
        Some("mountain_hiking") => 2,
        Some("demanding_mountain_hiking") => 3,
        Some("alpine_hiking") => 4,
        Some("demanding_alpine_hiking") => 5,
        Some("difficult_alpine_hiking") => 6,
        _ => 0,
    };
    if sac == 0 && matches!(highway, Highway::Path | Highway::Bridleway) {
        f |= flags::MISSING_TAGS;
    }
    let present = |k| tag(tags, k).is_some_and(|v| v != "no");
    if present("bridge") {
        f |= flags::BRIDGE;
    }
    if present("tunnel") {
        f |= flags::TUNNEL;
    }
    if tag(tags, "informal") == Some("yes") {
        f |= flags::INFORMAL;
    }
    EdgeAttrs {
        surface,
        sac,
        highway,
        flags: f,
        ..EdgeAttrs::default()
    }
}

fn run(
    passes: &mut [Box<Pass<'_>>],
    inputs: &[OsmInput],
    osm_date: i64,
) -> Result<(GraphWriter, ImportStats, OsmExtras), ImportError> {
    let mut stats = ImportStats::default();
    let mut extras = OsmExtras::default();

    // Pass 0, inputs with `keep` only: ids of the nodes inside their area, so pass 2 can
    // skip ways that never touch it.
    let mut area_nodes: Vec<Option<Vec<i64>>> = Vec::with_capacity(inputs.len());
    for (input, pass) in inputs.iter().zip(passes.iter_mut()) {
        if input.keep.is_none() {
            area_nodes.push(None);
            continue;
        }
        let mut ids = Vec::new();
        pass(&mut |e| {
            if let Elem::Node { id, lat, lon, .. } = e {
                if input.inside(lat, lon) {
                    ids.push(id);
                }
            }
        })?;
        ids.sort_unstable();
        ids.dedup();
        area_nodes.push(Some(ids));
    }

    // Pass 1: land-cover multipolygons, as (input, cover, [(way id, is_inner)]), and the
    // member ways of hiking relations.
    type CoverRel = (usize, Cover, Vec<(i64, bool)>);
    let mut relations: Vec<CoverRel> = Vec::new();
    let mut hiking_ids: Vec<i64> = Vec::new();
    let mut seen_rel: HashSet<i64> = HashSet::new();
    for (k, pass) in passes.iter_mut().enumerate() {
        pass(&mut |e| {
            let Elem::Relation { id, members, tags } = e else {
                return;
            };
            // Collect hiking relation members from every input before deduping: cross-border
            // relations may be clipped differently in neighbouring country extracts.
            if tag(&tags, "type") == Some("route") && tag(&tags, "route") == Some("hiking") {
                hiking_ids.extend(members.iter().map(|m| m.0));
                return;
            }
            if !seen_rel.insert(id) {
                return;
            }
            if let (Some("multipolygon"), Some(c)) = (tag(&tags, "type"), cover(&tags)) {
                let m = members.into_iter().map(|(id, role)| (id, role == "inner"));
                relations.push((k, c, m.collect()));
            }
        })?;
    }
    let mut member_ids: Vec<i64> = relations
        .iter()
        .flat_map(|r| r.2.iter().map(|m| m.0))
        .collect();
    member_ids.sort_unstable();
    member_ids.dedup();
    hiking_ids.sort_unstable();
    hiking_ids.dedup();

    // Pass 2: walkable ways, closed land-cover ways, multipolygon member ways, loud roads.
    // Each way is taken from the first input that uses it.
    let mut ways: Vec<(usize, i64, Vec<i64>, EdgeAttrs)> = Vec::new();
    let mut cover_ways: Vec<(usize, Cover, Vec<i64>)> = Vec::new();
    let mut member_refs: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut loud_ways: Vec<(usize, Vec<i64>, f32)> = Vec::new();
    let (mut seen_way, mut seen_cover): (HashSet<i64>, HashSet<i64>) = Default::default();
    for (k, pass) in passes.iter_mut().enumerate() {
        let area = area_nodes[k].as_deref();
        pass(&mut |e| {
            let Elem::Way { id, refs, tags } = e else {
                return;
            };
            if member_ids.binary_search(&id).is_ok() {
                member_refs.entry(id).or_insert_with(|| refs.clone());
            }
            let in_area = area.is_none_or(|a| refs.iter().any(|r| a.binary_search(r).is_ok()));
            // Land cover is filtered by bbox overlap later, not by the area's nodes: a
            // forest can cover the area with every vertex outside it.
            if let Some(c) = cover(&tags) {
                if refs.len() >= 4 && refs.first() == refs.last() && seen_cover.insert(id) {
                    cover_ways.push((k, c, refs.clone()));
                }
            }
            let Some(hw) = tag(&tags, "highway") else {
                return;
            };
            if !in_area || !seen_way.insert(id) {
                return;
            }
            if let Some(wt) = loud_weight(hw) {
                loud_ways.push((k, refs.clone(), wt));
            }
            match walkable(hw, &tags) {
                Some(h) => ways.push((k, id, refs, edge_attrs(h, &tags))),
                None => stats.ways_skipped += 1,
            }
        })?;
    }
    drop(area_nodes);

    // Coordinates only for referenced nodes: sorted ids + parallel positions.
    // shortcut: the id list holds every ref before dedup (~8 B each), fine for CH; upgrade to chunked sort if a larger extract runs out of memory.
    let mut ids: Vec<i64> = ways.iter().flat_map(|w| &w.2).copied().collect();
    ids.extend(cover_ways.iter().flat_map(|w| &w.2));
    ids.extend(member_refs.values().flatten());
    ids.extend(loud_ways.iter().flat_map(|w| &w.1));
    ids.sort_unstable();
    ids.dedup();
    ids.shrink_to_fit();
    let mut pos = vec![[f32::NAN; 2]; ids.len()];

    // Pass 3: node coordinates, peaks, viewpoints.
    let mut seen_node: HashSet<i64> = HashSet::new();
    for (input, pass) in inputs.iter().zip(passes.iter_mut()) {
        pass(&mut |e| {
            let Elem::Node { id, lat, lon, tags } = e else {
                return;
            };
            if let Ok(i) = ids.binary_search(&id) {
                pos[i] = [lat as f32, lon as f32];
            }
            if tags.is_empty() || !input.inside(lat, lon) {
                return;
            }
            let peak = tag(&tags, "natural") == Some("peak");
            let view = tag(&tags, "tourism") == Some("viewpoint");
            if !(peak || view) || !seen_node.insert(id) {
                return;
            }
            let p = LatLon { lat, lon };
            if peak {
                let ele = tag(&tags, "ele").and_then(|v| v.parse::<f32>().ok());
                extras
                    .peaks
                    .push((p, ele.filter(|v| v.is_finite()).unwrap_or(1.0)));
            }
            if view {
                extras.viewpoints.push(p);
            }
        })?;
    }

    let resolve = |id: i64| ids.binary_search(&id).ok().filter(|&i| !pos[i][0].is_nan());

    for (k, refs, wt) in loud_ways {
        let line: Vec<LatLon> = refs
            .iter()
            .filter_map(|&id| resolve(id))
            .map(|i| LatLon {
                lat: pos[i][0] as f64,
                lon: pos[i][1] as f64,
            })
            .collect();
        if line.len() >= 2 && line.iter().any(|p| inputs[k].inside(p.lat, p.lon)) {
            extras.loud_roads.push((line, wt));
        }
    }

    // Resolve walkable ways to node-table indices and apply each input's area.
    let mut kept: Vec<(Vec<u32>, EdgeAttrs, bool)> = Vec::new();
    for (k, id, refs, attrs) in ways {
        let mut v: Vec<u32> = refs
            .iter()
            .filter_map(|&id| resolve(id))
            .map(|i| i as u32)
            .collect();
        v.dedup();
        let touches = v.iter().any(|&i| {
            let [lat, lon] = pos[i as usize];
            inputs[k].inside(lat as f64, lon as f64)
        });
        if v.len() < 2 || !touches {
            stats.ways_skipped += 1;
            continue;
        }
        kept.push((v, attrs, hiking_ids.binary_search(&id).is_ok()));
    }
    stats.ways_used = kept.len() as u64;

    // A node is a split point when it is used twice: shared, or repeated in one way.
    let mut uses = vec![0u8; ids.len()];
    for (v, _, _) in &kept {
        for &i in v {
            uses[i as usize] = uses[i as usize].saturating_add(1);
        }
    }
    let mut w = GraphWriter::new(osm_date);
    let mut gid = vec![u32::MAX; ids.len()];
    for (v, attrs, hiking) in &kept {
        let mut start = 0;
        for k in 1..v.len() {
            if k == v.len() - 1 || uses[v[k] as usize] >= 2 {
                add_segment(&mut w, &mut gid, &pos, &v[start..=k], *attrs);
                start = k;
            }
        }
        extras.in_hiking.resize(w.edge_count(), *hiking);
    }
    stats.nodes = w.node_count() as u64;
    stats.edges = w.edge_count() as u64;

    // Land cover.
    let ring = |refs: &[i64]| -> Option<LineString<f64>> {
        refs.iter()
            .map(|&id| {
                let [lat, lon] = pos[resolve(id)?];
                Some((lon as f64, lat as f64))
            })
            .collect::<Option<Vec<_>>>()
            .map(LineString::from)
    };
    let mut polygons: Vec<(usize, Cover, Polygon<f64>)> = Vec::new();
    for (k, c, refs) in &cover_ways {
        match ring(refs) {
            Some(r) => polygons.push((*k, *c, Polygon::new(r, vec![]))),
            None => stats.rings_failed += 1,
        }
    }
    for (k, c, members) in relations {
        let (mut outer, mut inner) = (Vec::new(), Vec::new());
        for (id, is_inner) in members {
            if let Some(r) = member_refs.get(&id) {
                if is_inner { &mut inner } else { &mut outer }.push(r.clone());
            }
        }
        let mut polys: Vec<Polygon<f64>> = Vec::new();
        for r in join_rings(outer, &mut stats.rings_failed) {
            match ring(&r) {
                Some(r) => polys.push(Polygon::new(r, vec![])),
                None => stats.rings_failed += 1,
            }
        }
        for r in join_rings(inner, &mut stats.rings_failed) {
            let Some(r) = ring(&r) else {
                stats.rings_failed += 1;
                continue;
            };
            let p = Point::from(r.0[0]);
            match polys.iter_mut().find(|o| o.intersects(&p)) {
                Some(o) => o.interiors_push(r),
                None => stats.rings_failed += 1,
            }
        }
        polygons.extend(polys.into_iter().map(|p| (k, c, p)));
    }
    for (_, c, p) in polygons
        .into_iter()
        .filter(|(k, _, p)| inputs[*k].overlaps(p))
    {
        match c {
            Cover::Forest => extras.forest.push(p),
            Cover::Residential => extras.residential.push(p),
        }
    }

    Ok((w, stats, extras))
}

fn graph_node(w: &mut GraphWriter, gid: &mut [u32], pos: &[[f32; 2]], i: u32) -> u32 {
    let i = i as usize;
    if gid[i] == u32::MAX {
        let [lat, lon] = pos[i];
        let p = LatLon {
            lat: lat as f64,
            lon: lon as f64,
        };
        gid[i] = w.add_node(p, 0.0);
    }
    gid[i]
}

/// One edge over `seg` (node-table indices). A self-loop is split at its
/// middle vertex; its intermediate vertices are never split points, so the
/// halves always have distinct ends. A 2-vertex self-loop is dropped.
fn add_segment(
    w: &mut GraphWriter,
    gid: &mut [u32],
    pos: &[[f32; 2]],
    seg: &[u32],
    attrs: EdgeAttrs,
) {
    let last = seg.len() - 1;
    if seg[0] == seg[last] {
        if seg.len() >= 3 {
            let mid = seg.len() / 2;
            add_segment(w, gid, pos, &seg[..=mid], attrs);
            add_segment(w, gid, pos, &seg[mid..], attrs);
        }
        return;
    }
    let from = graph_node(w, gid, pos, seg[0]);
    let to = graph_node(w, gid, pos, seg[last]);
    let geom: Vec<(f64, f64, f32)> = seg
        .iter()
        .map(|&i| {
            let [lat, lon] = pos[i as usize];
            (lat as f64, lon as f64, 0.0)
        })
        .collect();
    let attrs = EdgeAttrs {
        length_m: polyline_length_m(geom.iter().copied()) as f32,
        ..attrs
    };
    w.add_edge(from, to, attrs, &geom);
}

/// Joins member ways end to end (either orientation) into closed rings of node
/// ids. A chain that cannot be closed counts in `failed` and is dropped.
fn join_rings(mut parts: Vec<Vec<i64>>, failed: &mut u64) -> Vec<Vec<i64>> {
    let mut rings = Vec::new();
    'next: while let Some(mut ring) = parts.pop() {
        if ring.len() < 2 {
            *failed += 1;
            continue;
        }
        while ring[0] != ring[ring.len() - 1] {
            let end = ring[ring.len() - 1];
            let Some(i) = parts
                .iter()
                .position(|p| p.first() == Some(&end) || p.last() == Some(&end))
            else {
                *failed += 1;
                continue 'next;
            };
            let mut p = parts.swap_remove(i);
            if p[0] != end {
                p.reverse();
            }
            ring.extend_from_slice(&p[1..]);
        }
        if ring.len() < 4 {
            *failed += 1;
            continue;
        }
        rings.push(ring);
    }
    rings
}
