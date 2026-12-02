//! axum application: API routes and the static client.
//!
//! `/api/*` is the JSON API. Every other path serves the built client from
//! `static_dir`, falling back to `index.html` so client-side deep links work.
//! Same origin as the client: no auth, no CORS.
//!
//! | Endpoint | Body / query | Returns |
//! |---|---|---|
//! | `POST /api/generate` | `{start, stops?, distance_m, climb?: {target_m: number \| null, strictness: 0–1}, profile, count}` | `{routes}` |
//! | `POST /api/route` | `{waypoints (2–20), profile, keep?}` | `{route}` |
//! | `GET /api/health` | | `{status, graph_date, …}` |
//! | `GET /api/coverage` | | GeoJSON: merged `routing` and `transit` areas |
//! | `GET /api/tiles/{layer}/{z}/{x}/{y}` | | 256 px PNG of `view`, `town` or `roads`; 204 without data |
//! | `POST /api/travel` | `{origins: [{lat, lon, minutes}]}` (1–8, 10–240 min) | stations reached per origin (ADR 0002, 0005); 503 without `transit.bin` |
//! | `GET /api/webcams` | `?bbox=north,east,south,west` | Windy webcams as GeoJSON, cached 5 min (ADR 0138); 503 without `WINDY_API_KEY` |
//! | `GET /`, `GET /api/og.jpg` | share-link query | page with link previews, preview image (ADR 0006) |
//!
//! `profile` is one explicit shape, never a server-side preset: `weights` (exponents,
//! `cost::MAX_WEIGHT` = 100 either way, see `cost::Weights`), `max_sac`, `exclude`
//! areas (`penalize`, `block`, `prefer`, `must`; ADR 0126, 0133), the penalties
//! `repeat`, `avoid_factor`, `prefer_factor`, `stem_m`, `max_overlap` (ADR 0145) and
//! `tlm_only` (ADR 0007). Anything out of range is a `422`. `stops` (at most 8)
//! makes an A→B route (ADR 0014). `route` carries per-coordinate `cost_per_m`,
//! `in_tlm` and `surface` for the client's colorings, `terms` for hover (ADR 0097),
//! and the `climb_pressure` it was built with, which the client sends back when
//! re-routing an edit. `/api/route` never applies the repeat penalty and re-routes
//! only the legs whose `keep` entry is `null` (ADR 0030). No response cache:
//! generation is deterministic for one graph, so share links reproduce a loop
//! until the graph is rebuilt (ADR 0127).

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, Query, RawQuery, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tower_http::compression::CompressionLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::cost::{climb_match, traversable, ExclusionMode, Profile, ProfileError};
use crate::generate::{generate_cancellable, ClimbGoal, GenerateError, GenerateRequest, MAX_STOPS};
use crate::graph::{Bbox, Graph, LatLon};
use crate::route::{
    leg_corridors, route_cancellable, route_cost_per_m, route_geometry, route_in_tlm,
    route_legs_with_cancellable, route_stats, route_surface, route_term_steps,
    route_within_cancellable, term_values, Route, RouteStats, Visited,
};
use crate::snap::{Snap, SNAP_LIMIT_M};
use crate::transit::{MAX_BUDGET_MIN, MAX_ORIGINS, MIN_BUDGET_MIN};
use crate::view::ViewGrid;
use crate::webcams::{WebcamError, Webcams};
use crate::world::{Country, World, WorldError};

/// Runtime configuration for [`app`].
#[derive(Clone)]
pub struct ServerConfig {
    /// Directory holding the built client (`web/dist`).
    pub static_dir: PathBuf,
    /// Continuous cell world (ADR 0023); an empty world runs the server without routing.
    pub world: Arc<World>,
    /// Windy Webcams API key (ADR 0138); `None` answers `/api/webcams` with 503.
    pub windy_key: Option<String>,
}

type Shared = Arc<World>;

fn no_graph(world: &World) -> Result<(), ApiError> {
    match world.countries.is_empty() {
        true => Err(api_err(StatusCode::SERVICE_UNAVAILABLE, "no graph loaded")),
        false => Ok(()),
    }
}
type ApiError = (StatusCode, Json<Value>);

fn api_err(status: StatusCode, msg: &str) -> ApiError {
    (status, Json(json!({ "error": msg })))
}

fn unprocessable(msg: &str) -> ApiError {
    api_err(StatusCode::UNPROCESSABLE_ENTITY, msg)
}

/// UTC `YYYY-MM-DD` of Unix seconds (Hinnant's civil-from-days).
fn utc_date(secs: i64) -> String {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

async fn health(State(world): State<Shared>) -> Json<Value> {
    let bbox = world.countries.iter().map(|c| c.bbox).reduce(|a, b| Bbox {
        min_lat: a.min_lat.min(b.min_lat),
        min_lon: a.min_lon.min(b.min_lon),
        max_lat: a.max_lat.max(b.max_lat),
        max_lon: a.max_lon.max(b.max_lon),
    });
    Json(json!({
        "status": "ok",
        "graph_date": world.countries.iter().map(|c| c.osm_date).max().map(utc_date),
        "bbox": bbox,
        "view": world.countries.iter().any(|c| c.view.is_some()),
        "countries": world.countries.iter().map(|c| json!({
            "code": c.code,
            "bbox": c.bbox,
            "osm_date": utc_date(c.osm_date),
            "view": c.view.is_some(),
        })).collect::<Vec<_>>(),
    }))
}

/// Two merged areas as GeoJSON: `routing` (every country with data) and `transit` (those with a
/// timetable). Merging leaves no borders between countries; holes are uncovered enclaves. The
/// client dims what lies outside `routing` and offers travel times only inside `transit`.
async fn coverage(State(world): State<Shared>) -> Json<Value> {
    use geo::orient::{Direction, Orient};
    let ring = |r: &geo::LineString<f64>| r.coords().map(|c| [c.x, c.y]).collect::<Vec<_>>();
    let area = |kind: &str, keep: &dyn Fn(&crate::world::Country) -> bool| {
        // `unary_union` drops holes wound like their exterior; Natural Earth's winding varies.
        let polys: Vec<_> = world
            .countries
            .iter()
            .filter(|c| keep(c))
            .flat_map(|c| c.polygons.iter())
            .map(|p| p.orient(Direction::Default))
            .collect();
        let all = geo::unary_union(&polys);
        json!({
            "type": "Feature",
            "properties": { "kind": kind },
            "geometry": {
                "type": "MultiPolygon",
                "coordinates": all.iter().map(|p| {
                    std::iter::once(ring(p.exterior())).chain(p.interiors().iter().map(ring)).collect::<Vec<_>>()
                }).collect::<Vec<_>>(),
            },
        })
    };
    Json(json!({
        "type": "FeatureCollection",
        "features": [area("routing", &|_| true), area("transit", &|c| c.transit.is_present())],
    }))
}

#[derive(Deserialize)]
struct RouteRequest {
    waypoints: Vec<LatLon>,
    #[serde(default)]
    profile: Profile,
    /// The climb the user asked for; adds the Elevation bar and counts in the score (ADR 0099).
    climb_target_m: Option<f64>,
    /// Per leg, the [lon, lat] polyline to keep, or null to route it; empty routes every leg
    /// (ADR 0030).
    #[serde(default)]
    keep: Vec<Option<Vec<[f64; 2]>>>,
}

struct CancelGuard(Arc<AtomicBool>);

impl Drop for CancelGuard {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

async fn route(
    State(g): State<Shared>,
    body: Result<Json<RouteRequest>, JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    no_graph(&g)?;
    let Json(req) = body.map_err(|_| unprocessable("invalid request body"))?;
    let cancel = Arc::new(AtomicBool::new(false));
    let _guard = CancelGuard(cancel.clone());
    // Queue (never reject) so concurrent requests can't oversubscribe the CPUs; hold the owned
    // permit inside spawn_blocking so cancelled work finishes unwinding before the next runs.
    let permit = permits()
        .clone()
        .acquire_owned()
        .await
        .expect("semaphore never closed");
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        compute_route_cancellable(&g, req, &cancel)
    })
    .await
    .map_err(|_| api_err(StatusCode::INTERNAL_SERVER_ERROR, "routing failed"))?
    .map(Json)
}

fn permits_total() -> u32 {
    std::thread::available_parallelism().map_or(4, |n| n.get()) as u32
}

fn permits() -> &'static Arc<tokio::sync::Semaphore> {
    static S: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
    S.get_or_init(|| Arc::new(tokio::sync::Semaphore::new(permits_total() as usize)))
}

fn valid_point(p: &LatLon) -> bool {
    // Also keeps NaN out of the snap R-tree.
    p.lat.is_finite() && p.lon.is_finite() && p.lat.abs() <= 90.0 && p.lon.abs() <= 180.0
}

fn check_profile(profile: &Profile) -> Result<(), ApiError> {
    profile.validate().map_err(|e| {
        unprocessable(match e {
            ProfileError::WeightOutOfRange => "weight out of range",
            ProfileError::MaxSacOutOfRange => "max_sac out of range",
            ProfileError::BadExclusion => "bad exclusion",
            ProfileError::PenaltyOutOfRange => "penalty out of range",
        })
    })
}

fn cancelled_err() -> ApiError {
    api_err(StatusCode::SERVICE_UNAVAILABLE, "cancelled")
}

fn world_err(e: WorldError) -> ApiError {
    match e {
        WorldError::TooWide => unprocessable("waypoints too far apart"),
        WorldError::Io(_) => api_err(StatusCode::INTERNAL_SERVER_ERROR, "routing failed"),
        WorldError::Cancelled => cancelled_err(),
    }
}

fn compute_route(world: &World, req: RouteRequest) -> Result<Value, ApiError> {
    compute_route_cancellable(world, req, &AtomicBool::new(false))
}

fn compute_route_cancellable(
    world: &World,
    req: RouteRequest,
    cancel: &AtomicBool,
) -> Result<Value, ApiError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled_err());
    }
    let RouteRequest {
        waypoints,
        profile,
        climb_target_m,
        keep,
    } = req;
    if climb_target_m.is_some_and(|m| !(1.0..=20_000.0).contains(&m)) {
        return Err(unprocessable("climb_target_m out of range"));
    }
    if !(2..=20).contains(&waypoints.len()) {
        return Err(unprocessable("need 2-20 waypoints"));
    }
    if !waypoints.iter().all(valid_point) {
        return Err(unprocessable("invalid coordinates"));
    }
    if !keep.is_empty() && keep.len() != waypoints.len() - 1 {
        return Err(unprocessable("keep must have one entry per leg"));
    }
    if keep.iter().flatten().map(Vec::len).sum::<usize>() > 50_000 {
        return Err(unprocessable("keep too large"));
    }
    check_profile(&profile)?;
    let g = &world
        .graph_for_route_cancellable(&waypoints, cancel)
        .map_err(world_err)?
        .ok_or_else(|| unprocessable("no trail near waypoint 1"))?;

    let mut snaps: Vec<Snap> = Vec::with_capacity(waypoints.len());
    for (i, &p) in waypoints.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled_err());
        }
        let ok = |e| traversable(g, e, &profile);
        // Later waypoints prefer the first one's network; one on an island can't be reached,
        // and A* would only find that out after exploring the whole graph.
        let snap = match snaps.first() {
            None => g.snap_start(p, SNAP_LIMIT_M, profile.access(), ok),
            Some(s0) => {
                let home = g.edge_component(s0.edge, profile.access());
                g.snap_filtered(p, SNAP_LIMIT_M, |e| {
                    ok(e) && g.edge_component(e, profile.access()) == home
                })
                .or_else(|| g.snap_filtered(p, SNAP_LIMIT_M, ok))
            }
        };
        snaps.push(snap.ok_or_else(|| {
            let n = i + 1;
            unprocessable(&if g.snap(p).is_some() {
                format!("waypoint {n} is blocked")
            } else {
                format!("no trail near waypoint {n}")
            })
        })?);
    }

    let no_path = || unprocessable("no path between waypoints");
    if snaps.iter().any(|s| {
        g.edge_component(s.edge, profile.access())
            != g.edge_component(snaps[0].edge, profile.access())
    }) {
        return Err(no_path());
    }
    let lines: Vec<_> = keep.iter().map(|l| l.as_deref()).collect();
    let corridors = leg_corridors(g, &lines);
    let i = Cell::new(0);
    let r = route_legs_with_cancellable(
        g,
        &snaps,
        &mut Visited::new(g.edge_count()),
        |_| false,
        |a, b, v| {
            let leg = i.replace(i.get() + 1);
            if let Some(Some(c)) = corridors.get(leg) {
                if let Some(r) = route_within_cancellable(g, &profile, a, b, c, cancel)? {
                    return Ok(Some(r));
                }
            }
            route_cancellable(g, &profile, a, b, v, cancel)
        },
        |_| false,
        cancel,
    )
    .map_err(|_| cancelled_err())?
    .ok_or_else(no_path)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled_err());
    }
    if r.distance_m < 1.0 {
        return Err(unprocessable("waypoints are too close together"));
    }
    Ok(route_json(
        g,
        &r,
        &waypoints,
        &profile,
        climb_target_m,
        "manual",
        true,
    ))
}

fn route_json(
    g: &Graph,
    r: &Route,
    waypoints: &[LatLon],
    profile: &Profile,
    climb_target_m: Option<f64>,
    id: &str,
    distance_met: bool,
) -> Value {
    let stats = route_stats(g, r, profile);
    let bars = breakdown(&stats, profile, climb_target_m, g.has_view());
    let r6 = |x: f64| (x * 1e6).round() / 1e6;
    let coordinates: Vec<_> = route_geometry(g, r)
        .into_iter()
        .map(|(la, lo, z)| json!([r6(lo), r6(la), (f64::from(z) * 10.0).round() / 10.0]))
        .collect();
    json!({
        "id": id,
        "geometry": { "type": "LineString", "coordinates": coordinates },
        "waypoints": waypoints,
        "distance_m": r.distance_m,
        "climb_m": r.climb_m,
        "descent_m": r.descent_m,
        // ADR 0120: how close the loop gets to the best the user's weights allow, the measure the
        // generator ranks by; a climb target adds its match as a seventh term.
        "score": match climb_target_m {
            Some(t) => 100.0 * (stats.preference * climb_match(r.climb_m, t)).powf(1.0 / 8.0),
            None => 100.0 * stats.preference.powf(1.0 / 7.0),
        },
        "official_share": stats.official_share,
        "breakdown": bars,
        "distance_met": distance_met,
        "climb_pressure": profile.weights.climb_pressure,
        "terms": route_term_steps(g, r, profile).iter().map(|(i, b)| json!({
            "i": i, "official": b.official, "surface": b.surface, "slope": b.slope,
            "tech": b.tech, "forest": b.forest, "urban": b.urban, "traffic": b.traffic, "view": b.view,
        })).collect::<Vec<_>>(),
        "cost_per_m": route_cost_per_m(g, r, profile).iter().map(|c| (c * 1e3).round() / 1e3).collect::<Vec<_>>(),
        "in_tlm": route_in_tlm(g, r),
        "surface": route_surface(g, r),
        "graph_date": utc_date(g.osm_date()),
        "stats": stats,
    })
}

#[derive(Deserialize)]
struct GenerateBody {
    start: LatLon,
    #[serde(default)]
    stops: Vec<LatLon>,
    distance_m: f64,
    climb: Option<ClimbBody>,
    #[serde(default)]
    profile: Profile,
    #[serde(default = "default_count")]
    count: usize,
}

#[derive(Deserialize)]
struct ClimbBody {
    /// Absent or null: as much climb as possible.
    target_m: Option<f64>,
    strictness: f32,
}

fn default_count() -> usize {
    6
}

async fn generate_loops(
    State(g): State<Shared>,
    body: Result<Json<GenerateBody>, JsonRejection>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), ApiError> {
    no_graph(&g)?;
    let Json(req) = body.map_err(|_| unprocessable("invalid request body"))?;
    let cancel = Arc::new(AtomicBool::new(false));
    #[cfg(test)]
    tests::LAST_GENERATE_CANCEL.with(|c| *c.borrow_mut() = Some(cancel.clone()));
    let _guard = CancelGuard(cancel.clone());
    let permit = permits()
        .clone()
        .acquire_owned()
        .await
        .expect("semaphore never closed");
    let v = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        compute_loops_cancellable(&g, req, &cancel)
    })
    .await
    .map_err(|_| api_err(StatusCode::INTERNAL_SERVER_ERROR, "generation failed"))??;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(v)))
}

fn compute_loops(world: &World, b: GenerateBody) -> Result<Value, ApiError> {
    compute_loops_cancellable(world, b, &AtomicBool::new(false))
}

fn compute_loops_cancellable(
    world: &World,
    b: GenerateBody,
    cancel: &AtomicBool,
) -> Result<Value, ApiError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled_err());
    }
    if b.stops.len() > MAX_STOPS {
        return Err(unprocessable("too many stops"));
    }
    if !valid_point(&b.start) || !b.stops.iter().all(valid_point) {
        return Err(unprocessable("invalid coordinates"));
    }
    if !(500.0..=80_000.0).contains(&b.distance_m) {
        return Err(unprocessable("distance_m must be 500-80000"));
    }
    if !(1..=12).contains(&b.count) {
        return Err(unprocessable("count must be 1-12"));
    }
    if let Some(c) = &b.climb {
        if c.target_m.is_some_and(|m| !(0.0..=20_000.0).contains(&m)) {
            return Err(unprocessable("climb.target_m out of range"));
        }
        if !(0.0..=1.0).contains(&c.strictness) {
            return Err(unprocessable("climb.strictness must be 0-1"));
        }
    }
    check_profile(&b.profile)?;
    let g = &if b.stops.is_empty() {
        world
            .graph_for_loop_cancellable(b.start, b.distance_m, cancel)
            .map_err(world_err)?
    } else {
        world
            .graph_for_ab_cancellable(b.start, &b.stops, b.distance_m, cancel)
            .map_err(world_err)?
    }
    .ok_or_else(|| unprocessable("no trail near the start"))?;
    let req = GenerateRequest {
        start: b.start,
        stops: b.stops,
        distance_m: b.distance_m,
        climb: b.climb.map(|c| ClimbGoal {
            target_m: c.target_m,
            strictness: c.strictness,
        }),
        profile: b.profile,
        count: b.count,
    };
    let routes = generate_cancellable(g, &req, cancel).map_err(|e| match e {
        GenerateError::Cancelled => cancelled_err(),
        other => unprocessable(&match other {
            GenerateError::StartOffNetwork => "no trail near the start".into(),
            GenerateError::StartBlocked => "start is blocked".into(),
            GenerateError::MustPassUnreachable => "a must-pass area has no reachable trail".into(),
            GenerateError::MustPassTooFar { min_m } => {
                format!(
                    "must-pass areas need at least {} km",
                    (min_m / 100.0).ceil() / 10.0 // one decimal, rounded up so it fits
                )
            }
            GenerateError::NoLoop if !req.stops.is_empty() => {
                "no route fits the hard avoid areas".into()
            }
            GenerateError::NoLoop => "no loop fits the hard avoid areas".into(),
            // The client lists stops 1..n-1 and the last one as the finish (B).
            GenerateError::StopUnreachable { index } if index == req.stops.len() => {
                "no trail near the finish".into()
            }
            GenerateError::StopUnreachable { index } => format!("no trail near stop {index}"),
            GenerateError::TooShort { min_m } => {
                let musts = req
                    .profile
                    .exclude
                    .iter()
                    .any(|x| x.mode == ExclusionMode::Must);
                format!(
                    "these stops {}need at least {} km",
                    if musts { "and must-pass areas " } else { "" },
                    (min_m / 100.0).ceil() / 10.0
                )
            }
            GenerateError::Cancelled => unreachable!(),
        }),
    })?;
    if routes.is_empty() {
        return Err(unprocessable("no loop found from this start"));
    }
    let target = req.climb.and_then(|c| c.target_m).filter(|m| *m > 0.0);
    let mut out = Vec::with_capacity(routes.len());
    for r in &routes {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled_err());
        }
        out.push(route_json(
            g,
            &r.route,
            &r.waypoints,
            &r.profile,
            target,
            "",
            r.distance_met,
        ));
    }
    Ok(json!({ "routes": best_first(out) }))
}

/// Loops ordered by score, best first, then named `loop-0`, `loop-1`â¦ in that order (ADR 0115).
fn best_first(mut routes: Vec<Value>) -> Vec<Value> {
    let score = |r: &Value| r["score"].as_f64().unwrap_or(0.0);
    routes.sort_by(|a, b| score(b).total_cmp(&score(a)));
    for (i, r) in routes.iter_mut().enumerate() {
        r["id"] = json!(format!("loop-{i}"));
    }
    routes
}

/// Per-term score items: 1 means the route hit the best factor, on the unit-weight scale (ADR 0109).
/// The view bar only shows when the server has `view.bin` (ADR 0136).
fn breakdown(s: &RouteStats, p: &Profile, climb_target_m: Option<f64>, has_view: bool) -> Value {
    let vals = term_values(s, p);
    let value = |k: &str| vals.iter().find(|t| t.0 == k).map_or(0.0, |t| t.1);
    let km = |m: f64| format!("{:.1} km", m / 1000.0);
    let surface = &s.surface_m;
    let tech = match s.missing_tags_m {
        m if m > 0.0 => format!(", {} untagged", km(m)),
        _ => String::new(),
    };
    let forest = if s.distance_m > 0.0 {
        100.0 * s.forest_m / s.distance_m
    } else {
        0.0
    };
    let mut bars = vec![];
    if let Some(t) = climb_target_m {
        bars.push(json!({"key": "climb", "value": climb_match(s.climb_m, t),
            "detail": format!("{:.0} m of climb, aiming for {:.0} m", s.climb_m, t)}));
    }
    bars.extend([
        json!({"key": "official", "value": value("official"),
         "detail": format!("{} on marked trails", km(s.official_m))}),
        json!({"key": "surface", "value": value("surface"),
         "detail": format!("{} on asphalt or paved", km(surface[0] + surface[1]))}),
        json!({"key": "slope", "value": value("slope"),
         "detail": format!("{} steep uphill and {} steep downhill (over 15 %)",
             km(s.grade_m[6..].iter().sum()), km(s.grade_m[..3].iter().sum()))}),
        json!({"key": "tech", "value": value("tech"),
         "detail": format!("{} T3 or harder{tech}", km(s.sac_m[3..].iter().sum()))}),
        json!({"key": "forest", "value": value("forest"),
         "detail": format!("{forest:.0} % in forest")}),
        json!({"key": "urban", "value": value("urban"),
         "detail": format!("{} in towns, {} next to them", km(s.urban_m[2]), km(s.urban_m[1]))}),
        json!({"key": "traffic", "value": value("traffic"),
         "detail": format!("{} on main roads, {} on minor ones",
             km(s.traffic_m[1..].iter().sum()), km(s.traffic_m[0]))}),
    ]);
    if has_view {
        bars.push(json!({"key": "view", "value": value("view"),
            "detail": format!("{} with a wide view", km(s.wide_view_m))}));
    }
    Value::Array(bars)
}

/// `GET /api/tiles/{layer}/{z}/{x}/{y}`: a grid overlay as a 256 px PNG, `view` (ADR 0136), `town` or
/// `roads` (ADR 0019). 404 for an unknown layer, missing grid, `z > 16`, or out-of-range `x`/`y`;
/// 204 below zoom 9 or where the tile has no data. Countries' tiles are merged, the first
/// country's pixel winning where they overlap.
async fn grid_tile(
    State(world): State<Shared>,
    Path((layer, z, x, y)): Path<(String, u8, u32, u32)>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    type Pick = fn(&Country) -> &Option<Arc<ViewGrid>>;
    let (grid, ramp): (Pick, fn(u8) -> [u8; 4]) = match layer.as_str() {
        "view" => (|c| &c.view, crate::view::ramp),
        "town" => (|c| &c.town, crate::heat::town_ramp),
        "roads" => (|c| &c.roads, crate::heat::road_ramp),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let grids: Vec<Arc<ViewGrid>> = world
        .countries
        .iter()
        .filter_map(|c| grid(c).clone())
        .collect();
    if grids.is_empty() || z > 16 || x >= 1 << z || y >= 1 << z {
        return StatusCode::NOT_FOUND.into_response();
    }
    if z < 9 {
        return StatusCode::NO_CONTENT.into_response();
    }
    let render = move || {
        let mut tiles = grids.iter().filter_map(|g| g.tile_rgba(z, x, y, ramp));
        let mut out = tiles.next()?;
        for t in tiles {
            for (o, p) in out
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(t.as_chunks::<4>().0)
            {
                if o[3] == 0 {
                    o.copy_from_slice(p);
                }
            }
        }
        crate::view::tile_png(&out)
    };
    match tokio::task::spawn_blocking(render).await {
        Ok(Some(png)) => (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "public, max-age=86400"),
            ],
            png,
        )
            .into_response(),
        Ok(None) => StatusCode::NO_CONTENT.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct BboxQuery {
    bbox: String,
}

/// `GET /api/webcams?bbox=north,east,south,west`: Windy webcams as GeoJSON (ADR 0138).
async fn webcams(
    State(w): State<Arc<Webcams>>,
    Query(q): Query<BboxQuery>,
) -> Result<Json<Value>, ApiError> {
    match tokio::task::spawn_blocking(move || w.get(&q.bbox)).await {
        Ok(Ok(v)) => Ok(Json(v)),
        Ok(Err(e @ WebcamError::NoKey)) => {
            Err(api_err(StatusCode::SERVICE_UNAVAILABLE, &e.to_string()))
        }
        Ok(Err(e @ WebcamError::BadBbox)) => Err(unprocessable(&e.to_string())),
        Ok(Err(e @ WebcamError::Upstream(_))) => {
            tracing::warn!(error = %e, "webcams");
            Err(api_err(StatusCode::BAD_GATEWAY, "webcam provider failed"))
        }
        Err(_) => Err(api_err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "webcam lookup failed",
        )),
    }
}

#[derive(Deserialize)]
struct TravelOrigin {
    lat: f64,
    lon: f64,
    minutes: u32,
}

#[derive(Deserialize)]
struct TravelBody {
    origins: Vec<TravelOrigin>,
}

/// `POST /api/travel`: per travel origin, `[lon, lat, secs]` for the origin (0 s) and each
/// station it reaches within its budget (ADR 0002, 0005). The client draws the area.
async fn travel(
    State(world): State<Shared>,
    body: Result<Json<TravelBody>, JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    if !world.has_transit() {
        return Err(api_err(
            StatusCode::SERVICE_UNAVAILABLE,
            "no transit data loaded",
        ));
    }
    let Json(req) = body.map_err(|_| unprocessable("invalid request body"))?;
    if req.origins.is_empty() || req.origins.len() > MAX_ORIGINS {
        return Err(unprocessable(&format!(
            "between 1 and {MAX_ORIGINS} travel origins"
        )));
    }
    let mut origins = Vec::with_capacity(req.origins.len());
    for o in &req.origins {
        let p = LatLon {
            lat: o.lat,
            lon: o.lon,
        };
        if !(MIN_BUDGET_MIN..=MAX_BUDGET_MIN).contains(&o.minutes)
            || !p.lat.is_finite()
            || !p.lon.is_finite()
            || p.lat.abs() > 85.0
            || p.lon.abs() > 180.0
        {
            return Err(unprocessable(&format!(
                "time budgets are {MIN_BUDGET_MIN} to {MAX_BUDGET_MIN} min, at valid coordinates"
            )));
        }
        origins.push((p, o.minutes));
    }
    let permit = permits()
        .clone()
        .acquire_owned()
        .await
        .expect("semaphore never closed");
    let lists = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        // 5 decimals is about 1 m; keeps the payload small.
        let r = |v: f64| (v * 1e5).round() / 1e5;
        origins
            .iter()
            .map(|&(p, m)| {
                // An origin outside covered countries (or with no timetable) reaches no stations.
                let Some(t) = world.transit_for(p) else {
                    return vec![];
                };
                t.stops(p, m)
                    .into_iter()
                    .map(|(q, secs)| json!([r(q.lon), r(q.lat), secs]))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|_| api_err(StatusCode::INTERNAL_SERVER_ERROR, "travel time failed"))?;
    Ok(Json(json!({ "origins": lists })))
}

async fn api_not_found() -> StatusCode {
    StatusCode::NOT_FOUND
}

/// Build the full application router.
pub fn app(config: ServerConfig) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/coverage", get(coverage))
        .route("/route", post(route))
        .route("/generate", post(generate_loops))
        .route("/tiles/{layer}/{z}/{x}/{y}", get(grid_tile))
        .route("/travel", post(travel))
        .with_state(config.world.clone())
        .merge(
            Router::new()
                .route("/webcams", get(webcams))
                .with_state(Arc::new(Webcams::new(config.windy_key))),
        )
        .fallback(api_not_found);

    let index = config.static_dir.join("index.html");
    let share = ShareState {
        world: config.world,
        index: index.clone(),
    };
    let api = api.merge(
        Router::new()
            .route("/og.jpg", get(og_image))
            .with_state(share.clone()),
    );
    let client = ServeDir::new(&config.static_dir).fallback(ServeFile::new(index));

    Router::new()
        .route("/", get(index_page).with_state(share))
        .nest("/api", api)
        .fallback_service(client)
        // JSON (the travel stops, ~3x smaller) and the client bundle; images are skipped.
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
}

/// What a shared loop's link preview needs (ADR 0006).
#[derive(Clone)]
struct ShareState {
    world: Shared,
    index: PathBuf,
}

struct Preview {
    title: String,
    /// "loop", or "route" for an A→B share link.
    kind: &'static str,
    /// The loop as `[lon, lat]`.
    coords: Vec<[f64; 2]>,
    /// All countries' 360° view grids, drawn under the route.
    views: Vec<Arc<ViewGrid>>,
    jpeg: OnceLock<Option<Vec<u8>>>,
}

/// The shared loop in `q`, regenerated once per link and kept for the image request that follows.
async fn preview(st: &ShareState, q: &HashMap<String, String>, raw: &str) -> Option<Arc<Preview>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Preview>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(p) = cache.lock().unwrap().get(raw) {
        return Some(p.clone());
    }
    if st.world.countries.is_empty() {
        return None;
    }
    let world = st.world.clone();
    let s = crate::share::decode(q)?;
    let permit = permits()
        .clone()
        .acquire_owned()
        .await
        .expect("semaphore never closed");
    let p = tokio::task::spawn_blocking(move || -> Option<Preview> {
        let _permit = permit;
        let mut profile = s.generate["profile"].clone();
        let ab = s.generate["stops"]
            .as_array()
            .is_some_and(|v| !v.is_empty());
        let v = compute_loops(&world, serde_json::from_value(s.generate).ok()?).ok()?;
        let mut r = v["routes"].get(s.index)?.clone();
        let mut star = "";
        if let Some(wps) = s.wps {
            // As the client's edited copy: re-routed through its points at the loop's climb pressure.
            profile["weights"]["climb_pressure"] = r["climb_pressure"].clone();
            let req =
                json!({ "waypoints": wps, "profile": profile, "climb_target_m": s.climb_target_m });
            r = compute_route(&world, serde_json::from_value(req).ok()?).ok()?;
            star = "*";
        }
        let coords = r["geometry"]["coordinates"]
            .as_array()?
            .iter()
            .map(|c| Some([c[0].as_f64()?, c[1].as_f64()?]))
            .collect::<Option<Vec<_>>>()?;
        Some(Preview {
            title: format!(
                "{} {}{star} · {:.1} km · {:.0} m climb",
                if ab { "Route" } else { "Loop" },
                char::from(b'A' + s.index.min(25) as u8),
                r["distance_m"].as_f64()? / 1000.0,
                r["climb_m"].as_f64()?,
            ),
            kind: if ab { "route" } else { "loop" },
            coords,
            views: world
                .countries
                .iter()
                .filter_map(|c| c.view.clone())
                .collect(),
            jpeg: OnceLock::new(),
        })
    })
    .await
    .ok()??;
    let p = Arc::new(p);
    let mut c = cache.lock().unwrap();
    // shortcut: forgets every preview at 256 links; use an LRU if shared links get busy.
    if c.len() >= 256 {
        c.clear();
    }
    c.insert(raw.to_string(), p.clone());
    Some(p)
}

fn attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `GET /`: the client, with link-preview tags when the query is a share link (ADR 0006).
async fn index_page(
    State(st): State<ShareState>,
    Query(q): Query<HashMap<String, String>>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> Response {
    let Ok(mut html) = tokio::fs::read_to_string(&st.index).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let raw = raw.unwrap_or_default();
    if let Some(p) = preview(&st, &q, &raw).await {
        let h = |k: &str| headers.get(k).and_then(|v| v.to_str().ok());
        let origin = format!(
            "{}://{}",
            h("x-forwarded-proto").unwrap_or("http"),
            h("host").unwrap_or("localhost")
        );
        let tags = format!(
            concat!(
                r#"<meta property="og:type" content="website" /><meta property="og:site_name" content="ayoo" />"#,
                r#"<meta property="og:title" content="{t}" /><meta property="og:description" content="A trail-running {k} on ayoo" />"#,
                r#"<meta property="og:url" content="{o}/?{q}" /><meta property="og:image" content="{o}/api/og.jpg?{q}" />"#,
                r#"<meta property="og:image:width" content="{w}" /><meta property="og:image:height" content="{hh}" />"#,
                r#"<meta name="twitter:card" content="summary_large_image" />"#,
            ),
            t = attr(&p.title),
            k = p.kind,
            o = attr(&origin),
            q = attr(&raw),
            w = crate::og::W,
            hh = crate::og::H,
        );
        html = html.replacen("</head>", &format!("{tags}</head>"), 1);
    }
    ([(header::CACHE_CONTROL, "no-cache")], Html(html)).into_response()
}

/// `GET /api/og.jpg?<share query>`: the loop over relief and the 360° view (ADR 0006).
async fn og_image(
    State(st): State<ShareState>,
    Query(q): Query<HashMap<String, String>>,
    RawQuery(raw): RawQuery,
) -> Response {
    let Some(p) = preview(&st, &q, &raw.unwrap_or_default()).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let png = tokio::task::spawn_blocking(move || {
        p.jpeg
            .get_or_init(|| {
                let views: Vec<&ViewGrid> = p.views.iter().map(Arc::as_ref).collect();
                crate::og::render_jpeg(&p.coords, &views, &crate::og::fetch_terrain)
            })
            .clone()
    })
    .await;
    match png {
        Ok(Some(png)) => (
            [
                (header::CONTENT_TYPE, "image/jpeg"),
                (header::CACHE_CONTROL, "public, max-age=86400"),
            ],
            png,
        )
            .into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// Test hook: the cancel flag of the latest `generate_loops` call on this thread.
        pub(super) static LAST_GENERATE_CANCEL: std::cell::RefCell<Option<Arc<AtomicBool>>> =
            const { std::cell::RefCell::new(None) };
    }

    /// The real handler: dropping its future (client disconnect) sets the cancel flag the
    /// blocking search polls. Does not run a search to completion.
    #[tokio::test(flavor = "current_thread")]
    async fn dropped_generate_handler_sets_cancel_flag() {
        let country = Country {
            code: "ch".into(),
            bbox: Bbox {
                min_lat: 46.9,
                min_lon: 7.4,
                max_lat: 47.0,
                max_lon: 7.5,
            },
            osm_date: 0,
            polygons: geo::MultiPolygon(vec![]),
            view: None,
            town: None,
            roads: None,
            transit: crate::transit::LazyTransit::from_path(PathBuf::from("/nonexistent")),
        };
        let world = Arc::new(World {
            cells: PathBuf::new(),
            countries: vec![country],
        });
        let body: GenerateBody =
            serde_json::from_value(json!({"start": {"lat": 46.9, "lon": 7.4}, "distance_m": 5000}))
                .unwrap();
        let mut fut = Box::pin(generate_loops(State(world), Ok(Json(body))));
        // Hold every permit so the handler parks at the permit queue, deterministically, with its
        // guard already live. (Dropping it mid-blocking-work is covered by the test below.)
        let n = permits_total();
        let held = permits().clone().acquire_many_owned(n).await.unwrap();
        let r = tokio::time::timeout(std::time::Duration::from_millis(20), &mut fut).await;
        assert!(r.is_err(), "handler should be queued");
        let flag = LAST_GENERATE_CANCEL
            .with(|c| c.borrow().clone())
            .expect("handler ran");
        assert!(!flag.load(Ordering::Relaxed));
        drop(fut);
        assert!(flag.load(Ordering::Relaxed));
        drop(held);
    }

    #[test]
    fn best_first_sorts_by_score_and_renames() {
        let r = |s: f64| json!({"id": "", "score": s});
        let out = best_first(vec![r(70.0), r(88.0), r(80.0)]);
        let got: Vec<_> = out
            .iter()
            .map(|v| {
                (
                    v["id"].as_str().unwrap().to_string(),
                    v["score"].as_f64().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("loop-0".into(), 88.0),
                ("loop-1".into(), 80.0),
                ("loop-2".into(), 70.0)
            ]
        );
    }

    #[test]
    fn cancel_guard_sets_flag_on_drop() {
        let flag = Arc::new(AtomicBool::new(false));
        let guard = CancelGuard(flag.clone());
        assert!(!flag.load(Ordering::Relaxed));
        drop(guard);
        assert!(flag.load(Ordering::Relaxed));
    }

    #[tokio::test]
    async fn dropped_handler_cancels_and_holds_permit_until_unwind() {
        let sem = Arc::new(tokio::sync::Semaphore::new(1));
        let cancel = Arc::new(AtomicBool::new(false));
        let unwound = Arc::new(AtomicBool::new(false));
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();

        let fut = {
            let sem = sem.clone();
            let cancel = cancel.clone();
            let unwound = unwound.clone();
            async move {
                let _guard = CancelGuard(cancel.clone());
                let permit = sem.acquire_owned().await.unwrap();
                let _ = tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    let _ = started_tx.send(());
                    while !cancel.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                    unwound.store(true, Ordering::Release);
                })
                .await;
            }
        };

        {
            tokio::pin!(fut);
            tokio::select! {
                _ = &mut fut => panic!("should not finish before signal"),
                _ = started_rx => {}
            }
            // Dropping `fut` at block exit triggers CancelGuard while spawn_blocking still holds the permit.
        }
        assert!(cancel.load(Ordering::Relaxed));

        // Next request cannot acquire the permit until the cancelled blocking task unwinds.
        let _next = sem.acquire_owned().await.unwrap();
        assert!(unwound.load(Ordering::Acquire));
    }

    #[test]
    fn compute_route_and_loops_respect_cancel_flag() {
        let world = World {
            cells: PathBuf::new(),
            countries: vec![],
        };
        let cancel = AtomicBool::new(true);
        let route_req = RouteRequest {
            waypoints: vec![
                LatLon {
                    lat: 46.9,
                    lon: 7.4,
                },
                LatLon {
                    lat: 46.9,
                    lon: 7.41,
                },
            ],
            profile: Profile::default(),
            climb_target_m: None,
            keep: vec![],
        };
        let err = compute_route_cancellable(&world, route_req, &cancel).unwrap_err();
        assert_eq!(err.0, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(err.1["error"], "cancelled");

        let gen_req = GenerateBody {
            start: LatLon {
                lat: 46.9,
                lon: 7.4,
            },
            stops: vec![],
            distance_m: 5000.0,
            climb: None,
            profile: Profile::default(),
            count: 3,
        };
        let err = compute_loops_cancellable(&world, gen_req, &cancel).unwrap_err();
        assert_eq!(err.0, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(err.1["error"], "cancelled");
    }
}
