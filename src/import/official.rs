//! Official hiking trails (swissTLM3D Wanderwege GeoPackage, LV95) matched
//! onto graph edges.

use std::path::Path;

use rayon::prelude::*;
use rstar::{PointDistance, RTree};
use rusqlite::{Connection, OpenFlags};

use super::{sample_xy, ImportError, Seg};
use crate::crs::Crs;
use crate::graph::{flags, GraphWriter, Surface};
use tracing::info;

#[derive(Debug, Clone)]
pub struct OfficialLine {
    pub lv95: Vec<[f64; 2]>,
    /// GeoPackage: 1 hiking / 2 mountain / 3 alpine trail. Shapefile: 1 on swisstopo's map /
    /// [`TLM_HARD`] / [`TLM_NATURAL`]. The two are never passed to the same call.
    pub category: u8,
}

pub const OFFICIAL_TOLERANCE_M: f64 = 20.0;
const SAMPLE_SPACING_M: f64 = 10.0;
/// Shapefile line categories from swissTLM3D `BELAGSART`; 1 means on swisstopo's map, no surface.
pub const TLM_HARD: u8 = 2;
pub const TLM_NATURAL: u8 = 3;
/// An unknown or inferred surface takes swisstopo's reading when its share is above this.
pub const TLM_FILL_SHARE: f32 = 0.5;
/// A tagged OSM surface takes swisstopo's reading when its share is at least this.
pub const TLM_OVERWRITE_SHARE: f32 = 0.8;
const TABLE: &str = "tlm_strassen_strasse";
const RTREE: &str = "rtree_tlm_strassen_strasse_geom";

fn category(v: &str) -> u8 {
    match v {
        "Bergwanderweg" => 2,
        "Alpinwanderweg" => 3,
        _ => 1,
    }
}

/// Read lines whose bbox intersects `clip_lv95` ([min_e, min_n, max_e, max_n]) — filter in SQL via the
/// rtree table if present (`rtree_tlm_strassen_strasse_geom`), else in Rust.
pub fn read_official_gpkg(
    path: &Path,
    clip_lv95: Option<[f64; 4]>,
) -> Result<Vec<OfficialLine>, ImportError> {
    let sql_err = |e: rusqlite::Error| ImportError::Format(format!("{}: {e}", path.display()));
    if !path.is_file() {
        return Err(ImportError::Format(format!(
            "{}: no such file",
            path.display()
        )));
    }
    let db =
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(sql_err)?;
    let has_rtree: bool = db
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name = ?1",
            [RTREE],
            |r| r.get::<_, i64>(0),
        )
        .map_err(sql_err)?
        > 0;
    let wanted = "t.wanderwege IS NOT NULL AND t.wanderwege <> ''";
    let (sql, params) = match clip_lv95 {
        Some(c) if has_rtree => (
            format!(
                "SELECT t.geom, t.wanderwege FROM {TABLE} t JOIN {RTREE} r ON r.id = t.id \
                 WHERE {wanted} AND r.maxx >= ?1 AND r.minx <= ?3 AND r.maxy >= ?2 AND r.miny <= ?4"
            ),
            c.to_vec(),
        ),
        _ => (
            format!("SELECT t.geom, t.wanderwege FROM {TABLE} t WHERE {wanted}"),
            vec![],
        ),
    };
    let mut stmt = db.prepare(&sql).map_err(sql_err)?;
    let mut rows = stmt
        .query(rusqlite::params_from_iter(params))
        .map_err(sql_err)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().map_err(sql_err)? {
        let Some(blob) = row.get::<_, Option<Vec<u8>>>(0).map_err(sql_err)? else {
            continue;
        };
        let cat = category(&row.get::<_, String>(1).map_err(sql_err)?);
        let lines = parse_gpkg_geometry(&blob)
            .ok_or_else(|| ImportError::Format(format!("{}: bad geometry blob", path.display())))?;
        for lv95 in lines {
            let hit = clip_lv95.is_none_or(|c| bbox_overlaps(&lv95, c));
            if lv95.len() >= 2 && hit {
                out.push(OfficialLine {
                    lv95,
                    category: cat,
                });
            }
        }
    }
    Ok(out)
}

/// All lines of a PolyLine/PolyLineZ shapefile (swissTLM3D `TLM_STRASSE.shp`, LV95), each part
/// its own line, keeping records whose bbox meets `clip_lv95` ([min_e, min_n, max_e, max_n]).
/// Lines of record `i` get category `belag[i]` (from [`read_tlm_belag`]), or 1 when `belag` is empty.
pub fn read_tlm_shp(
    path: &Path,
    clip_lv95: Option<[f64; 4]>,
    belag: &[u8],
) -> Result<Vec<OfficialLine>, ImportError> {
    let bad = |m: &str| ImportError::Format(format!("{}: {m}", path.display()));
    let file = std::fs::File::open(path).map_err(|e| bad(&e.to_string()))?;
    // SAFETY: read-only map of an input file nobody writes during the import.
    let b = unsafe { memmap2::Mmap::map(&file) }.map_err(|e| bad(&e.to_string()))?;
    if b.len() < 100 || b[0..4] != 9994i32.to_be_bytes() {
        return Err(bad("not a shapefile"));
    }
    let i32le = |i: usize| i32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let f64le = |i: usize| f64::from_le_bytes(b[i..i + 8].try_into().unwrap());
    let mut out = Vec::new();
    let mut at = 100;
    let mut records = 0;
    while at + 8 <= b.len() {
        let len = i32::from_be_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize * 2;
        let c = at + 8;
        at = c + len;
        if at > b.len() {
            return Err(bad("truncated record"));
        }
        let cat = belag.get(records).copied().unwrap_or(1);
        records += 1;
        // A polyline record starts with 44 bytes: shape type, bbox, part and point counts.
        if len < 44 || !matches!(i32le(c), 3 | 13 | 23) {
            continue; // null shape, or not a polyline
        }
        let bbox = [f64le(c + 4), f64le(c + 12), f64le(c + 20), f64le(c + 28)];
        if clip_lv95
            .is_some_and(|k| bbox[2] < k[0] || bbox[0] > k[2] || bbox[3] < k[1] || bbox[1] > k[3])
        {
            continue;
        }
        let (parts, points) = (i32le(c + 36) as usize, i32le(c + 40) as usize);
        let pts_at = c + 44 + 4 * parts;
        if pts_at + 16 * points > at {
            return Err(bad("bad polyline record"));
        }
        let starts: Vec<usize> = (0..parts).map(|k| i32le(c + 44 + 4 * k) as usize).collect();
        for (k, &s0) in starts.iter().enumerate() {
            let s1 = starts.get(k + 1).copied().unwrap_or(points).min(points);
            let lv95: Vec<[f64; 2]> = (s0..s1)
                .map(|j| [f64le(pts_at + 16 * j), f64le(pts_at + 16 * j + 8)])
                .collect();
            if lv95.len() >= 2 {
                out.push(OfficialLine {
                    lv95,
                    category: cat,
                });
            }
        }
    }
    if !belag.is_empty() && belag.len() != records {
        return Err(bad(&format!(
            "{records} shapefile records but {} BELAGSART values",
            belag.len()
        )));
    }
    Ok(out)
}

/// One category per record of the swissTLM3D `TLM_STRASSE.dbf`: [`TLM_HARD`] for `BELAGSART`
/// `Hart`, [`TLM_NATURAL`] for `Natur`, 1 otherwise.
pub fn read_tlm_belag(path: &Path) -> Result<Vec<u8>, ImportError> {
    let bad = |m: &str| ImportError::Format(format!("{}: {m}", path.display()));
    let file = std::fs::File::open(path).map_err(|e| bad(&e.to_string()))?;
    // SAFETY: read-only map of an input file nobody writes during the import.
    let b = unsafe { memmap2::Mmap::map(&file) }.map_err(|e| bad(&e.to_string()))?;
    if b.len() < 32 {
        return Err(bad("not a dBASE file"));
    }
    let records = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
    let header = u16::from_le_bytes([b[8], b[9]]) as usize;
    let rec_len = u16::from_le_bytes([b[10], b[11]]) as usize;
    let (mut at, mut off, mut field) = (32, 1, None);
    while at + 32 <= header.min(b.len()) && b[at] != 0x0D {
        let d = &b[at..at + 32];
        let name = d[..11].split(|&c| c == 0).next().unwrap_or_default();
        if name == b"BELAGSART" {
            field = Some((off, d[16] as usize));
            break;
        }
        off += d[16] as usize;
        at += 32;
    }
    let (off, width) = field.ok_or_else(|| bad("no BELAGSART field"))?;
    if off + width > rec_len {
        return Err(bad("BELAGSART field outside the record"));
    }
    if header + records * rec_len > b.len() {
        return Err(bad("truncated file"));
    }
    Ok((0..records)
        .map(|i| {
            let s = header + i * rec_len + off;
            match b[s..s + width].trim_ascii() {
                b"Hart" => TLM_HARD,
                b"Natur" => TLM_NATURAL,
                _ => 1,
            }
        })
        .collect())
}

fn bbox_overlaps(pts: &[[f64; 2]], [x0, y0, x1, y1]: [f64; 4]) -> bool {
    let (mut a, mut b) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in pts {
        a = [a[0].min(p[0]), a[1].min(p[1])];
        b = [b[0].max(p[0]), b[1].max(p[1])];
    }
    b[0] >= x0 && a[0] <= x1 && b[1] >= y0 && a[1] <= y1
}

/// Bounds-checked little/big-endian reader over a byte slice.
struct Rd<'a> {
    b: &'a [u8],
    pos: usize,
}

impl Rd<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.pos..self.pos.checked_add(n)?)?;
        self.pos += n;
        Some(s)
    }
    fn u32(&mut self, le: bool) -> Option<u32> {
        let a: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(if le {
            u32::from_le_bytes(a)
        } else {
            u32::from_be_bytes(a)
        })
    }
    fn f64(&mut self, le: bool) -> Option<f64> {
        let a: [u8; 8] = self.take(8)?.try_into().ok()?;
        Some(if le {
            f64::from_le_bytes(a)
        } else {
            f64::from_be_bytes(a)
        })
    }
}

/// GPKG geometry blob → LV95 polylines (one per LineString, several for a
/// MultiLineString). None on a malformed blob or another geometry type.
fn parse_gpkg_geometry(blob: &[u8]) -> Option<Vec<Vec<[f64; 2]>>> {
    let mut r = Rd { b: blob, pos: 0 };
    if r.take(2)? != b"GP" {
        return None;
    }
    let flags = r.take(2)?[1];
    let envelope = [0, 32, 48, 48, 64].get(((flags >> 1) & 7) as usize)?;
    r.take(4 + envelope)?;
    let mut out = Vec::new();
    wkb(&mut r, &mut out, true)?;
    Some(out)
}

fn wkb(r: &mut Rd, out: &mut Vec<Vec<[f64; 2]>>, allow_multi: bool) -> Option<()> {
    let le = r.take(1)?[0] == 1;
    let t = r.u32(le)?;
    let (ewkb_z, ewkb_m) = (t & 0x8000_0000 != 0, t & 0x4000_0000 != 0);
    let t = t & 0x0FFF_FFFF;
    let (base, iso) = (t % 1000, t / 1000);
    let dims = 2
        + usize::from(ewkb_z || iso == 1 || iso == 3)
        + usize::from(ewkb_m || iso == 2 || iso == 3);
    let n = r.u32(le)? as usize;
    match base {
        2 => {
            // Reject counts the blob cannot hold before allocating.
            if n.checked_mul(dims * 8)? > r.b.len() - r.pos {
                return None;
            }
            let mut line = Vec::with_capacity(n);
            for _ in 0..n {
                let (e, nn) = (r.f64(le)?, r.f64(le)?);
                r.take((dims - 2) * 8)?;
                line.push([e, nn]);
            }
            out.push(line);
        }
        5 if allow_multi => {
            for _ in 0..n {
                wkb(r, out, false)?;
            }
        }
        _ => return None,
    }
    Some(())
}

/// An edge is official when ≥ 50 % of its sample points (every ~10 m along its geometry, endpoints
/// included) lie within tolerance of some official line (R-tree of LV95 line segments); it takes the
/// category of the line nearest to the majority of its matching samples. Returns edges marked.
pub fn apply_official(w: &mut GraphWriter, lines: &[OfficialLine], tolerance_m: f64) -> u64 {
    apply_official_where(w, lines, tolerance_m, |_| true)
}

/// Like [`apply_official`], restricted to edges where `mask(e)` is true.
pub fn apply_official_where(
    w: &mut GraphWriter,
    lines: &[OfficialLine],
    tolerance_m: f64,
    mask: impl Fn(u32) -> bool + Sync,
) -> u64 {
    let mut marked = 0;
    for (e, (c, _)) in match_edges(w, lines, tolerance_m, &mask)
        .into_iter()
        .enumerate()
    {
        if c > 0 {
            w.edge_attrs_mut(e as u32).official_category = c;
            marked += 1;
        }
    }
    marked
}

/// Sets `flags::IN_TLM` on edges that match a swissTLM3D way by the same rule (ADR 0007), and
/// takes the way's surface per [`tlm_surface`] (ADR 0155). Returns edges flagged.
pub fn apply_tlm(w: &mut GraphWriter, lines: &[OfficialLine], tolerance_m: f64) -> u64 {
    apply_tlm_where(w, lines, tolerance_m, |_| true)
}

/// Like [`apply_tlm`], restricted to edges where `mask(e)` is true.
pub fn apply_tlm_where(
    w: &mut GraphWriter,
    lines: &[OfficialLine],
    tolerance_m: f64,
    mask: impl Fn(u32) -> bool + Sync,
) -> u64 {
    let mut marked = 0;
    // [filled, inferred changed, tagged overwritten] × [to paved, to unpaved]
    let mut counts = [[0u64; 2]; 3];
    for (e, (c, share)) in match_edges(w, lines, tolerance_m, &mask)
        .into_iter()
        .enumerate()
    {
        if c == 0 {
            continue;
        }
        let a = w.edge_attrs_mut(e as u32);
        a.flags |= flags::IN_TLM;
        marked += 1;
        let inferred = a.flags & flags::SURFACE_INFERRED != 0;
        let kind = if a.surface == Surface::Unknown {
            0
        } else if inferred {
            1
        } else {
            2
        };
        if let Some(s) = tlm_surface(a.surface, kind == 2, c, share) {
            a.surface = s;
            a.flags &= !flags::SURFACE_INFERRED;
            counts[kind][usize::from(s == Surface::Unpaved)] += 1;
        }
    }
    info!(
        filled_paved = counts[0][0],
        filled_unpaved = counts[0][1],
        inferred_paved = counts[1][0],
        inferred_unpaved = counts[1][1],
        overwritten_paved = counts[2][0],
        overwritten_unpaved = counts[2][1],
        "tlm surface"
    );
    marked
}

/// Surface an edge takes from a matched swisstopo way of `category` voted by `share` of its
/// samples, or `None` to keep `osm`. `tagged` is false for `Unknown` and inferred surfaces.
pub fn tlm_surface(osm: Surface, tagged: bool, category: u8, share: f32) -> Option<Surface> {
    let tlm = match category {
        TLM_HARD => Surface::Paved,
        TLM_NATURAL => Surface::Unpaved,
        _ => return None,
    };
    let hard = |s| matches!(s, Surface::Asphalt | Surface::Paved);
    if osm != Surface::Unknown && hard(osm) == hard(tlm) {
        return None;
    }
    let enough = if tagged {
        share >= TLM_OVERWRITE_SHARE
    } else {
        share > TLM_FILL_SHARE
    };
    enough.then_some(tlm)
}

/// Per edge: the matched line category and the share of samples that voted for it, `(0, 0.0)`
/// for no match.
fn match_edges(
    w: &GraphWriter,
    lines: &[OfficialLine],
    tolerance_m: f64,
    mask: &(impl Fn(u32) -> bool + Sync),
) -> Vec<(u8, f32)> {
    if !(0..w.edge_count() as u32).any(mask) {
        return vec![(0, 0.0); w.edge_count()];
    }
    let segs: Vec<Seg> = lines
        .iter()
        .enumerate()
        .flat_map(|(i, l)| {
            l.lv95.windows(2).map(move |s| Seg {
                a: s[0],
                b: s[1],
                id: i as u32,
            })
        })
        .collect();
    let tree = RTree::bulk_load(segs);
    let tol2 = tolerance_m * tolerance_m;
    let writer = w;
    (0..writer.edge_count() as u32)
        .into_par_iter()
        .map(|e| {
            if !mask(e) {
                return (0, 0.0);
            }
            let samples = sample_xy(writer.edge_geometry(e), SAMPLE_SPACING_M, Crs::Lv95);
            // Votes per category (index 1..=3) of the nearest line within tolerance.
            let mut votes = [0usize; 4];
            for p in &samples {
                if let Some(s) = tree.nearest_neighbor(p).filter(|s| s.distance_2(p) <= tol2) {
                    votes[lines[s.id as usize].category.min(3) as usize] += 1;
                }
            }
            let matched: usize = votes.iter().sum();
            if samples.is_empty() || matched * 2 < samples.len() {
                return (0, 0.0);
            }
            // Ties go to the lower category.
            let c = (1..=3u8)
                .max_by_key(|&c| (votes[c as usize], std::cmp::Reverse(c)))
                .unwrap_or(0);
            (c, votes[c as usize] as f32 / samples.len() as f32)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tlm_surface_rule() {
        use Surface as S;
        // Unknown is filled when more than half of the samples agree.
        assert_eq!(
            tlm_surface(S::Unknown, false, TLM_HARD, 0.6),
            Some(S::Paved)
        );
        assert_eq!(
            tlm_surface(S::Unknown, false, TLM_NATURAL, 0.6),
            Some(S::Unpaved)
        );
        // Half is not enough: a two-sample stub with one vote each way stays as it is.
        assert_eq!(tlm_surface(S::Unknown, false, TLM_HARD, 0.5), None);
        assert_eq!(tlm_surface(S::Asphalt, false, TLM_NATURAL, 0.5), None);
        // Inferred values change when the class differs.
        assert_eq!(
            tlm_surface(S::Asphalt, false, TLM_NATURAL, 0.6),
            Some(S::Unpaved)
        );
        assert_eq!(tlm_surface(S::Gravel, false, TLM_HARD, 0.6), Some(S::Paved));
        // Same class keeps the finer OSM value.
        for s in [
            S::Compacted,
            S::Gravel,
            S::Dirt,
            S::Grass,
            S::Rock,
            S::Unpaved,
        ] {
            assert_eq!(tlm_surface(s, true, TLM_NATURAL, 1.0), None);
        }
        for s in [S::Asphalt, S::Paved] {
            assert_eq!(tlm_surface(s, true, TLM_HARD, 1.0), None);
        }
        // Tagged values need TLM_OVERWRITE_SHARE.
        assert_eq!(tlm_surface(S::Asphalt, true, TLM_NATURAL, 0.79), None);
        assert_eq!(
            tlm_surface(S::Asphalt, true, TLM_NATURAL, 0.8),
            Some(S::Unpaved)
        );
        assert_eq!(tlm_surface(S::Dirt, true, TLM_HARD, 0.9), Some(S::Paved));
        // No surface on the swisstopo way, or no match.
        assert_eq!(tlm_surface(S::Unknown, false, 1, 1.0), None);
        assert_eq!(tlm_surface(S::Unknown, false, 0, 0.0), None);
    }
}
