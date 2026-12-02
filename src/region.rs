//! Per-request search region for loop generation (Q25 steps 1–2).
//!
//! A request runs hundreds of searches around one start. The region holds the graph within a
//! radius of the start, with local ids and edge costs worked out once (a flat part plus a
//! climb-pressure part, so one region serves every pressure). Per pressure it keeps a
//! shortest-path tree from the start and one into it: the first leg of a loop is read off the
//! first tree, and both trees give later legs a much tighter A* bound (ALT with the start as
//! landmark). Legs come out as `route::route` would route them on the whole graph.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::cost::{climb_discount, edge_cost_split, node_view_factor, FactorTable, Profile};
use crate::geodesy::LocalProjection;
use crate::graph::{Direction, Graph, LatLon};
use crate::route::{assemble, Cancelled, Route, RouteStep, Visited};
use crate::snap::Snap;

/// One directed hop out of a region node: the far node, the edge, and both directions'
/// `(flat, graded)` cost.
#[derive(Clone, Copy)]
struct Hop {
    to: u32,
    edge: u32,
    forward: bool,
    out: (f64, f64),
    back: (f64, f64),
}

/// Distances under one climb pressure.
struct Trees {
    /// Cost from the start snap to each node.
    from: Vec<f64>,
    /// Step that reached the node in `from`, and whether it is the start partial.
    pred: Vec<(RouteStep, bool)>,
    /// Cost from each node to the start snap.
    to: Vec<f64>,
    /// Meters along the `from` and `to` paths, for cost per meter (ADR 0118).
    from_len: Vec<f32>,
    to_len: Vec<f32>,
}

type TreeSlot = Arc<Mutex<Option<Arc<Trees>>>>;

pub(crate) struct Region<'g> {
    g: &'g Graph,
    profile: Profile,
    start: Snap,
    /// Global node id → local id + 1, 0 = outside. Zero-allocated, so only touched pages cost.
    local: Vec<u32>,
    xy: Vec<[f64; 2]>,
    /// Local id → global node id.
    global: Vec<u32>,
    /// Local ids by `CELL_M` grid cell, for the nodes near a point.
    cells: HashMap<(i32, i32), Vec<u32>>,
    first: Vec<u32>,
    hops: Vec<Hop>,
    proj: LocalProjection,
    trees: Mutex<HashMap<u32, TreeSlot>>,
}

#[derive(Default)]
struct Scratch {
    gen: u32,
    stamp: Vec<u32>,
    dist: Vec<f64>,
    pred: Vec<(RouteStep, bool)>,
}

thread_local! {
    static SCRATCH: RefCell<Scratch> = RefCell::new(Scratch::default());
}

/// A via's network distance from the start may miss the wanted spoke length by this share (ADR 0130).
const SPOKE_BAND: f64 = 0.25;

/// Grid cell size of the node index used to place via points.
const CELL_M: f64 = 250.0;

fn cell(q: [f64; 2]) -> (i32, i32) {
    (
        (q[0] / CELL_M).floor() as i32,
        (q[1] / CELL_M).floor() as i32,
    )
}

fn key(x: f64) -> u64 {
    x.max(0.0).to_bits()
}

fn at(c: (f64, f64), discount: f64) -> f64 {
    c.0 + discount * c.1
}

fn step(edge: u32, from_t: f32, to_t: f32) -> RouteStep {
    RouteStep { edge, from_t, to_t }
}

impl<'g> Region<'g> {
    /// Nodes within `radius_m` (straight line) of the start, plus the start edge's ends.
    /// `p` gives the hard filters and weights; its climb pressure is ignored.
    #[cfg(test)]
    pub(crate) fn new(g: &'g Graph, p: &Profile, start: Snap, radius_m: f64) -> Region<'g> {
        Self::new_cancellable(g, p, start, radius_m, &AtomicBool::new(false))
            .expect("uncancellable")
    }

    pub(crate) fn new_cancellable(
        g: &'g Graph,
        p: &Profile,
        start: Snap,
        radius_m: f64,
        cancel: &AtomicBool,
    ) -> Result<Region<'g>, Cancelled> {
        if cancel.load(Ordering::Relaxed) || !g.init_hot(cancel) {
            return Err(Cancelled);
        }
        let mut p0 = p.clone();
        p0.weights.climb_pressure = 0.0;
        let table = FactorTable::new(&p0.weights);
        let proj = LocalProjection::new(start.pos.lat);
        let o = proj.project(start.pos);
        let mut local = vec![0u32; g.node_count()];
        let mut global: Vec<u32> = Vec::new();
        let mut xy = Vec::new();
        let mut add = |v: u32, local: &mut Vec<u32>, global: &mut Vec<u32>| -> u32 {
            if local[v as usize] == 0 {
                global.push(v);
                xy.push(proj.project(g.node(v)));
                local[v as usize] = global.len() as u32;
            }
            local[v as usize] - 1
        };
        add(g.edge_from(start.edge), &mut local, &mut global);
        add(g.edge_to(start.edge), &mut local, &mut global);
        let r2 = radius_m * radius_m;
        let (mut first, mut hops) = (Vec::new(), Vec::new());
        // Breadth-first: nodes get ids in discovery order, so neighbors sit close in memory.
        let mut i = 0;
        while i < global.len() {
            if (i & 4095) == 0 && cancel.load(Ordering::Relaxed) {
                return Err(Cancelled);
            }
            let u = global[i];
            first.push(hops.len() as u32);
            for (e, dir) in g.neighbors(u) {
                let h = g.hot_edge(e);
                let v = if dir == Direction::Forward {
                    h.to
                } else {
                    h.from
                };
                if local[v as usize] == 0 {
                    let q = proj.project(g.node(v));
                    if (q[0] - o[0]).powi(2) + (q[1] - o[1]).powi(2) > r2 {
                        continue;
                    }
                }
                let Some([f, b]) = edge_cost_split(g, e, &p0, &table) else {
                    continue;
                };
                let (out, back) = if dir == Direction::Forward {
                    (f, b)
                } else {
                    (b, f)
                };
                let to = add(v, &mut local, &mut global);
                hops.push(Hop {
                    to,
                    edge: e,
                    forward: dir == Direction::Forward,
                    out,
                    back,
                });
            }
            i += 1;
        }
        first.push(hops.len() as u32);
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, q) in xy.iter().enumerate() {
            cells.entry(cell(*q)).or_default().push(i as u32);
        }
        Ok(Region {
            g,
            profile: p0,
            start,
            local,
            xy,
            global,
            cells,
            first,
            hops,
            proj,
            trees: Mutex::new(HashMap::new()),
        })
    }

    pub(crate) fn node_count(&self) -> usize {
        self.xy.len()
    }

    fn local_of(&self, v: u32) -> Option<u32> {
        self.local[v as usize].checked_sub(1)
    }

    fn hops(&self, u: u32) -> &[Hop] {
        &self.hops[self.first[u as usize] as usize..self.first[u as usize + 1] as usize]
    }

    /// Both directions' cost of a snapped edge; None if it isn't traversable.
    fn edge_costs(&self, e: u32) -> Option<((f64, f64), (f64, f64))> {
        let t = FactorTable::new(&self.profile.weights);
        let [f, b] = edge_cost_split(self.g, e, &self.profile, &t)?;
        Some((f, b))
    }

    /// Local ids of the snapped edge's ends, if both are in the region.
    fn ends(&self, s: &Snap) -> Option<(u32, u32)> {
        Some((
            self.local_of(self.g.edge_from(s.edge))?,
            self.local_of(self.g.edge_to(s.edge))?,
        ))
    }

    #[cfg(test)]
    fn trees(&self, pressure: f32) -> Arc<Trees> {
        self.trees_cancellable(pressure, &AtomicBool::new(false))
            .expect("uncancellable")
    }

    fn trees_cancellable(
        &self,
        pressure: f32,
        cancel: &AtomicBool,
    ) -> Result<Arc<Trees>, Cancelled> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        let slot = self
            .trees
            .lock()
            .expect("trees lock")
            .entry(pressure.to_bits())
            .or_default()
            .clone();
        let mut guard = slot.lock().expect("tree build lock");
        if let Some(tr) = guard.as_ref() {
            return Ok(tr.clone());
        }
        let tr = Arc::new(self.build_trees_cancellable(climb_discount(pressure), cancel)?);
        *guard = Some(tr.clone());
        Ok(tr)
    }

    fn build_trees_cancellable(&self, d: f64, cancel: &AtomicBool) -> Result<Trees, Cancelled> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        let n = self.node_count();
        let s = self.start;
        let (a, b) = self.ends(&s).expect("start edge is in the region");
        let (fwd, bwd) = self.edge_costs(s.edge).expect("start edge is traversable");
        let (fwd, bwd) = (at(fwd, d), at(bwd, d));
        let t = s.t as f64;

        let len = |e: u32| self.g.hot_edge(e).len_cm as f32 / 100.0;
        let s_len = len(s.edge);
        let mut from = vec![f64::INFINITY; n];
        let mut from_len = vec![0f32; n];
        let mut pred = vec![(step(0, 0.0, 0.0), false); n];
        let mut heap = BinaryHeap::new();
        for (v, c, st, l) in [
            (
                b,
                fwd * (1.0 - t),
                step(s.edge, s.t, 1.0),
                s_len * (1.0 - s.t),
            ),
            (a, bwd * t, step(s.edge, s.t, 0.0), s_len * s.t),
        ] {
            if c < from[v as usize] {
                from[v as usize] = c;
                from_len[v as usize] = l;
                pred[v as usize] = (st, true);
                heap.push(Reverse((key(c), v)));
            }
        }
        let mut pops = 0u32;
        while let Some(Reverse((k, u))) = heap.pop() {
            pops = pops.wrapping_add(1);
            if (pops & 4095) == 0 && cancel.load(Ordering::Relaxed) {
                return Err(Cancelled);
            }
            let du = f64::from_bits(k);
            if du > from[u as usize] {
                continue;
            }
            for h in self.hops(u) {
                let c = du + at(h.out, d);
                if c < from[h.to as usize] {
                    from[h.to as usize] = c;
                    from_len[h.to as usize] = from_len[u as usize] + len(h.edge);
                    pred[h.to as usize] = (
                        if h.forward {
                            step(h.edge, 0.0, 1.0)
                        } else {
                            step(h.edge, 1.0, 0.0)
                        },
                        false,
                    );
                    heap.push(Reverse((key(c), h.to)));
                }
            }
        }

        // Into the start: from `a` forward along the start edge to t, from `b` backward.
        let mut to = vec![f64::INFINITY; n];
        let mut to_len = vec![0f32; n];
        for (v, c, l) in [
            (a, fwd * t, s_len * s.t),
            (b, bwd * (1.0 - t), s_len * (1.0 - s.t)),
        ] {
            if c < to[v as usize] {
                to[v as usize] = c;
                to_len[v as usize] = l;
                heap.push(Reverse((key(c), v)));
            }
        }
        let mut pops = 0u32;
        while let Some(Reverse((k, u))) = heap.pop() {
            pops = pops.wrapping_add(1);
            if (pops & 4095) == 0 && cancel.load(Ordering::Relaxed) {
                return Err(Cancelled);
            }
            let du = f64::from_bits(k);
            if du > to[u as usize] {
                continue;
            }
            for h in self.hops(u) {
                let c = du + at(h.back, d);
                if c < to[h.to as usize] {
                    to[h.to as usize] = c;
                    to_len[h.to as usize] = to_len[u as usize] + len(h.edge);
                    heap.push(Reverse((key(c), h.to)));
                }
            }
        }
        Ok(Trees {
            from,
            pred,
            to,
            from_len,
            to_len,
        })
    }

    /// Where to put a via point near `pt` (ADR 0118): the region node within `radius_m` whose
    /// cheapest way out from the start and back costs least per meter under this climb
    /// pressure, so the via sits where the user's preferred terrain leads. Nodes whose path from
    /// the start is about `spoke_m` long win, so the loop length fits sooner (ADR 0130). Peaks and
    /// viewpoints don't pull it (ADR 0128). None when no reachable node is near.
    #[cfg(test)]
    pub(crate) fn via_near(
        &self,
        pressure: f32,
        pt: LatLon,
        radius_m: f64,
        spoke_m: f64,
    ) -> Option<LatLon> {
        self.via_near_cancellable(pressure, pt, radius_m, spoke_m, &AtomicBool::new(false))
            .expect("uncancellable")
    }

    pub(crate) fn via_near_cancellable(
        &self,
        pressure: f32,
        pt: LatLon,
        radius_m: f64,
        spoke_m: f64,
        cancel: &AtomicBool,
    ) -> Result<Option<LatLon>, Cancelled> {
        let tr = self.trees_cancellable(pressure, cancel)?;
        let c = self.proj.project(pt);
        let ratio = |v: usize| {
            let l = (tr.from_len[v] + tr.to_len[v]) as f64;
            (tr.from[v].is_finite() && tr.to[v].is_finite() && l > 0.0)
                .then(|| (tr.from[v] + tr.to[v]) / l)
        };
        let (lo, hi) = (
            cell([c[0] - radius_m, c[1] - radius_m]),
            cell([c[0] + radius_m, c[1] + radius_m]),
        );
        let mut best = None::<(f64, u32)>;
        let mut in_band = None::<(f64, u32)>;
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                for &v in self.cells.get(&(x, y)).into_iter().flatten() {
                    let q = self.xy[v as usize];
                    if (q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2) > radius_m * radius_m {
                        continue;
                    }
                    let Some(r) = ratio(v as usize) else { continue };
                    // ADR 0136: with the view weight up, the via itself leans to a viewpoint.
                    let r = r * node_view_factor(
                        self.g.node_view(self.global[v as usize]),
                        &self.profile.weights,
                    );
                    if best.is_none_or(|b| r < b.0) {
                        best = Some((r, v));
                    }
                    let off = (tr.from_len[v as usize] as f64 - spoke_m).abs();
                    if off <= SPOKE_BAND * spoke_m && in_band.is_none_or(|b| r < b.0) {
                        in_band = Some((r, v));
                    }
                }
            }
        }
        let Some((_, v)) = in_band.or(best) else {
            return Ok(None);
        };
        Ok(Some(self.g.node(self.global[v as usize])))
    }

    /// One leg as `route::route` would route it, or None to leave it to the full graph (an
    /// end outside the region, or no path inside it).
    #[cfg(test)]
    pub(crate) fn leg(
        &self,
        p: &Profile,
        from: Snap,
        end: Snap,
        visited: &Visited,
    ) -> Option<Route> {
        self.leg_cancellable(p, from, end, visited, &AtomicBool::new(false))
            .expect("uncancellable")
    }

    pub(crate) fn leg_cancellable(
        &self,
        p: &Profile,
        from: Snap,
        end: Snap,
        visited: &Visited,
        cancel: &AtomicBool,
    ) -> Result<Option<Route>, Cancelled> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        let Some((sa, sb)) = self.ends(&from) else {
            return Ok(None);
        };
        let Some((ea, eb)) = self.ends(&end) else {
            return Ok(None);
        };
        let d = climb_discount(p.weights.climb_pressure);
        let tr = self.trees_cancellable(p.weights.climb_pressure, cancel)?;
        let Some(s_c) = self.edge_costs(from.edge) else {
            return Ok(None);
        };
        let Some(e_c) = self.edge_costs(end.edge) else {
            return Ok(None);
        };
        let pen = |e: u32| {
            if visited.contains(e) {
                p.repeat
            } else {
                1.0
            }
        };
        let (s_fwd, s_bwd) = (at(s_c.0, d) * pen(from.edge), at(s_c.1, d) * pen(from.edge));
        let (e_fwd, e_bwd) = (at(e_c.0, d) * pen(end.edge), at(e_c.1, d) * pen(end.edge));
        // Exact distances start → end and end → start (no repeat penalty), for the bound.
        let start = self.start;
        let Some(st_c) = self.edge_costs(start.edge) else {
            return Ok(None);
        };
        let direct = |a: &Snap, b: &Snap| {
            (a.edge == b.edge).then(|| {
                let c = if b.t >= a.t { st_c.0 } else { st_c.1 };
                at(c, d) * (b.t - a.t).abs() as f64
            })
        };
        let (ef, eb_) = (at(e_c.0, d), at(e_c.1, d));
        let et = end.t as f64;
        let f_end = (tr.from[ea as usize] + ef * et)
            .min(tr.from[eb as usize] + eb_ * (1.0 - et))
            .min(direct(&start, &end).unwrap_or(f64::INFINITY));
        let t_end = (tr.to[eb as usize] + ef * (1.0 - et))
            .min(tr.to[ea as usize] + eb_ * et)
            .min(direct(&end, &start).unwrap_or(f64::INFINITY));
        if !f_end.is_finite() || !t_end.is_finite() {
            return Ok(None);
        }

        // Best GOAL: (cost, local node the final step leaves from or None, final step).
        let mut best: Option<(f64, Option<u32>, RouteStep)> = None;
        if from.edge == end.edge {
            let c = if end.t >= from.t { s_fwd } else { s_bwd };
            best = Some((
                c * (end.t - from.t).abs() as f64,
                None,
                step(from.edge, from.t, end.t),
            ));
        }
        let goals = [
            (ea, e_fwd * et, step(end.edge, 0.0, end.t)),
            (eb, e_bwd * (1.0 - et), step(end.edge, 1.0, end.t)),
        ];

        // The first leg leaves the start with nothing visited: read it off the tree.
        if from == start && visited.is_empty() {
            for (node, c, st) in goals {
                let total = tr.from[node as usize] + c;
                if best.is_none_or(|(b, _, _)| total < b) {
                    best = Some((total, Some(node), st));
                }
            }
            let Some((cost, node, last)) = best else {
                return Ok(None);
            };
            return Ok(Some(self.unwind(cost, node, last, |v| tr.pred[v as usize])));
        }

        let h_per_m = p.min_cost_per_m() * 0.99;
        let landmark = p.repeat.min(1.0);
        let goal = self.proj.project(end.pos);
        let h = |v: u32| {
            let q = self.xy[v as usize];
            let line = (q[0] - goal[0]).hypot(q[1] - goal[1]) * h_per_m;
            // The start as landmark: d(v, end) ≥ d(start, end) − d(start, v) and
            // ≥ d(v, start) − d(end, start). Penalties only raise costs, so both hold; a repeat
            // penalty below 1 lowers them by at most that factor (ADR 0145).
            line.max((f_end - tr.from[v as usize]) * landmark)
                .max((tr.to[v as usize] - t_end) * landmark)
        };

        SCRATCH.with_borrow_mut(|s| {
            let n = self.node_count();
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
            let relax = |s: &mut Scratch, heap: &mut BinaryHeap<_>, v: u32, c: f64, pr| {
                let i = v as usize;
                if s.stamp[i] != gen || c < s.dist[i] {
                    let hv = h(v);
                    if hv.is_infinite() {
                        // Can't reach the start, so can't reach `end` either.
                        return;
                    }
                    s.stamp[i] = gen;
                    s.dist[i] = c;
                    s.pred[i] = pr;
                    heap.push(Reverse((key(c + hv), key(c), v)));
                }
            };
            let t = from.t as f64;
            relax(
                s,
                &mut heap,
                sb,
                s_fwd * (1.0 - t),
                (step(from.edge, from.t, 1.0), true),
            );
            relax(
                s,
                &mut heap,
                sa,
                s_bwd * t,
                (step(from.edge, from.t, 0.0), true),
            );
            let mut pops = 0u32;
            while let Some(Reverse((f, du, u))) = heap.pop() {
                pops = pops.wrapping_add(1);
                if (pops & 4095) == 0 && cancel.load(Ordering::Relaxed) {
                    return Err(Cancelled);
                }
                if best.is_some_and(|(c, _, _)| f >= key(c)) {
                    break;
                }
                let du = f64::from_bits(du);
                if du > s.dist[u as usize] {
                    continue;
                }
                for (node, c, st) in goals {
                    if u == node && best.is_none_or(|(b, _, _)| du + c < b) {
                        best = Some((du + c, Some(u), st));
                    }
                }
                for hp in self.hops(u) {
                    let c = du + at(hp.out, d) * pen(hp.edge);
                    let st = if hp.forward {
                        step(hp.edge, 0.0, 1.0)
                    } else {
                        step(hp.edge, 1.0, 0.0)
                    };
                    relax(s, &mut heap, hp.to, c, (st, false));
                }
            }
            let Some((cost, node, last)) = best else {
                return Ok(None);
            };
            Ok(Some(self.unwind(cost, node, last, |v| s.pred[v as usize])))
        })
    }

    /// Follows predecessor steps back from `node` to the leg's first step.
    fn unwind(
        &self,
        cost: f64,
        mut node: Option<u32>,
        last: RouteStep,
        pred: impl Fn(u32) -> (RouteStep, bool),
    ) -> Route {
        let g = self.g;
        let mut steps = vec![last];
        while let Some(v) = node {
            let (st, seed) = pred(v);
            steps.push(st);
            node = if seed {
                None
            } else {
                let prev = match st.direction() {
                    Direction::Forward => g.edge_from(st.edge),
                    Direction::Backward => g.edge_to(st.edge),
                };
                self.local_of(prev)
            };
        }
        steps.reverse();
        assemble(g, steps, cost)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{EdgeAttrs, GraphWriter, LatLon, Surface};
    use crate::route::route;

    /// 12×12 grid, 100 m spacing, with mixed surfaces and grades so costs differ by
    /// direction and climb pressure.
    fn graph() -> Graph {
        Graph::from_bytes(writer().finish()).unwrap()
    }

    fn writer() -> GraphWriter {
        let at = |i: usize, j: usize| LatLon {
            lat: 46.0 + j as f64 * 100.0 / 111_195.0,
            lon: 7.0 + i as f64 * 100.0 / (111_195.0 * 46f64.to_radians().cos()),
        };
        let mut w = GraphWriter::new(0);
        let ids: Vec<Vec<u32>> = (0..12)
            .map(|i| (0..12).map(|j| w.add_node(at(i, j), 500.0)).collect())
            .collect();
        let mut k = 0usize;
        let mut link = |w: &mut GraphWriter, a: (usize, usize), b: (usize, usize)| {
            k += 1;
            let mut grade = [0u8; 9];
            grade[k % 9] = 200;
            grade[(k * 7) % 9] += 55;
            let attrs = EdgeAttrs {
                length_m: 100.0,
                surface: [Surface::Gravel, Surface::Asphalt, Surface::Dirt][k % 3],
                sac: 1 + (k % 2) as u8,
                grade,
                forest_pct: (k * 13 % 101) as u8,
                ..Default::default()
            };
            let (p, q) = (at(a.0, a.1), at(b.0, b.1));
            w.add_edge(
                ids[a.0][a.1],
                ids[b.0][b.1],
                attrs,
                &[(p.lat, p.lon, 500.0), (q.lat, q.lon, 500.0)],
            );
        };
        for i in 0..12 {
            for j in 0..12 {
                if i + 1 < 12 {
                    link(&mut w, (i, j), (i + 1, j));
                }
                if j + 1 < 12 {
                    link(&mut w, (i, j), (i, j + 1));
                }
            }
        }
        w
    }

    #[test]
    fn legs_match_the_full_graph_search() {
        let g = graph();
        let pt = |x: f64, y: f64| {
            g.snap(LatLon {
                lat: 46.0 + y / 111_195.0,
                lon: 7.0 + x / (111_195.0 * 46f64.to_radians().cos()),
            })
            .unwrap()
        };
        let start = pt(530.0, 470.0);
        let region = Region::new(&g, &Profile::default(), start, 5000.0);
        let ends = [
            pt(120.0, 900.0),
            pt(1000.0, 1040.0),
            pt(860.0, 130.0),
            start,
        ];
        for pressure in [0.0, 0.4, 0.8] {
            let mut p = Profile::default();
            p.weights.climb_pressure = pressure;
            let mut visited = Visited::new(g.edge_count());
            let mut from = start;
            for &end in &ends {
                let full = route(&g, &p, from, end, &visited).unwrap();
                let local = region.leg(&p, from, end, &visited).unwrap();
                // The full search sums the slope factor in f32.
                assert!((full.cost - local.cost).abs() < 1e-6 * full.cost);
                assert_eq!(full.steps, local.steps);
                for s in &full.steps {
                    visited.insert(s.edge);
                }
                from = end;
            }
        }
    }

    #[test]
    fn vias_prefer_nodes_about_a_spoke_away_from_the_start() {
        // ADR 0130: in a 1 km search circle, the via's tree path from the start is within the band
        // of the wanted spoke length whenever such a node exists.
        let g = graph();
        let ll = |x: f64, y: f64| LatLon {
            lat: 46.0 + y / 111_195.0,
            lon: 7.0 + x / (111_195.0 * 46f64.to_radians().cos()),
        };
        let start = g.snap(ll(0.0, 0.0)).unwrap();
        let region = Region::new(&g, &Profile::default(), start, 5000.0);
        let tr = region.trees(0.0);
        for spoke in [600.0, 1200.0, 1800.0] {
            let v = region
                .via_near(0.0, ll(600.0, 600.0), 1000.0, spoke)
                .unwrap();
            let i = (0..region.node_count())
                .find(|&i| g.node(region.global[i]) == v)
                .unwrap();
            let off = (tr.from_len[i] as f64 - spoke).abs();
            assert!(
                off <= SPOKE_BAND * spoke,
                "spoke {spoke}: off by {off:.0} m"
            );
        }
    }

    #[test]
    fn with_the_view_weight_up_the_via_goes_to_the_viewpoint() {
        use crate::import::ch1903::{lv95_to_wgs84, wgs84_to_lv95};
        use crate::view::{GridBytes, ViewGrid};
        let ll = |x: f64, y: f64| LatLon {
            lat: 46.0 + y / 111_195.0,
            lon: 7.0 + x / (111_195.0 * 46f64.to_radians().cos()),
        };
        // Low view everywhere, best view within 30 m of the node at (800, 800) m.
        let peak = ll(800.0, 800.0);
        let (e0, n0) = wgs84_to_lv95(ll(-500.0, 1700.0).lat, ll(-500.0, 1700.0).lon);
        let (w, h, cell) = (110usize, 110usize, 20.0);
        let v: Vec<u8> = (0..w * h)
            .map(|i| {
                let (e, n) = (
                    e0 + ((i % w) as f64 + 0.5) * cell,
                    n0 - ((i / w) as f64 + 0.5) * cell,
                );
                let (lat, lon) = lv95_to_wgs84(e, n);
                let far = crate::geodesy::haversine_m(LatLon { lat, lon }, peak) > 30.0;
                if far {
                    1
                } else {
                    255
                }
            })
            .collect();
        let pick = |view: f32| {
            let mut wr = writer();
            crate::view::apply_view(
                &mut wr,
                &[&ViewGrid {
                    crs: crate::crs::Crs::Lv95,
                    e0,
                    n0,
                    cell,
                    w,
                    h,
                    v: GridBytes::Owned(v.clone()),
                }],
                |_| None,
            );
            let g = Graph::from_bytes(wr.finish()).unwrap();
            let mut p = Profile::default();
            p.weights.view = view;
            let start = g.snap(ll(0.0, 0.0)).unwrap();
            let region = Region::new(&g, &p, start, 5000.0);
            region.trees(0.0);
            region
                .via_near(0.0, ll(600.0, 600.0), 1000.0, 1600.0)
                .unwrap()
        };
        let near = |a: LatLon| crate::geodesy::haversine_m(a, peak) < 1.0;
        assert!(!near(pick(0.0)), "weight 0 should not know about the view");
        assert!(
            near(pick(4.0)),
            "weight 4 should pull the via to the viewpoint"
        );
    }

    #[test]
    fn region_cancellable_stops_when_flagged() {
        let g = graph();
        let p = Profile::default();
        let start = g
            .snap(LatLon {
                lat: 46.004,
                lon: 7.004,
            })
            .unwrap();
        let end = g
            .snap(LatLon {
                lat: 46.008,
                lon: 7.008,
            })
            .unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(true);
        assert!(Region::new_cancellable(&g, &p, start, 5000.0, &cancel).is_err());

        cancel.store(false, std::sync::atomic::Ordering::Relaxed);
        let region = Region::new_cancellable(&g, &p, start, 5000.0, &cancel).unwrap();
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(region.trees_cancellable(0.0, &cancel).is_err());
        assert!(region
            .leg_cancellable(&p, start, end, &Visited::new(g.edge_count()), &cancel)
            .is_err());
    }
}
