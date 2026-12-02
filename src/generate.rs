//! Loop generation (ADR 0075): triangle and 3-via seeds at fixed headings, each via placed where the
//! user's costs are lowest nearby (ADR 0118; peaks and viewpoints don't pull it, ADR 0128), radius rescaled until
//! the length fits and climb pressure tuned until the climb fits (ADR 0088), then ranked by the
//! user's score and deduplicated.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;

use crate::cost::{traversable, ExclusionMode, Profile};
use crate::geodesy::{haversine_m, LocalProjection};
use crate::graph::{Graph, LatLon};
use crate::region::Region;
use crate::route::{
    drop_backtracks, route_cancellable, route_geometry, route_legs_with_cancellable, route_stats,
    Cancelled, Route, Visited,
};
use crate::snap::{Snap, SNAP_LIMIT_M};

const HEADINGS: usize = 12;
/// Network distance over straight-line distance on trails.
const DETOUR: f64 = 1.3;
const VIA_SNAP_M: f32 = 500.0;
const TOLERANCE: f64 = 0.10;
/// Via points may move this share of the seed radius to reach cheaper terrain (ADR 0121).
const VIA_SEARCH: f64 = 0.5;
/// Weight of a loop's preference (0–1) in its rank, against distance and climb error.
const PREFERENCE_RANK: f64 = 1.0;
/// With hard avoids, a closest loop further off the distance than this is no loop (ADR 0133).
const WALLED_ERR: f64 = 0.5;
const ATTEMPTS: usize = 8;
/// Search region radius over the target distance. A loop of length D stays within D/2 of
/// its start; legs that leave the region fall back to the whole graph.
const REGION_RADIUS: f64 = 0.5;
/// Below this bracket width the climb-pressure bisection stops: the loops barely change.
const MIN_PRESSURE_STEP: f32 = 0.05;
/// Accepted climb error at strictness 0 and 1: "roughly" is ±15 %, "exactly" ±3 % (ADR 0099).
const CLIMB_TOLERANCE: [f64; 2] = [0.15, 0.03];
/// Via-point bearings around the seed heading: a triangle, and a 3-via loop that can cross
/// more hills.
const SHAPES: [&[f64]; 2] = [&[-30.0, 30.0], &[-40.0, 0.0, 40.0]];
/// A→B detour via positions as fractions along a leg (ADR 0014).
const DETOUR_SHAPES: [&[f64]; 4] = [&[0.5], &[0.25], &[0.75], &[0.3, 0.7]];
/// Most stops an A→B route takes; the server enforces it (ADR 0015).
pub const MAX_STOPS: usize = 8;

/// How much climb the generator chases (ADR 0088).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClimbGoal {
    /// Meters of climb to aim for; None = as much as possible.
    pub target_m: Option<f64>,
    /// 0..1: how hard to chase it, both in ranking and as the ceiling of the climb pressure.
    pub strictness: f32,
}

pub struct GenerateRequest {
    pub start: LatLon,
    /// Empty for a loop; else the stops in order, the last one the finish (ADR 0014).
    pub stops: Vec<LatLon>,
    pub distance_m: f64,
    pub climb: Option<ClimbGoal>,
    pub profile: Profile,
    pub count: usize,
}

pub struct GeneratedRoute {
    pub route: Route,
    /// Start, the via points, start: the drag handles.
    pub waypoints: Vec<LatLon>,
    pub distance_met: bool,
    /// The profile it was routed with (the request's plus its climb pressure), so a drag
    /// edit re-routes under the same costs.
    pub profile: Profile,
}

#[derive(Debug, PartialEq)]
pub enum GenerateError {
    StartOffNetwork,
    StartBlocked,
    /// A must-pass area has no trail the start can reach (ADR 0133).
    MustPassUnreachable,
    /// The shortest loop through the must-pass areas is this long, over the distance (ADR 0133).
    MustPassTooFar {
        min_m: f64,
    },
    /// No seed gave a loop, e.g. hard avoids cut the start off.
    NoLoop,
    /// A→B: no trail the start can reach at this stop (1-based).
    StopUnreachable {
        index: usize,
    },
    /// A→B: the shortest route through the stops is this long, over the distance.
    TooShort {
        min_m: f64,
    },
    /// Cooperative cancellation requested before generation finished.
    Cancelled,
}

struct Candidate {
    route: Route,
    /// Snapped points between start and finish; moved onto the route only for the routes kept.
    vias: Vec<Snap>,
    err: f64,
    rank: f64,
    pressure: f32,
}

impl Candidate {
    /// In tolerance first, then by rank.
    fn better_than(&self, o: &Candidate) -> bool {
        ((self.err > TOLERANCE), self.rank) < ((o.err > TOLERANCE), o.rank)
    }
}

pub fn generate(g: &Graph, req: &GenerateRequest) -> Result<Vec<GeneratedRoute>, GenerateError> {
    generate_cancellable(g, req, &AtomicBool::new(false))
}

pub fn generate_cancellable(
    g: &Graph,
    req: &GenerateRequest,
    cancel: &AtomicBool,
) -> Result<Vec<GeneratedRoute>, GenerateError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(GenerateError::Cancelled);
    }
    let p = &req.profile;
    let ok = |e: u32| traversable(g, e, p);
    let start = match g.snap_start(req.start, SNAP_LIMIT_M, p.access(), ok) {
        Some(s) => s,
        None if g.snap(req.start).is_some() => return Err(GenerateError::StartBlocked),
        None => return Err(GenerateError::StartOffNetwork),
    };
    if !req.stops.is_empty() {
        return generate_path(g, req, start, cancel);
    }
    let target = req.distance_m;
    let region = Region::new_cancellable(g, p, start, REGION_RADIUS * target, cancel)
        .map_err(|_| GenerateError::Cancelled)?;
    let musts = must_passes(g, p, start)?;
    let musts = if musts.is_empty() {
        musts
    } else {
        order_musts(g, &region, p, start, &musts, cancel)
            .map_err(|_| GenerateError::Cancelled)?
            .ok_or(GenerateError::MustPassUnreachable)?
    };
    let stem = Some(start.pos);
    if !musts.is_empty() {
        let shortest = route_seq(
            g,
            &region,
            p,
            &loop_seq(start, &musts, &[]),
            &musts,
            stem,
            cancel,
        )
        .map_err(|_| GenerateError::Cancelled)?
        .ok_or(GenerateError::MustPassUnreachable)?;
        if shortest.distance_m > target * (1.0 + TOLERANCE) {
            return Err(GenerateError::MustPassTooFar {
                min_m: shortest.distance_m,
            });
        }
        // ADR 0146: when the must-pass points alone fill the distance, they are the vias.
        if shortest.distance_m >= target * (1.0 - TOLERANCE) {
            return Ok(vec![GeneratedRoute {
                distance_met: true,
                waypoints: std::iter::once(req.start)
                    .chain(musts.iter().map(|m| on_route(g, &shortest, m.pos)))
                    .chain(std::iter::once(req.start))
                    .collect(),
                route: shortest,
                profile: p.clone(),
            }]);
        }
    }

    let proj = LocalProjection::new(start.pos.lat);
    let o = proj.project(start.pos);
    let cands: Vec<Candidate> = (0..HEADINGS * SHAPES.len())
        .into_par_iter()
        .map(|i| -> Result<Option<Candidate>, Cancelled> {
            if cancel.load(Ordering::Relaxed) {
                return Err(Cancelled);
            }
            let heading = (i % HEADINGS) as f64 * 360.0 / HEADINGS as f64;
            let bearings = SHAPES[i / HEADINGS];
            // Perimeter of the seed polygon in units of r: two spokes plus the chords between vias.
            let perimeter = 2.0
                + bearings
                    .windows(2)
                    .map(|w| 2.0 * ((w[1] - w[0]).to_radians() / 2.0).sin())
                    .sum::<f64>();
            let ideal = |r: f64| {
                bearings
                    .iter()
                    .map(|d| {
                        let b = (heading + d).to_radians();
                        proj.unproject([o[0] + r * b.sin(), o[1] + r * b.cos()])
                    })
                    .collect()
            };
            let assemble =
                |p: &Profile, vias: &[Snap]| -> Result<Option<(Vec<Snap>, Route)>, Cancelled> {
                    let seq = loop_seq(start, &musts, vias);
                    let Some(route) = route_seq(g, &region, p, &seq, &musts, stem, cancel)? else {
                        return Ok(None);
                    };
                    Ok(Some((seq[1..seq.len() - 1].to_vec(), route)))
                };
            seed(
                g,
                &region,
                req,
                start,
                ideal,
                target / (perimeter * DETOUR),
                assemble,
                cancel,
            )
        })
        .collect::<Result<Vec<Option<Candidate>>, Cancelled>>()
        .map_err(|_| GenerateError::Cancelled)?
        .into_iter()
        .flatten()
        .collect();
    if cancel.load(Ordering::Relaxed) {
        return Err(GenerateError::Cancelled);
    }
    if cands.is_empty() {
        return Err(GenerateError::NoLoop);
    }
    Ok(pick(g, cands, req, p)?
        .into_iter()
        .map(|c| finish(g, req, c, req.start))
        .collect())
}

/// A→B (ADR 0014): start → stops in order, must-pass areas at their cheapest insertion, with
/// detours on the longest legs when the direct route is short of the distance.
fn generate_path(
    g: &Graph,
    req: &GenerateRequest,
    start: Snap,
    cancel: &AtomicBool,
) -> Result<Vec<GeneratedRoute>, GenerateError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(GenerateError::Cancelled);
    }
    let p = &req.profile;
    let home = g.edge_component(start.edge, p.access());
    let mut fixed = vec![start];
    for (i, &s) in req.stops.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(GenerateError::Cancelled);
        }
        fixed.push(
            g.snap_filtered(s, SNAP_LIMIT_M, |e| {
                g.edge_component(e, p.access()) == home && traversable(g, e, p)
            })
            .ok_or(GenerateError::StopUnreachable { index: i + 1 })?,
        );
    }
    let seq = insert_between(&fixed, &must_passes(g, p, start)?);
    let inner = &seq[1..seq.len() - 1];
    let target = req.distance_m;
    // A point on a path of length D from A to B lies within (D + |AB|) / 2 of A.
    let reach = seq
        .iter()
        .map(|s| haversine_m(start.pos, s.pos))
        .fold(0.0, f64::max);
    let region = Region::new_cancellable(g, p, start, (target + reach) / 2.0, cancel)
        .map_err(|_| GenerateError::Cancelled)?;
    let Some(direct) = route_seq(g, &region, p, &seq, inner, None, cancel)
        .map_err(|_| GenerateError::Cancelled)?
    else {
        // Legs fail alone exactly when the whole fails: name the first unreachable point.
        let mut bad = None;
        for (i, w) in seq.windows(2).enumerate() {
            if route_seq(g, &region, p, w, &[], None, cancel)
                .map_err(|_| GenerateError::Cancelled)?
                .is_none()
            {
                bad = Some(i);
                break;
            }
        }
        let end = bad.map_or(seq[seq.len() - 1], |i| seq[i + 1]);
        return Err(match fixed[1..].iter().position(|s| *s == end) {
            Some(i) => GenerateError::StopUnreachable { index: i + 1 },
            None => GenerateError::MustPassUnreachable,
        });
    };
    if direct.distance_m > target * (1.0 + TOLERANCE) {
        return Err(GenerateError::TooShort {
            min_m: direct.distance_m,
        });
    }
    let finish_at = req.stops[req.stops.len() - 1];
    if direct.distance_m >= target * (1.0 - TOLERANCE) {
        let c = Candidate {
            vias: inner.to_vec(),
            route: direct,
            err: 0.0,
            rank: 0.0,
            pressure: 0.0,
        };
        return Ok(vec![GeneratedRoute {
            distance_met: true,
            ..finish(g, req, c, finish_at)
        }]);
    }

    let extra = target - direct.distance_m;
    let proj = LocalProjection::new(start.pos.lat);
    let xy: Vec<[f64; 2]> = seq.iter().map(|s| proj.project(s.pos)).collect();
    let leg_len = |i: usize| (xy[i + 1][0] - xy[i][0]).hypot(xy[i + 1][1] - xy[i][1]);
    let mut legs: Vec<usize> = (0..seq.len() - 1).collect();
    legs.sort_by(|&a, &b| leg_len(b).total_cmp(&leg_len(a)));
    // shortcut: detours only on the 3 longest legs, spread them over more legs if long stop lists look lopsided.
    legs.truncate(3);
    let per_leg = 2 * DETOUR_SHAPES.len();
    let mut cands: Vec<Candidate> = (0..legs.len() * per_leg)
        .into_par_iter()
        .map(|k| -> Result<Option<Candidate>, Cancelled> {
            if cancel.load(Ordering::Relaxed) {
                return Err(Cancelled);
            }
            let leg = legs[k / per_leg];
            let side = if k % per_leg < DETOUR_SHAPES.len() {
                1.0
            } else {
                -1.0
            };
            let shape = DETOUR_SHAPES[k % DETOUR_SHAPES.len()];
            let (a, b) = (xy[leg], xy[leg + 1]);
            let l = leg_len(leg);
            // A finish on the start has no leg direction: any normal will do.
            let n = if l >= 1.0 {
                [(a[1] - b[1]) / l, (b[0] - a[0]) / l]
            } else {
                [1.0, 0.0]
            };
            let l = l.max(1.0);
            // The isosceles detour a → via → b that adds `extra` on trails.
            let r0 = (((l + extra / DETOUR) / 2.0).powi(2) - (l / 2.0).powi(2)).sqrt();
            let ideal = |r: f64| {
                shape
                    .iter()
                    .map(|t| {
                        proj.unproject([
                            a[0] + t * (b[0] - a[0]) + side * r * n[0],
                            a[1] + t * (b[1] - a[1]) + side * r * n[1],
                        ])
                    })
                    .collect()
            };
            let assemble =
                |p: &Profile, vias: &[Snap]| -> Result<Option<(Vec<Snap>, Route)>, Cancelled> {
                    let mut s = seq.clone();
                    s.splice(leg + 1..leg + 1, vias.iter().copied());
                    let Some(route) = route_seq(g, &region, p, &s, inner, None, cancel)? else {
                        return Ok(None);
                    };
                    Ok(Some((s[1..s.len() - 1].to_vec(), route)))
                };
            // shortcut: seed's via_near measures its spoke band from the start, not the leg, so it
            // only roughly biases detour vias; search leg-relative if detours look poor.
            seed(g, &region, req, start, ideal, r0, assemble, cancel)
        })
        .collect::<Result<Vec<Option<Candidate>>, Cancelled>>()
        .map_err(|_| GenerateError::Cancelled)?
        .into_iter()
        .flatten()
        .collect();
    if cancel.load(Ordering::Relaxed) {
        return Err(GenerateError::Cancelled);
    }
    // The direct route as a fallback: when no detour works, ADR 0123 returns it as the closest.
    let (err, _, rank) = judge(g, req, p, &direct);
    cands.push(Candidate {
        vias: inner.to_vec(),
        route: direct,
        err,
        rank,
        pressure: 0.0,
    });
    Ok(pick(g, cands, req, p)?
        .into_iter()
        .map(|c| finish(g, req, c, finish_at))
        .collect())
}

/// Sorted by fit and rank, cut to the distance tolerance (ADR 0123), deduplicated by overlap.
fn pick(
    g: &Graph,
    mut cands: Vec<Candidate>,
    req: &GenerateRequest,
    p: &Profile,
) -> Result<Vec<Candidate>, GenerateError> {
    cands.sort_by(|a, b| {
        (a.err > TOLERANCE)
            .cmp(&(b.err > TOLERANCE))
            .then(a.rank.total_cmp(&b.rank))
    });
    // ADR 0123: only loops within the distance tolerance; when none fits, the single closest.
    if cands.iter().any(|c| c.err <= TOLERANCE) {
        cands.retain(|c| c.err <= TOLERANCE);
    } else if let Some(i) = (0..cands.len()).min_by(|&a, &b| cands[a].err.total_cmp(&cands[b].err))
    {
        // ADR 0133: hard avoids that leave only a stub of the distance count as no loop.
        let walled = p.exclude.iter().any(|x| x.mode == ExclusionMode::Block);
        if walled && cands[i].err > WALLED_ERR {
            return Err(GenerateError::NoLoop);
        }
        cands = vec![cands.swap_remove(i)];
    }

    let mut kept: Vec<(Candidate, HashMap<u32, f64>)> = Vec::new();
    for c in cands {
        if kept.len() >= req.count {
            break;
        }
        let cov = coverage(g, &c.route);
        let distinct = kept.iter().all(|(k, kc)| {
            let shared: f64 = cov
                .iter()
                .filter_map(|(e, a)| kc.get(e).map(|b| a.min(*b)))
                .sum();
            shared / c.route.distance_m.min(k.route.distance_m).max(1.0) <= p.max_overlap
        });
        if distinct {
            kept.push((c, cov));
        }
    }
    Ok(kept.into_iter().map(|(c, _)| c).collect())
}

/// A kept candidate as a route with its drag handles: start, the vias on the route, `end`.
fn finish(g: &Graph, req: &GenerateRequest, c: Candidate, end: LatLon) -> GeneratedRoute {
    let target = req.distance_m;
    GeneratedRoute {
        distance_met: (c.route.distance_m - target).abs() / target <= TOLERANCE,
        waypoints: std::iter::once(req.start)
            .chain(c.vias.iter().map(|v| on_route(g, &c.route, v.pos)))
            .chain(std::iter::once(end))
            .collect(),
        profile: with_pressure(&req.profile, c.pressure),
        route: c.route,
    }
}

fn with_pressure(p: &Profile, pressure: f32) -> Profile {
    let mut p = p.clone();
    p.weights.climb_pressure = pressure;
    p
}

/// One seed: the best route over a few radius and climb-pressure corrections. `ideal(r)` gives
/// the via positions at scale `r` (from `r0`); `assemble` routes the snapped free vias and
/// returns every point between start and finish with the route.
#[allow(clippy::too_many_arguments)]
fn seed(
    g: &Graph,
    region: &Region,
    req: &GenerateRequest,
    start: Snap,
    ideal: impl Fn(f64) -> Vec<LatLon>,
    r0: f64,
    assemble: impl Fn(&Profile, &[Snap]) -> Result<Option<(Vec<Snap>, Route)>, Cancelled>,
    cancel: &AtomicBool,
) -> Result<Option<Candidate>, Cancelled> {
    let target = req.distance_m;
    let sac = req.profile.access();
    let home = g.edge_component(start.edge, sac);
    let mut r = r0;
    // Climb pressure is bisected inside [lo, hi] like the radius is rescaled (ADR 0088).
    let goal = req.climb.filter(|c| c.strictness > 0.0);
    let (mut lo, mut hi) = (0.0f32, goal.map_or(0.0, |c| c.strictness));
    let mut pressure = goal.map_or(0.0, |c| c.strictness * 0.5);
    let mut best: Option<Candidate> = None;
    for _ in 0..ATTEMPTS {
        if cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        let pp = with_pressure(&req.profile, pressure);
        let p = &pp;
        let mut vias: Option<Vec<Snap>> = Some(Vec::new());
        for pt_ideal in ideal(r) {
            // ADR 0118, 0128: the via goes where the user's costs are low; peaks don't pull it.
            let pt = region
                .via_near_cancellable(pressure, pt_ideal, r * VIA_SEARCH, r * DETOUR, cancel)?
                .unwrap_or(pt_ideal);
            let Some(snapped) = g.snap_filtered(pt, VIA_SNAP_M, |e| {
                g.edge_component(e, sac) == home && traversable(g, e, p)
            }) else {
                vias = None;
                break;
            };
            if let Some(v) = vias.as_mut() {
                v.push(snapped);
            }
        }
        let Some(vias) = vias else {
            // Off the network (lake, graph edge, tiny village): pull the triangle in.
            r *= 0.7;
            continue;
        };
        let Some((vias, route)) = assemble(p, &vias)? else {
            r *= 0.7;
            continue;
        };
        if route.distance_m < 1.0 {
            r *= 1.5;
            continue;
        }
        let (err, climb_err, rank) = judge(g, req, p, &route);
        // ADR 0132: "as much as possible" walks the bracket like an unreachable target. Climb isn't
        // monotonic in pressure, so the best-ranked attempt (most climb per km) is kept.
        let climb_err = climb_err.or(goal.map(|_| f64::NEG_INFINITY));
        let scale = (target / route.distance_m).clamp(0.5, 2.0);
        let c = Candidate {
            vias,
            route,
            err,
            rank,
            pressure,
        };
        if best.as_ref().is_none_or(|b| c.better_than(b)) {
            best = Some(c);
        }
        let tol = req.climb.map_or(CLIMB_TOLERANCE[0], |c| {
            let s = c.strictness.clamp(0.0, 1.0) as f64;
            CLIMB_TOLERANCE[0] + (CLIMB_TOLERANCE[1] - CLIMB_TOLERANCE[0]) * s
        });
        let climb_ok = climb_err.is_none_or(|e| e.abs() <= tol);
        if err <= TOLERANCE && climb_ok {
            break;
        }
        // Climb is settled when it fits, or no pressure in the bracket can change it.
        let mut climb_settled = climb_ok;
        if let Some(e) = climb_err.filter(|_| goal.is_some()) {
            if e < -tol {
                lo = pressure;
                pressure = (lo + hi) / 2.0;
            } else if e > tol {
                hi = pressure;
                pressure = (lo + hi) / 2.0;
            }
            climb_settled |= hi - lo < MIN_PRESSURE_STEP;
        }
        if err <= TOLERANCE && climb_settled {
            break;
        }
        r *= scale;
    }
    Ok(best)
}

/// Must-pass areas snapped onto a reachable trail inside them (ADR 0133). Reachability past hard
/// avoids is checked by the caller.
fn must_passes(g: &Graph, p: &Profile, start: Snap) -> Result<Vec<Snap>, GenerateError> {
    let home = g.edge_component(start.edge, p.access());
    p.exclude
        .iter()
        .filter(|x| x.mode == ExclusionMode::Must)
        .map(|x| {
            let c = LatLon {
                lat: x.lat,
                lon: x.lon,
            };
            g.snap_filtered(c, x.radius_m, |e| {
                g.edge_component(e, p.access()) == home && traversable(g, e, p)
            })
            .ok_or(GenerateError::MustPassUnreachable)
        })
        .collect()
}

/// The must-pass points in the order of the cheapest loop start → all of them → start (ADR 0146):
/// exact Held-Karp over the leg costs, at most `MAX_MUST` points. None if a leg is unreachable.
fn order_musts(
    g: &Graph,
    region: &Region,
    p: &Profile,
    start: Snap,
    musts: &[Snap],
    cancel: &AtomicBool,
) -> Result<Option<Vec<Snap>>, Cancelled> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Cancelled);
    }
    let pts: Vec<Snap> = std::iter::once(start)
        .chain(musts.iter().copied())
        .collect();
    let empty = Visited::new(g.edge_count());
    let leg = |a: Snap, b: Snap| -> Result<Option<f64>, Cancelled> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        let r = match region.leg_cancellable(p, a, b, &empty, cancel)? {
            Some(r) => Some(r),
            None => route_cancellable(g, p, a, b, &empty, cancel)?,
        };
        Ok(r.map(|r| r.cost))
    };
    let n = musts.len();
    let mut c = vec![vec![0.0; n + 1]; n + 1];
    for i in 0..=n {
        for j in 0..=n {
            if i != j {
                let Some(cost) = leg(pts[i], pts[j])? else {
                    return Ok(None);
                };
                c[i][j] = cost;
            }
        }
    }
    // best[mask][j]: cheapest path from the start through the musts in `mask`, ending at must j.
    let full = (1usize << n) - 1;
    let mut best = vec![vec![(f64::INFINITY, usize::MAX); n]; full + 1];
    for j in 0..n {
        best[1 << j][j] = (c[0][j + 1], usize::MAX);
    }
    for mask in 1..=full {
        for j in 0..n {
            let (cost, _) = best[mask][j];
            if mask & (1 << j) == 0 || !cost.is_finite() {
                continue;
            }
            for k in 0..n {
                if mask & (1 << k) == 0 {
                    let next = cost + c[j + 1][k + 1];
                    let m = mask | (1 << k);
                    if next < best[m][k].0 {
                        best[m][k] = (next, j);
                    }
                }
            }
        }
    }
    let Some(mut j) = (0..n).min_by(|&a, &b| {
        (best[full][a].0 + c[a + 1][0]).total_cmp(&(best[full][b].0 + c[b + 1][0]))
    }) else {
        return Ok(None);
    };
    let mut mask = full;
    let mut order = Vec::with_capacity(n);
    while j != usize::MAX {
        order.push(musts[j]);
        let prev = best[mask][j].1;
        mask &= !(1 << j);
        j = prev;
    }
    order.reverse();
    Ok(Some(order))
}

/// Start → vias → start; with must-pass points the vias go where each adds the least detour.
fn loop_seq(start: Snap, musts: &[Snap], vias: &[Snap]) -> Vec<Snap> {
    // Without must-pass points the seed's own (clockwise) order stands: loop direction matters.
    if musts.is_empty() {
        return std::iter::once(start)
            .chain(vias.iter().copied())
            .chain(std::iter::once(start))
            .collect();
    }
    let fixed: Vec<Snap> = std::iter::once(start)
        .chain(musts.iter().copied())
        .chain(std::iter::once(start))
        .collect();
    insert_between(&fixed, vias)
}

/// Each of `extra` inserted between consecutive `fixed` points where it adds the least
/// straight-line detour; the ends stay.
fn insert_between(fixed: &[Snap], extra: &[Snap]) -> Vec<Snap> {
    let mut out = fixed.to_vec();
    for &v in extra {
        let d = |i: usize| {
            haversine_m(out[i].pos, v.pos) + haversine_m(v.pos, out[i + 1].pos)
                - haversine_m(out[i].pos, out[i + 1].pos)
        };
        let i = (0..out.len() - 1)
            .min_by(|&a, &b| d(a).total_cmp(&d(b)))
            .unwrap_or(0);
        out.insert(i + 1, v);
    }
    out
}

/// The route through `snaps`, with out-and-back spurs at dead-end vias cut. Edges near
/// `stem_from` (a loop's start) may repeat freely; without it every edge counts as visited.
fn route_seq(
    g: &Graph,
    region: &Region,
    p: &Profile,
    snaps: &[Snap],
    fixed: &[Snap],
    stem_from: Option<LatLon>,
    cancel: &AtomicBool,
) -> Result<Option<Route>, Cancelled> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Cancelled);
    }
    let mark = |e: u32| {
        stem_from.is_none_or(|s| {
            haversine_m(g.node(g.edge_from(e)), s) > p.stem_m
                || haversine_m(g.node(g.edge_to(e)), s) > p.stem_m
        })
    };
    let mut visited = Visited::new(g.edge_count());
    let leg = |a, b, v: &Visited| -> Result<Option<Route>, Cancelled> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        match region.leg_cancellable(p, a, b, v, cancel)? {
            Some(r) => Ok(Some(r)),
            None => route_cancellable(g, p, a, b, v, cancel),
        }
    };
    // ADR 0146: the way straight back from a fixed point (a summit, a stop) is free of the repeat
    // penalty, and its out-and-back is not cut.
    let hold = |i: usize| i < snaps.len() - 1 && fixed.contains(&snaps[i]);
    let Some(route) = route_legs_with_cancellable(g, snaps, &mut visited, mark, leg, hold, cancel)?
    else {
        return Ok(None);
    };
    // A via point on a dead end would leave an out-and-back spur; cut it. Where the
    // network allows only out-and-backs (trimming removes most of it), keep the original.
    let trimmed = drop_backtracks(g, route.clone(), fixed);
    Ok(Some(if trimmed.distance_m >= 0.5 * route.distance_m {
        trimmed
    } else {
        route
    }))
}

/// Distance error, signed climb error (None without a target) and rank of a loop: distance and
/// climb error minus how close every meter is to the best the user's weights allow (ADR 0118).
fn judge(g: &Graph, req: &GenerateRequest, p: &Profile, route: &Route) -> (f64, Option<f64>, f64) {
    let target = req.distance_m;
    let err = (route.distance_m - target).abs() / target;
    // Signed climb error for a target; for "as much as possible", climb per 100 m/km of the target.
    let (climb_term, climb_err) = match req.climb {
        Some(ClimbGoal {
            target_m: Some(c),
            strictness,
        }) if c > 0.0 => {
            let e = (route.climb_m - c) / c;
            ((0.25 + 4.0 * strictness as f64) * e.abs(), Some(e))
        }
        Some(ClimbGoal {
            target_m: None,
            strictness,
        }) => (
            // Total climb over the asked distance, not per km of this loop: a shorter loop
            // shouldn't win on rate while climbing less (ADR 0132).
            -(0.25 + 4.0 * strictness as f64) * route.climb_m / target / 0.1,
            None,
        ),
        _ => (0.0, None),
    };
    // 0.1 of preference counts like a 10 % distance error. The displayed bars are too flat for
    // this: at unit weight a loop's forest share moves its bar by only a few points.
    let preference = route_stats(g, route, p).preference;
    (
        err,
        climb_err,
        err + climb_term - PREFERENCE_RANK * preference,
    )
}

/// The route vertex nearest `p`: a via point cut off with its spur moves back onto the loop.
fn on_route(g: &Graph, r: &Route, p: LatLon) -> LatLon {
    route_geometry(g, r)
        .into_iter()
        .map(|(lat, lon, _)| LatLon { lat, lon })
        .min_by(|a, b| haversine_m(*a, p).total_cmp(&haversine_m(*b, p)))
        .unwrap_or(p)
}

/// Edge id → meters of it the route covers.
fn coverage(g: &Graph, r: &Route) -> HashMap<u32, f64> {
    let mut m = HashMap::new();
    for s in &r.steps {
        *m.entry(s.edge).or_insert(0.0) += s.fraction() * g.edge_len_m(s.edge);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(lat: f64, lon: f64) -> Snap {
        Snap {
            edge: 0,
            t: 0.0,
            pos: LatLon { lat, lon },
            dist_m: 0.0,
        }
    }

    #[test]
    fn without_must_passes_the_seed_via_order_stays() {
        let start = snap(46.0, 7.0);
        let vias = [snap(46.01, 7.0), snap(46.0, 7.01)];
        assert_eq!(loop_seq(start, &[], &vias)[1..3], vias);
    }

    #[test]
    fn generate_cancellable_returns_cancelled_when_flagged() {
        use crate::graph::{EdgeAttrs, GraphWriter, Surface};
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
                lat: 46.005,
                lon: 7.0,
            },
            500.0,
        );
        w.add_edge(
            a,
            b,
            EdgeAttrs {
                length_m: 550.0,
                surface: Surface::Gravel,
                sac: 1,
                ..Default::default()
            },
            &[(46.0, 7.0, 500.0), (46.005, 7.0, 500.0)],
        );
        let g = Graph::from_bytes(w.finish()).unwrap();
        let req = GenerateRequest {
            start: LatLon {
                lat: 46.0,
                lon: 7.0,
            },
            stops: vec![],
            distance_m: 1000.0,
            climb: None,
            profile: Profile::default(),
            count: 3,
        };
        let cancel = std::sync::atomic::AtomicBool::new(true);
        assert_eq!(
            generate_cancellable(&g, &req, &cancel).err(),
            Some(GenerateError::Cancelled)
        );
    }
}
