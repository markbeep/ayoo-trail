//! Forward A* between snaps, route assembly and per-route metrics (design §8–§10).

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

use crate::cost::{
    best_tech_factor, edge_cost_with, score, term_minima, traffic_class, Breakdown, FactorTable,
    Profile, Weights, WIDE_VIEW,
};
use crate::geodesy::{gain_loss, haversine_m, polyline_length_m, LocalProjection};
use crate::graph::{flags, Direction, Graph, LatLon, FLAT_BAND, GRADE_BANDS};
use crate::snap::Snap;

/// Default for `Profile::repeat`.
pub const REPEAT_PENALTY: f64 = 5.0;

/// One traversed piece of an edge. from_t < to_t = forward along the edge, from_t > to_t = backward.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RouteStep {
    pub edge: u32,
    pub from_t: f32,
    pub to_t: f32,
}

impl RouteStep {
    pub fn direction(&self) -> Direction {
        if self.from_t > self.to_t {
            Direction::Backward
        } else {
            Direction::Forward
        }
    }

    pub fn fraction(&self) -> f64 {
        (self.to_t - self.from_t).abs() as f64
    }
}

/// Dense bitset over edge ids (Vec<u64>); consulted in the hot loop.
pub struct Visited {
    bits: Vec<u64>,
}

impl Visited {
    pub fn new(edge_count: usize) -> Self {
        Visited {
            bits: vec![0; edge_count.div_ceil(64)],
        }
    }

    pub fn insert(&mut self, e: u32) {
        let i = e as usize / 64;
        if i >= self.bits.len() {
            self.bits.resize(i + 1, 0);
        }
        self.bits[i] |= 1 << (e % 64);
    }

    pub fn is_empty(&self) -> bool {
        self.bits.iter().all(|&w| w == 0)
    }

    pub fn contains(&self, e: u32) -> bool {
        self.bits
            .get(e as usize / 64)
            .is_some_and(|w| w & (1 << (e % 64)) != 0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub steps: Vec<RouteStep>,
    pub distance_m: f64,
    pub climb_m: f64,
    pub descent_m: f64,
    pub cost: f64,
}

/// Per-thread search state; `stamp != gen` means "unset", so queries never clear O(n) memory.
#[derive(Default)]
struct Scratch {
    gen: u32,
    stamp: Vec<u32>,
    dist: Vec<f64>,
    /// Step that reached the node, and whether it is the start partial.
    pred: Vec<(RouteStep, bool)>,
}

thread_local! {
    static SCRATCH: RefCell<Scratch> = RefCell::new(Scratch::default());
}

fn key(x: f64) -> u64 {
    // Bits of a non-negative f64 order like the value.
    x.max(0.0).to_bits()
}

/// Cooperative cancellation marker returned by `*_cancellable` routing functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

/// Forward A* between two snaps. Edges in `visited` cost ×`p.repeat`. None if unreachable
/// or if a snapped edge is not traversable under the profile.
pub fn route(g: &Graph, p: &Profile, start: Snap, end: Snap, visited: &Visited) -> Option<Route> {
    route_cancellable(g, p, start, end, visited, &AtomicBool::new(false))
        .ok()
        .flatten()
}

/// Cancellable variant of [`route`]; checks `cancel` at entry and every 4096 A* heap pops.
pub fn route_cancellable(
    g: &Graph,
    p: &Profile,
    start: Snap,
    end: Snap,
    visited: &Visited,
    cancel: &AtomicBool,
) -> Result<Option<Route>, Cancelled> {
    astar(g, p, start, end, visited, None, cancel)
}

/// [`route_cancellable`] with no repeat penalty that only uses edges in `allowed` (plus the
/// start and end snap edges): reproduces a kept leg (ADR 0030).
pub fn route_within_cancellable(
    g: &Graph,
    p: &Profile,
    start: Snap,
    end: Snap,
    allowed: &Visited,
    cancel: &AtomicBool,
) -> Result<Option<Route>, Cancelled> {
    let none = Visited::new(0);
    astar(g, p, start, end, &none, Some(allowed), cancel)
}

/// Per leg, the edges whose every segment (consecutive vertex pair, either order) is a segment
/// of that leg's [lon, lat] polyline, compared at the 1e-6 rounding `route_json` emits. One pass
/// over all edges.
pub fn leg_corridors(g: &Graph, legs: &[Option<&[[f64; 2]]>]) -> Vec<Option<Visited>> {
    type Key = (i64, i64);
    let k = |lon: f64, lat: f64| ((lon * 1e6).round() as i64, (lat * 1e6).round() as i64);
    let seg = |a: Key, b: Key| if a <= b { (a, b) } else { (b, a) };
    // Segment -> bitmask of the legs through it.
    let mut on: HashMap<(Key, Key), u128> = HashMap::new();
    for (i, line) in legs.iter().enumerate() {
        assert!(i < 128, "at most 128 legs");
        for w in line.iter().flat_map(|l| l.windows(2)) {
            *on.entry(seg(k(w[0][0], w[0][1]), k(w[1][0], w[1][1])))
                .or_default() |= 1 << i;
        }
    }
    let mut out: Vec<Option<Visited>> = legs
        .iter()
        .map(|l| l.map(|_| Visited::new(g.edge_count())))
        .collect();
    for e in 0..g.edge_count() as u32 {
        let pts: Vec<Key> = g
            .edge_geometry(e)
            .map(|(lat, lon, _)| k(lon, lat))
            .collect();
        let mut mask = if pts.len() < 2 { 0 } else { u128::MAX };
        for w in pts.windows(2) {
            mask &= on.get(&seg(w[0], w[1])).copied().unwrap_or(0);
            if mask == 0 {
                break;
            }
        }
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            if let Some(Some(v)) = out.get_mut(i) {
                v.insert(e);
            }
        }
    }
    out
}

fn astar(
    g: &Graph,
    p: &Profile,
    start: Snap,
    end: Snap,
    visited: &Visited,
    allowed: Option<&Visited>,
    cancel: &AtomicBool,
) -> Result<Option<Route>, Cancelled> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Cancelled);
    }
    let m = g.edge_count() as u32;
    if start.edge >= m || end.edge >= m {
        return Ok(None);
    }
    if !g.init_hot(cancel) {
        return Err(Cancelled);
    }
    // Full-edge cost in a direction, with the repetition penalty.
    let table = FactorTable::new(&p.weights);
    let plain = p.exclude.is_empty();
    let full = |e: u32, dir: Direction| {
        let pen = if visited.contains(e) { p.repeat } else { 1.0 };
        if !plain {
            return edge_cost_with(g, e, dir, p, &table).map(|c| c.cost * pen);
        }
        // Same value as `edge_cost_with` without exclusions, from one record.
        let a = g.hot_edge(e);
        p.access()
            .allows(a.sac, a.flags)
            .then(|| a.len_cm as f64 / 100.0 * table.hot_breakdown(a, dir).product() * pen)
    };
    let step = |edge, from_t, to_t| RouteStep { edge, from_t, to_t };
    let Some(s_fwd) = full(start.edge, Direction::Forward) else {
        return Ok(None);
    };
    let Some(s_bwd) = full(start.edge, Direction::Backward) else {
        return Ok(None);
    };
    let Some(e_fwd) = full(end.edge, Direction::Forward) else {
        return Ok(None);
    };
    let Some(e_bwd) = full(end.edge, Direction::Backward) else {
        return Ok(None);
    };

    // Best GOAL: (cost, node the final step leaves from or None for the direct partial, final step).
    let mut best: Option<(f64, Option<u32>, RouteStep)> = None;
    if start.edge == end.edge {
        let c = if end.t >= start.t { s_fwd } else { s_bwd };
        let c = c * (end.t - start.t).abs() as f64;
        best = Some((c, None, step(start.edge, start.t, end.t)));
    }

    let h_per_m = p.min_cost_per_m();
    // Planar distance at the goal's latitude: no trig per node. It overestimates the
    // haversine by < 0.5 % for nodes within ~0.5° of latitude, which the 1 % slack covers.
    let proj = LocalProjection::new(end.pos.lat);
    let goal = proj.project(end.pos);
    let h_per_m = h_per_m * 0.99;
    let h = |n: u32| {
        let q = proj.project(g.node(n));
        (q[0] - goal[0]).hypot(q[1] - goal[1]) * h_per_m
    };
    let (end_from, end_to) = (g.edge_from(end.edge), g.edge_to(end.edge));

    SCRATCH.with_borrow_mut(|s| {
        let n = g.node_count();
        if s.stamp.len() < n {
            s.stamp.resize(n, 0);
            s.dist.resize(n, 0.0);
            s.pred.resize(n, (step(0, 0.0, 0.0), false));
        }
        s.gen = s.gen.wrapping_add(1);
        if s.gen == 0 {
            s.stamp.fill(0);
            s.gen = 1;
        }
        let gen = s.gen;

        let mut heap = BinaryHeap::new();
        let relax = |s: &mut Scratch, heap: &mut BinaryHeap<_>, v: u32, d: f64, pr| {
            let i = v as usize;
            if s.stamp[i] != gen || d < s.dist[i] {
                s.stamp[i] = gen;
                s.dist[i] = d;
                s.pred[i] = pr;
                heap.push(Reverse((key(d + h(v)), key(d), v)));
            }
        };
        let (a, b) = (g.edge_from(start.edge), g.edge_to(start.edge));
        let t = start.t as f64;
        relax(
            s,
            &mut heap,
            b,
            s_fwd * (1.0 - t),
            (step(start.edge, start.t, 1.0), true),
        );
        relax(
            s,
            &mut heap,
            a,
            s_bwd * t,
            (step(start.edge, start.t, 0.0), true),
        );

        let mut pops = 0u32;
        while let Some(Reverse((f, d, u))) = heap.pop() {
            pops = pops.wrapping_add(1);
            if (pops & 4095) == 0 && cancel.load(Ordering::Relaxed) {
                return Err(Cancelled);
            }
            if best.is_some_and(|(c, _, _)| f >= key(c)) {
                break;
            }
            let d = f64::from_bits(d);
            if d > s.dist[u as usize] {
                continue;
            }
            // Virtual GOAL from either endpoint of the end edge.
            for (node, c, from_t) in [
                (end_from, e_fwd * end.t as f64, 0.0),
                (end_to, e_bwd * (1.0 - end.t as f64), 1.0),
            ] {
                if u == node && best.is_none_or(|(b, _, _)| d + c < b) {
                    best = Some((d + c, Some(u), step(end.edge, from_t, end.t)));
                }
            }
            for (e, dir) in g.neighbors(u) {
                if allowed.is_some_and(|a| !a.contains(e) && e != start.edge && e != end.edge) {
                    continue;
                }
                let Some(c) = full(e, dir) else { continue };
                let a = g.hot_edge(e);
                let (v, st) = match dir {
                    Direction::Forward => (a.to, step(e, 0.0, 1.0)),
                    Direction::Backward => (a.from, step(e, 1.0, 0.0)),
                };
                relax(s, &mut heap, v, d + c, (st, false));
            }
        }

        let Some((cost, mut node, last)) = best else {
            return Ok(None);
        };
        let mut steps = vec![last];
        while let Some(v) = node {
            let (st, seed) = s.pred[v as usize];
            steps.push(st);
            node = (!seed).then(|| match st.direction() {
                Direction::Forward => g.edge_from(st.edge),
                Direction::Backward => g.edge_to(st.edge),
            });
        }
        steps.reverse();
        Ok(Some(assemble(g, steps, cost)))
    })
}

/// Consecutive legs through 2+ snaps with an empty `Visited` (manual routing, out-and-back allowed).
/// Concatenates steps; within a leg, merges a step into the previous one when it is the same edge,
/// same direction, and contiguous (prev.to_t == next.from_t). None if any leg fails or fewer than 2 snaps.
pub fn route_via(g: &Graph, p: &Profile, snaps: &[Snap]) -> Option<Route> {
    route_via_cancellable(g, p, snaps, &AtomicBool::new(false))
        .ok()
        .flatten()
}

/// Cancellable variant of [`route_via`].
pub fn route_via_cancellable(
    g: &Graph,
    p: &Profile,
    snaps: &[Snap],
    cancel: &AtomicBool,
) -> Result<Option<Route>, Cancelled> {
    route_legs_with_cancellable(
        g,
        snaps,
        &mut Visited::new(g.edge_count()),
        |_| false,
        |a, b, v| route_cancellable(g, p, a, b, v, cancel),
        |_| false,
        cancel,
    )
}

/// Routes consecutive legs via `leg(from, to, visited)`, marking traversed edges with `mark`
/// into `visited` (loop generation). When `hold(i)` holds, edges of the leg ending at `snaps[i]`
/// count as visited only from the leg after next (ADR 0146).
pub(crate) fn route_legs_with_cancellable(
    g: &Graph,
    snaps: &[Snap],
    visited: &mut Visited,
    mark: impl Fn(u32) -> bool,
    leg: impl Fn(Snap, Snap, &Visited) -> Result<Option<Route>, Cancelled>,
    hold: impl Fn(usize) -> bool,
    cancel: &AtomicBool,
) -> Result<Option<Route>, Cancelled> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Cancelled);
    }
    if snaps.len() < 2 {
        return Ok(None);
    }
    let mut steps: Vec<RouteStep> = Vec::new();
    let mut cost = 0.0;
    let mut held: Vec<u32> = Vec::new();
    for (i, w) in snaps.windows(2).enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        let Some(leg) = leg(w[0], w[1], visited)? else {
            return Ok(None);
        };
        cost += leg.cost;
        for e in held.drain(..) {
            visited.insert(e);
        }
        let marked = leg.steps.iter().map(|s| s.edge).filter(|&e| mark(e));
        if hold(i + 1) {
            held.extend(marked);
        } else {
            for e in marked {
                visited.insert(e);
            }
        }
        // Merge only within the leg: each via's snap point stays a geometry vertex (ADR 0030).
        let leg_start = steps.len();
        for st in leg.steps {
            let within = steps.len() > leg_start;
            match steps.last_mut() {
                Some(prev)
                    if within
                        && prev.edge == st.edge
                        && prev.direction() == st.direction()
                        && prev.to_t == st.from_t =>
                {
                    prev.to_t = st.to_t
                }
                _ => steps.push(st),
            }
        }
    }
    Ok(Some(assemble(g, steps, cost)))
}

/// Cancels immediate out-and-backs (along an edge, then straight back along it), so a via point
/// on a dead end does not leave a spur in a generated loop. Stack-based, so multi-edge spurs
/// unwind fully. A turnaround exactly at a `keep` snap (a must-pass summit, ADR 0146) stays. `cost`
/// is kept from the input; distance, climb and descent are recomputed.
pub fn drop_backtracks(g: &Graph, r: Route, keep: &[Snap]) -> Route {
    let mut out: Vec<RouteStep> = Vec::with_capacity(r.steps.len());
    for st in r.steps {
        let mut cur = Some(st);
        while let Some(st) = cur.take() {
            let kept = keep.iter().any(|k| k.edge == st.edge && k.t == st.from_t);
            match out.last() {
                Some(prev)
                    if !kept
                        && prev.edge == st.edge
                        && prev.direction() != st.direction()
                        && prev.to_t == st.from_t =>
                {
                    // Re-check the net step against the one before: a spur can be split at a
                    // via mid-edge (a leg boundary), so its pieces unwind one by one.
                    let net = RouteStep {
                        to_t: st.to_t,
                        ..*prev
                    };
                    out.pop();
                    cur = (net.from_t != net.to_t).then_some(net);
                }
                _ => out.push(st),
            }
        }
    }
    assemble(g, out, r.cost)
}

/// Drops zero-length steps and totals distance, climb and descent.
pub(crate) fn assemble(g: &Graph, mut steps: Vec<RouteStep>, cost: f64) -> Route {
    steps.retain(|s| s.from_t != s.to_t);
    let (mut distance_m, mut climb_m, mut descent_m) = (0.0, 0.0, 0.0);
    for s in &steps {
        distance_m += step_len(g, s);
        let (up, down) = if s.fraction() >= 1.0 {
            let a = g.edge_attrs(s.edge);
            (a.gain as f64, a.loss as f64)
        } else {
            gain_loss(&slice(g, s).iter().map(|v| v.2).collect::<Vec<_>>())
        };
        let (up, down) = match s.direction() {
            // Sliced geometry is already in travel order; stored gain/loss are forward.
            Direction::Backward if s.fraction() >= 1.0 => (down, up),
            _ => (up, down),
        };
        climb_m += up;
        descent_m += down;
    }
    Route {
        steps,
        distance_m,
        climb_m,
        descent_m,
        cost,
    }
}

fn step_len(g: &Graph, s: &RouteStep) -> f64 {
    s.fraction() * polyline_length_m(g.edge_geometry(s.edge))
}

/// The step's geometry between from_t and to_t (haversine-length fractions, as in snapping),
/// in travel order.
fn slice(g: &Graph, s: &RouteStep) -> Vec<(f64, f64, f32)> {
    let pts: Vec<_> = g.edge_geometry(s.edge).collect();
    let total = polyline_length_m(pts.iter().copied());
    let (lo, hi) = if s.from_t <= s.to_t {
        (s.from_t, s.to_t)
    } else {
        (s.to_t, s.from_t)
    };
    let (lo, hi) = (lo as f64 * total, hi as f64 * total);
    let mut out = Vec::new();
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = haversine_m(LatLon { lat: a.0, lon: a.1 }, LatLon { lat: b.0, lon: b.1 });
        let lerp = |x: f64| {
            let t = if l > 0.0 {
                ((x - acc) / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (
                a.0 + (b.0 - a.0) * t,
                a.1 + (b.1 - a.1) * t,
                a.2 + (b.2 - a.2) * t as f32,
            )
        };
        if out.is_empty() && lo <= acc + l {
            out.push(lerp(lo));
        }
        if !out.is_empty() {
            if hi <= acc + l {
                out.push(lerp(hi));
                break;
            }
            out.push(b);
        }
        acc += l;
    }
    if out.is_empty() {
        // Degenerate (single-vertex or zero-length) geometry.
        out.extend(pts.first());
    }
    if s.direction() == Direction::Backward {
        out.reverse();
    }
    out
}

/// Sliced (lat, lon, z) polyline in travel order: each step's geometry between from_t and to_t
/// (interpolating the cut points, including z), reversed for backward steps; the duplicated
/// vertex where consecutive steps meet appears once.
pub fn route_geometry(g: &Graph, r: &Route) -> Vec<(f64, f64, f32)> {
    let mut out: Vec<(f64, f64, f32)> = Vec::new();
    for s in &r.steps {
        let pts = slice(g, s);
        let skip = usize::from(!out.is_empty());
        out.extend(pts.into_iter().skip(skip));
    }
    out
}

/// One value per `route_geometry` vertex: `f` of the step leaving it, so the last vertex repeats
/// the last step's.
fn per_vertex<T: Copy>(g: &Graph, r: &Route, f: impl Fn(&RouteStep) -> T) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for s in &r.steps {
        let c = f(s);
        let n = slice(g, s).len();
        if let Some(last) = out.last_mut() {
            *last = c;
            out.extend(std::iter::repeat_n(c, n.saturating_sub(1)));
        } else {
            out.extend(std::iter::repeat_n(c, n));
        }
    }
    out
}

/// Cost per meter (incl. exclusion penalty) per `route_geometry` vertex. For coloring the line.
pub fn route_cost_per_m(g: &Graph, r: &Route, p: &Profile) -> Vec<f64> {
    let t = FactorTable::new(&p.weights);
    per_vertex(g, r, |s| {
        edge_cost_with(g, s.edge, s.direction(), p, &t).map_or(0.0, |c| c.per_m)
    })
}

/// Whether the step leaving each `route_geometry` vertex is on a swisstopo way (`IN_TLM`), aligned
/// with `route_cost_per_m` (ADR 0009).
pub fn route_in_tlm(g: &Graph, r: &Route) -> Vec<bool> {
    per_vertex(g, r, |s| g.edge_attrs(s.edge).flags & flags::IN_TLM != 0)
}

/// `Surface` byte of the step leaving each `route_geometry` vertex (ADR 0018).
pub fn route_surface(g: &Graph, r: &Route) -> Vec<u8> {
    per_vertex(g, r, |s| g.edge_attrs(s.edge).surface as u8)
}

/// Per step: the `route_geometry` vertex it starts at, and each term's factor relative to the
/// best that term can be under `p` (1 = ideal). Consecutive equal steps are merged.
/// Shows which term makes a stretch expensive (ADR 0097).
pub fn route_term_steps(g: &Graph, r: &Route, p: &Profile) -> Vec<(usize, Breakdown)> {
    let best = term_minima(&p.weights);
    let rel = |f: f32, b: f32| {
        if b > 0.0 {
            (f / b * 100.0).round() / 100.0
        } else {
            1.0
        }
    };
    let mut out: Vec<(usize, Breakdown)> = Vec::new();
    let mut at = 0usize;
    let t = FactorTable::new(&p.weights);
    for s in &r.steps {
        let f = t.breakdown(g, s.edge, s.direction());
        let b = Breakdown {
            slope: rel(f.slope, best.slope),
            surface: rel(f.surface, best.surface),
            tech: rel(f.tech, best.tech),
            official: rel(f.official, best.official),
            forest: rel(f.forest, best.forest),
            urban: rel(f.urban, best.urban),
            traffic: rel(f.traffic, best.traffic),
            view: rel(f.view, best.view),
        };
        if out.last().is_none_or(|(_, prev)| *prev != b) {
            out.push((at, b));
        }
        at += slice(g, s).len().saturating_sub(1);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RouteStats {
    pub distance_m: f64,
    pub climb_m: f64,
    pub descent_m: f64,
    /// Indexed by `Surface as u8`.
    pub surface_m: [f64; 8],
    /// Travel direction (backward steps use reversed bands).
    pub grade_m: [f64; 9],
    /// Index = sac 0..=6.
    pub sac_m: [f64; 7],
    pub official_m: f64,
    /// official_m / distance (0 if distance 0).
    pub official_share: f64,
    /// Σ length * forest_pct/100.
    pub forest_m: f64,
    /// Index = urban class 0..=2.
    pub urban_m: [f64; 3],
    /// Meters on unclassified/residential, tertiary, secondary and primary roads (ADR 0129).
    pub traffic_m: [f64; 4],
    /// Meters with a view score of at least `cost::WIDE_VIEW` (ADR 0136).
    pub wide_view_m: f64,
    pub missing_tags_m: f64,
    pub surface_inferred_m: f64,
    /// Length-weighted mean of edge_factors under `weights.unit()` (ADR 0109).
    pub breakdown: Breakdown,
    /// Σ len * edge_factors(.., &Weights::default()).product() / distance.
    pub mean_factor_default: f64,
    /// Σ len * edge factors under the user's weights (no climb pressure) / distance, against the
    /// smallest those weights allow: 1 = every meter as good as it gets. Ranks loops (ADR 0118).
    pub preference: f64,
    /// cost::score(mean_factor_default).
    pub score: f32,
}

pub fn route_stats(g: &Graph, r: &Route, p: &Profile) -> RouteStats {
    let user = Weights {
        climb_pressure: 0.0,
        ..p.weights
    };
    let t_user = FactorTable::new(&user);
    let mut mean_user = 0.0;
    let (t, t_default) = (
        FactorTable::new(&p.weights.unit()),
        FactorTable::new(&Weights::default()),
    );
    let mut st = RouteStats {
        distance_m: r.distance_m,
        climb_m: r.climb_m,
        descent_m: r.descent_m,
        surface_m: [0.0; 8],
        grade_m: [0.0; 9],
        sac_m: [0.0; 7],
        official_m: 0.0,
        official_share: 0.0,
        forest_m: 0.0,
        urban_m: [0.0; 3],
        traffic_m: [0.0; 4],
        wide_view_m: 0.0,
        missing_tags_m: 0.0,
        surface_inferred_m: 0.0,
        breakdown: Breakdown::default(),
        mean_factor_default: 0.0,
        preference: 0.0,
        score: 0.0,
    };
    let mut bd = [0.0f64; 8];
    for s in &r.steps {
        let len = step_len(g, s);
        let a = g.edge_attrs(s.edge);
        let dir = s.direction();
        st.surface_m[(a.surface as usize).min(7)] += len;
        let sum: u32 = a.grade.iter().map(|&v| v as u32).sum();
        if sum == 0 {
            st.grade_m[FLAT_BAND] += len;
        } else {
            for (i, &share) in a.grade.iter().enumerate() {
                let band = match dir {
                    Direction::Forward => i,
                    Direction::Backward => GRADE_BANDS - 1 - i,
                };
                st.grade_m[band] += len * share as f64 / sum as f64;
            }
        }
        st.sac_m[(a.sac as usize).min(6)] += len;
        if a.official_category > 0 {
            st.official_m += len;
        }
        st.forest_m += len * a.forest_pct.min(100) as f64 / 100.0;
        st.urban_m[(a.urban as usize).min(2)] += len;
        if let Some(c) = traffic_class(a.highway as u8).checked_sub(1) {
            st.traffic_m[c] += len;
        }
        if g.hot_edge(s.edge).view >= WIDE_VIEW {
            st.wide_view_m += len;
        }
        if a.flags & flags::MISSING_TAGS != 0 {
            st.missing_tags_m += len;
        }
        if a.flags & flags::SURFACE_INFERRED != 0 {
            st.surface_inferred_m += len;
        }
        let f = t.breakdown(g, s.edge, dir);
        for (acc, v) in bd.iter_mut().zip([
            f.slope, f.surface, f.tech, f.official, f.forest, f.urban, f.traffic, f.view,
        ]) {
            *acc += len * v as f64;
        }
        st.mean_factor_default += len * t_default.breakdown(g, s.edge, dir).product();
        mean_user += len * t_user.breakdown(g, s.edge, dir).product();
    }
    let d = r.distance_m;
    if d > 0.0 {
        st.official_share = st.official_m / d;
        st.mean_factor_default /= d;
        let best = Breakdown {
            tech: best_tech_factor(&user, p.max_sac),
            ..term_minima(&user)
        };
        st.preference = (best.product() / (mean_user / d)).min(1.0);
        let m = |i: usize| (bd[i] / d) as f32;
        st.breakdown = Breakdown {
            slope: m(0),
            surface: m(1),
            tech: m(2),
            official: m(3),
            forest: m(4),
            urban: m(5),
            traffic: m(6),
            view: m(7),
        };
    }
    st.score = score(st.mean_factor_default);
    st
}

/// Each term's bar value under `p`: 1 = the best its weights and grade limit allow, measured at
/// unit weight (ADR 0109, 0117).
pub fn term_values(st: &RouteStats, p: &Profile) -> [(&'static str, f64); 8] {
    let unit = p.weights.unit();
    let best = Breakdown {
        tech: best_tech_factor(&unit, p.max_sac),
        ..term_minima(&unit)
    };
    let m = st.breakdown;
    let v = |b: f32, x: f32| {
        if x <= b {
            1.0
        } else {
            (b / x).clamp(0.0, 1.0) as f64
        }
    };
    [
        ("official", v(best.official, m.official)),
        ("surface", v(best.surface, m.surface)),
        ("slope", v(best.slope, m.slope)),
        ("tech", v(best.tech, m.tech)),
        ("forest", v(best.forest, m.forest)),
        ("urban", v(best.urban, m.urban)),
        ("traffic", v(best.traffic, m.traffic)),
        ("view", v(best.view, m.view)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{EdgeAttrs, GraphWriter, Surface};

    #[test]
    fn route_cancellable_stops_when_flagged() {
        let mut w = GraphWriter::new(0);
        let a = w.add_node(
            LatLon {
                lat: 46.0,
                lon: 7.0,
            },
            500.0,
        );
        let b = w.add_node(
            LatLon {
                lat: 46.002,
                lon: 7.0,
            },
            500.0,
        );
        w.add_edge(
            a,
            b,
            EdgeAttrs {
                length_m: 222.0,
                surface: Surface::Gravel,
                sac: 1,
                ..Default::default()
            },
            &[(46.0, 7.0, 500.0), (46.002, 7.0, 500.0)],
        );
        let g = Graph::from_bytes(w.finish()).unwrap();
        let sa = g
            .snap(LatLon {
                lat: 46.0,
                lon: 7.0,
            })
            .unwrap();
        let sb = g
            .snap(LatLon {
                lat: 46.002,
                lon: 7.0,
            })
            .unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(true);
        assert_eq!(
            route_cancellable(
                &g,
                &Profile::default(),
                sa,
                sb,
                &Visited::new(g.edge_count()),
                &cancel
            ),
            Err(Cancelled)
        );
        assert_eq!(
            route_via_cancellable(&g, &Profile::default(), &[sa, sb], &cancel),
            Err(Cancelled)
        );
    }

    /// Ring A–P–M–X (long) and A–Q–X (short), plus with `chord` a direct A–X edge; returns the
    /// graph, snaps at A on A–P and at X on M–X, and edges [ap, pm, mx, aq, qx]. P–M is no snap
    /// edge, so an empty corridor can't reach X over P.
    fn ring(chord: bool) -> (Graph, Snap, Snap, [u32; 5]) {
        let mut w = GraphWriter::new(0);
        let pts = [
            (46.9, 7.4),
            (46.9, 7.402),
            (46.902, 7.4005),
            (46.8995, 7.401),
            (46.902, 7.4015),
        ];
        let n: Vec<u32> = pts
            .iter()
            .map(|&(lat, lon)| w.add_node(LatLon { lat, lon }, 500.0))
            .collect();
        let mut edge = |a: usize, b: usize| {
            let (pa, pb) = (pts[a], pts[b]);
            let len = haversine_m(
                LatLon {
                    lat: pa.0,
                    lon: pa.1,
                },
                LatLon {
                    lat: pb.0,
                    lon: pb.1,
                },
            );
            w.add_edge(
                n[a],
                n[b],
                EdgeAttrs {
                    length_m: len as f32,
                    surface: Surface::Gravel,
                    sac: 1,
                    ..Default::default()
                },
                &[(pa.0, pa.1, 500.0), (pb.0, pb.1, 500.0)],
            )
        };
        let es = [edge(0, 2), edge(2, 4), edge(4, 1), edge(0, 3), edge(3, 1)];
        if chord {
            edge(0, 1);
        }
        let g = Graph::from_bytes(w.finish()).unwrap();
        let snap = |edge, t, (lat, lon): (f64, f64)| Snap {
            edge,
            t,
            pos: LatLon { lat, lon },
            dist_m: 0.0,
        };
        let (a, x) = (snap(es[0], 0.0, pts[0]), snap(es[2], 1.0, pts[1]));
        (g, a, x, es)
    }

    fn edges(r: &Route) -> Vec<u32> {
        r.steps.iter().map(|s| s.edge).collect()
    }

    /// `route_geometry` as the client sends it back: [lon, lat] rounded to 1e-6.
    fn polyline(g: &Graph, r: &Route) -> Vec<[f64; 2]> {
        let r6 = |x: f64| (x * 1e6).round() / 1e6;
        route_geometry(g, r)
            .into_iter()
            .map(|(la, lo, _)| [r6(lo), r6(la)])
            .collect()
    }

    fn within(g: &Graph, a: Snap, x: Snap, allowed: &Visited) -> Option<Route> {
        route_within_cancellable(
            g,
            &Profile::default(),
            a,
            x,
            allowed,
            &AtomicBool::new(false),
        )
        .unwrap()
    }

    fn set(g: &Graph, es: &[u32]) -> Visited {
        let mut v = Visited::new(g.edge_count());
        for &e in es {
            v.insert(e);
        }
        v
    }

    fn members(g: &Graph, v: &Visited) -> Vec<u32> {
        (0..g.edge_count() as u32)
            .filter(|&e| v.contains(e))
            .collect()
    }

    #[test]
    fn route_within_follows_corridor() {
        let (g, a, x, [ap, pm, mx, aq, qx]) = ring(false);
        let none = Visited::new(g.edge_count());
        let plain = route(&g, &Profile::default(), a, x, &none).unwrap();
        assert_eq!(edges(&plain), [aq, qx], "the short side is cheapest");
        assert!(
            within(&g, a, x, &none).is_none(),
            "snap edges alone don't connect"
        );
        let r = within(&g, a, x, &set(&g, &[ap, pm, mx])).unwrap();
        assert_eq!(edges(&r), [ap, pm, mx]);
    }

    #[test]
    fn kept_leg_ignores_other_legs_edges() {
        let (g, a, x, [ap, pm, mx, aq, qx]) = ring(false);
        let none = Visited::new(g.edge_count());
        // A loop A→X over P, back X→A over Q: the legs share A and X.
        let there = within(&g, a, x, &set(&g, &[pm])).unwrap();
        let back = route(&g, &Profile::default(), x, a, &none).unwrap();
        assert_eq!(edges(&back), [qx, aq]);
        let (l0, l1) = (polyline(&g, &there), polyline(&g, &back));
        let c = leg_corridors(&g, &[Some(&l0), Some(&l1)]);
        let c0 = c[0].as_ref().unwrap();
        assert_eq!(members(&g, c0), [ap, pm, mx]);
        assert_eq!(edges(&within(&g, a, x, c0).unwrap()), [ap, pm, mx]);
    }

    #[test]
    fn leg_corridors_matches_route_geometry() {
        let (g, a, x, [_, _, _, aq, qx]) = ring(false);
        let r = route(&g, &Profile::default(), a, x, &Visited::new(g.edge_count())).unwrap();
        assert_eq!(edges(&r), [aq, qx]);
        let line = polyline(&g, &r);
        let c = leg_corridors(&g, &[None, Some(&line)]);
        assert!(c[0].is_none());
        assert_eq!(members(&g, c[1].as_ref().unwrap()), [aq, qx]);
    }

    #[test]
    fn corridor_excludes_chord_between_its_vertices() {
        let (g, a, x, [ap, pm, mx, _, _]) = ring(true);
        let none = Visited::new(g.edge_count());
        let ax = g.edge_count() as u32 - 1;
        let plain = route(&g, &Profile::default(), a, x, &none).unwrap();
        assert_eq!(edges(&plain), [ax], "the chord is cheapest");
        // The kept leg A–P–M–X passes both ends of the chord A–X.
        let kept = within(&g, a, x, &set(&g, &[pm])).unwrap();
        let line = polyline(&g, &kept);
        let c = leg_corridors(&g, &[Some(&line)]);
        let c0 = c[0].as_ref().unwrap();
        assert_eq!(members(&g, c0), [ap, pm, mx]);
        assert_eq!(edges(&within(&g, a, x, c0).unwrap()), [ap, pm, mx]);
    }
}
