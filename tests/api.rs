use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::sync::Arc;
use tower::ServiceExt;
use trail_calc::cellfile::{partition, write_cell};
use trail_calc::cells::cut_at_cells;
use trail_calc::graph::{flags, Bbox, EdgeAttrs, Graph, GraphWriter, LatLon, Surface};
use trail_calc::import::CountryMeta;
use trail_calc::server::{app, ServerConfig};
use trail_calc::transit::LazyTransit;
use trail_calc::view::{GridBytes, ViewGrid};
use trail_calc::world::{Country, World};

const LAT: f64 = 46.9;

fn ll(lat: f64, lon: f64) -> LatLon {
    LatLon { lat, lon }
}

fn attrs(len: f32, sac: u8) -> EdgeAttrs {
    EdgeAttrs {
        length_m: len,
        surface: Surface::Gravel,
        sac,
        ..Default::default()
    }
}

/// Path (46.9, 7.4)-(46.9, 7.402) in two ~76 m edges, a sac-5 spur, and a disconnected island.
fn graph() -> GraphWriter {
    let mut w = GraphWriter::new(1_700_000_000);
    let n: Vec<u32> = [7.4, 7.401, 7.402]
        .iter()
        .map(|&lon| w.add_node(ll(LAT, lon), 500.0))
        .collect();
    for i in 0..2 {
        let (a, b) = (w.node_pos(n[i]), w.node_pos(n[i + 1]));
        w.add_edge(
            n[i],
            n[i + 1],
            // The first edge is a swisstopo way, the second is not.
            EdgeAttrs {
                flags: if i == 0 { flags::IN_TLM } else { 0 },
                // The first edge is dirt, the second the default gravel.
                surface: if i == 0 {
                    Surface::Dirt
                } else {
                    Surface::Gravel
                },
                ..attrs(76.0, 1)
            },
            &[(a.lat, a.lon, 500.0), (b.lat, b.lon, 510.0)],
        );
    }
    let spur = w.add_node(ll(46.901, 7.401), 500.0);
    w.add_edge(
        n[1],
        spur,
        attrs(111.0, 5),
        &[(LAT, 7.401, 500.0), (46.901, 7.401, 500.0)],
    );
    let (i0, i1) = (
        w.add_node(ll(46.95, 7.4), 500.0),
        w.add_node(ll(46.95, 7.401), 500.0),
    );
    w.add_edge(
        i0,
        i1,
        attrs(76.0, 1),
        &[(46.95, 7.4, 500.0), (46.95, 7.401, 500.0)],
    );
    w
}

struct TestApp {
    _tmp: tempfile::TempDir,
    router: axum::Router,
}

fn router(g: Option<GraphWriter>) -> TestApp {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path();
    if let Some(mut w) = g {
        let bbox = Graph::from_bytes(w.finish()).unwrap().bbox();
        cut_at_cells(&mut w);
        let cells_dir = data.join("cells");
        for (id, (cw, boundary)) in partition(&w, |_| true) {
            write_cell(&cells_dir, id, &cw, &boundary).unwrap();
        }
        std::fs::create_dir_all(data.join("a")).unwrap();
        let meta = CountryMeta {
            code: "a".into(),
            bbox,
            osm_date: w.osm_date(),
            labels: vec!["AA".into()],
            polygons: vec![],
        };
        std::fs::write(data.join("a/meta.json"), serde_json::to_vec(&meta).unwrap()).unwrap();
    }
    let world = Arc::new(World::open(data).unwrap());
    let static_dir = data.to_path_buf();
    TestApp {
        _tmp: tmp,
        router: app(ServerConfig {
            static_dir,
            world,
            windy_key: None,
        }),
    }
}

async fn send(app: axum::Router, req: Request<Body>) -> (StatusCode, Value) {
    let res = app.oneshot(req).await.unwrap();
    let status = res.status();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&body).unwrap_or_else(|_| panic!("non-JSON body: {body:?}"));
    (status, json)
}

async fn post(g: Option<GraphWriter>, body: Value) -> (StatusCode, Value) {
    post_raw(g, body.to_string()).await
}

async fn post_raw(g: Option<GraphWriter>, body: String) -> (StatusCode, Value) {
    post_to(g, "/api/route", body).await
}

async fn generate(g: Option<GraphWriter>, body: Value) -> (StatusCode, Value) {
    post_to(g, "/api/generate", body.to_string()).await
}

async fn post_to(g: Option<GraphWriter>, path: &str, body: String) -> (StatusCode, Value) {
    let req = Request::post(path)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap();
    let t = router(g);
    send(t.router, req).await
}

fn two(a: (f64, f64), b: (f64, f64)) -> Value {
    json!({"waypoints":[{"lat":a.0,"lon":a.1},{"lat":b.0,"lon":b.1}]})
}

fn err(v: &Value) -> &str {
    v["error"].as_str().unwrap()
}

#[tokio::test]
async fn health_reports_graph_date_and_bbox() {
    let req = Request::get("/api/health").body(Body::empty()).unwrap();
    let t = router(Some(graph()));
    let (status, v) = send(t.router, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(v["status"], "ok");
    assert_eq!(v["graph_date"], "2023-11-14");
    assert!((v["bbox"]["min_lon"].as_f64().unwrap() - 7.4).abs() < 1e-6);
    assert_eq!(v["view"], false, "the test graph has no view scores");
    assert!((v["bbox"]["max_lat"].as_f64().unwrap() - 46.95).abs() < 1e-6);
}

#[tokio::test]
async fn route_between_two_points() {
    let (status, v) = post(Some(graph()), two((LAT, 7.4), (LAT, 7.402))).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["id"], "manual");
    assert_eq!(v["distance_met"], true);
    assert_eq!(v["graph_date"], "2023-11-14");
    assert_eq!(v["waypoints"].as_array().unwrap().len(), 2);
    assert!(v["stats"]["distance_m"].is_number());
    assert!((v["distance_m"].as_f64().unwrap() - 152.0).abs() < 5.0);
    assert!(v["score"].as_f64().unwrap() > 0.0);
    let c0 = &v["geometry"]["coordinates"][0];
    assert!((c0[0].as_f64().unwrap() - 7.4).abs() < 1e-4, "lon first");
    assert!((c0[1].as_f64().unwrap() - 46.9).abs() < 1e-4, "lat second");
    let keys: Vec<_> = v["breakdown"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            let x = b["value"].as_f64().unwrap();
            assert!((0.0..=1.0).contains(&x));
            assert!(b["detail"].is_string());
            b["key"].as_str().unwrap()
        })
        .collect();
    assert_eq!(
        keys,
        ["official", "surface", "slope", "tech", "forest", "urban", "traffic"]
    );
}

#[tokio::test]
async fn route_between_two_points_on_the_same_edge_is_direct() {
    let (status, v) = post(Some(graph()), two((LAT, 7.4001), (LAT, 7.4009))).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let d = v["distance_m"].as_f64().unwrap();
    assert!((50.0..70.0).contains(&d), "{d}");
}

#[tokio::test]
async fn off_network_start_is_422() {
    let (status, v) = post(Some(graph()), two((47.5, 8.0), (LAT, 7.402))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err(&v), "no trail near waypoint 1");
}

#[tokio::test]
async fn route_rejects_single_and_too_many_waypoints() {
    let p = json!({"lat":LAT,"lon":7.4});
    for n in [1, 21] {
        let (status, v) = post(Some(graph()), json!({"waypoints": vec![p.clone(); n]})).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(err(&v), "need 2-20 waypoints");
    }
}

#[tokio::test]
async fn blocked_start_is_422() {
    let mut body = two((LAT, 7.4), (LAT, 7.402));
    body["profile"] = json!({"exclude":[{"lat":LAT,"lon":7.4,"radius_m":500,"mode":"block"}]});
    let (status, v) = post(Some(graph()), body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err(&v), "waypoint 1 is blocked");
}

#[tokio::test]
async fn bad_weight_is_422() {
    let mut body = two((LAT, 7.4), (LAT, 7.402));
    body["profile"] = json!({"weights":{"slope":101.0}});
    let (status, v) = post(Some(graph()), body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err(&v), "weight out of range");
}

#[tokio::test]
async fn nan_or_out_of_range_coordinates_are_422() {
    let (status, v) = post(Some(graph()), two((91.0, 7.4), (LAT, 7.402))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err(&v), "invalid coordinates");
    let raw = r#"{"waypoints":[{"lat":1e999,"lon":7.4},{"lat":46.9,"lon":7.4}]}"#;
    let (status, v) = post_raw(Some(graph()), raw.into()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(v["error"].is_string());
}

#[tokio::test]
async fn malformed_json_is_422_json() {
    let (status, v) = post_raw(Some(graph()), "{not json".into()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(v["error"].is_string());
}

#[tokio::test]
async fn disconnected_waypoints_are_422() {
    let (status, v) = post(Some(graph()), two((LAT, 7.4), (46.95, 7.4005))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err(&v), "no path between waypoints");
}

#[tokio::test]
async fn identical_waypoints_are_422() {
    let (status, v) = post(Some(graph()), two((LAT, 7.4005), (LAT, 7.4005))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err(&v), "waypoints are too close together");
}

#[tokio::test]
async fn route_without_graph_is_503() {
    let (status, v) = post(None, two((LAT, 7.4), (LAT, 7.402))).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(err(&v), "no graph loaded");
}

/// A–B–F–(bent shortcut | detour over D)–C–E along `LAT`: the shortcut is cheaper. Only the
/// A–B and B–F edges touch B, so a waypoint at B is a vertex of any route through it.
fn detour_graph() -> GraphWriter {
    let mut w = GraphWriter::new(1_700_000_000);
    let pts = [
        (LAT, 7.4),
        (LAT, 7.401),
        (LAT, 7.4012),
        (46.901, 7.4015),
        (LAT, 7.402),
        (LAT, 7.403),
    ];
    let n: Vec<u32> = pts
        .iter()
        .map(|&(la, lo)| w.add_node(ll(la, lo), 500.0))
        .collect();
    let mut edge = |a: usize, b: usize, via: &[(f64, f64)], len: f32| {
        let line: Vec<_> = std::iter::once(pts[a])
            .chain(via.iter().copied())
            .chain([pts[b]])
            .map(|(la, lo)| (la, lo, 500.0))
            .collect();
        w.add_edge(n[a], n[b], attrs(len, 1), &line);
    };
    edge(0, 1, &[], 76.0);
    edge(1, 2, &[], 15.0);
    edge(2, 4, &[(46.8999, 7.4016)], 63.0);
    edge(2, 3, &[], 113.0);
    edge(3, 4, &[], 117.0);
    edge(4, 5, &[], 76.0);
    w
}

/// Blocks the bend of `detour_graph`'s shortcut, so routes take the detour over D.
fn block_shortcut() -> Value {
    json!({"exclude": [{"lat": 46.8999, "lon": 7.4016, "radius_m": 5, "mode": "block"}]})
}

fn pts(ps: &[(f64, f64)]) -> Value {
    json!(ps
        .iter()
        .map(|&(lat, lon)| json!({"lat": lat, "lon": lon}))
        .collect::<Vec<_>>())
}

fn coords(v: &Value) -> Vec<Value> {
    v["geometry"]["coordinates"].as_array().unwrap().clone()
}

#[tokio::test]
async fn keep_reuses_given_leg() {
    let (w0, w1, b, w3) = ((LAT, 7.4002), (LAT, 7.4005), (LAT, 7.401), (LAT, 7.4025));
    // The "old" route: a blocked shortcut sends its last leg B→W3 over D.
    let (s, old) = post(
        Some(detour_graph()),
        json!({"waypoints": pts(&[w0, w1, b, w3]), "profile": block_shortcut()}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{old}");
    let at_b = |c: &[Value]| c.iter().position(|c| c[0] == json!(7.401)).unwrap();
    let old = coords(&old);
    let leg2 = old[at_b(&old)..].to_vec();
    let kept: Vec<_> = leg2.iter().map(|c| json!([c[0], c[1]])).collect();
    // Only the middle via W1 moves; leg 2 (B→W3) is untouched.
    let moved = pts(&[w0, (LAT, 7.4007), b, w3]);
    let tail = |v: &Value| {
        let c = coords(v);
        c[at_b(&c)..].to_vec()
    };

    let (s, plain) = post(
        Some(detour_graph()),
        json!({"waypoints": moved, "keep": [null, null, null]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{plain}");
    assert_ne!(tail(&plain), leg2, "without keep the shortcut wins");

    let (s, v) = post(
        Some(detour_graph()),
        json!({"waypoints": moved, "keep": [null, null, kept]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(tail(&v), leg2);
}

/// The client's `waypointIndices` (web/src/routes/geo.ts): each interior waypoint at the nearest
/// vertex, searched forward from the previous one.
fn wp_indices(c: &[Value], wps: &[(f64, f64)]) -> Vec<usize> {
    let d = |c: &Value, (lat, lon): (f64, f64)| {
        (c[0].as_f64().unwrap() - lon).powi(2) + (c[1].as_f64().unwrap() - lat).powi(2)
    };
    let mut from = 0;
    wps.iter()
        .enumerate()
        .map(|(i, &p)| {
            if i == 0 {
                return 0;
            }
            if i == wps.len() - 1 {
                return c.len() - 1;
            }
            from = (from..c.len())
                .min_by(|&a, &b| d(&c[a], p).total_cmp(&d(&c[b], p)))
                .unwrap();
            from
        })
        .collect()
}

#[tokio::test]
async fn keep_holds_when_via_is_mid_edge_on_a_straight_route() {
    // W1 sits inside the A–B edge and the route runs straight through it. The route ends nearer
    // to W1 than any other vertex, so the client finds W1's leg only if W1 is a vertex (ADR 0030).
    let (a, w1, w3) = ((LAT, 7.4), (LAT, 7.4005), (LAT, 7.4025));
    // The "old" route: a blocked shortcut sends its leg W1→W3 over D.
    let old_wps = [a, w1, w3, (LAT, 7.4008)];
    let (s, old) = post(
        Some(detour_graph()),
        json!({"waypoints": pts(&old_wps), "profile": block_shortcut()}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{old}");
    let c = coords(&old);
    let i = wp_indices(&c, &old_wps);
    let leg = c[i[1]..=i[2]].to_vec();
    let kept: Vec<_> = leg.iter().map(|c| json!([c[0], c[1]])).collect();
    // The end moves; the leg W1→W3 is kept.
    let new_wps = [a, w1, w3, (LAT, 7.4007)];
    let (s, v) = post(
        Some(detour_graph()),
        json!({"waypoints": pts(&new_wps), "keep": [null, kept, null]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let c = coords(&v);
    let i = wp_indices(&c, &new_wps);
    assert_eq!(c[i[1]..=i[2]].to_vec(), leg);
}

#[tokio::test]
async fn keep_falls_back_when_polyline_off_graph() {
    let wps = pts(&[(LAT, 7.4003), (LAT, 7.4008), (LAT, 7.4025)]);
    let (_, plain) = post(Some(detour_graph()), json!({"waypoints": wps})).await;
    let far = json!([[7.42, LAT], [7.421, LAT]]);
    let (s, v) = post(
        Some(detour_graph()),
        json!({"waypoints": wps, "keep": [null, far]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v, plain);
}

#[tokio::test]
async fn keep_wrong_length_is_422() {
    let wps = pts(&[(LAT, 7.4003), (LAT, 7.4008), (LAT, 7.4025)]);
    let (s, v) = post(
        Some(detour_graph()),
        json!({"waypoints": wps, "keep": [null]}),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err(&v), "keep must have one entry per leg");
}

#[tokio::test]
async fn keep_too_many_points_is_422() {
    let wps = pts(&[(LAT, 7.4003), (LAT, 7.4008), (LAT, 7.4025)]);
    let half = json!(vec![[7.4, LAT]; 25_001]);
    let (s, v) = post(
        Some(detour_graph()),
        json!({"waypoints": wps, "keep": [half, half]}),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err(&v), "keep too large");
}

#[tokio::test]
async fn generate_returns_loops_with_waypoints() {
    let body = json!({"start":{"lat":LAT,"lon":7.4005},"distance_m":500,"profile":{},"count":3,
        "climb":{"target_m":null,"strictness":0.6}});
    let (status, v) = generate(Some(graph()), body).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let routes = v["routes"].as_array().unwrap();
    assert!(!routes.is_empty() && routes.len() <= 3);
    for r in routes {
        assert!(r["waypoints"].as_array().unwrap().len() >= 3);
        assert!(r["distance_met"].as_bool().is_some());
        let cp = r["climb_pressure"].as_f64().unwrap();
        assert!((0.0..=0.6 + 1e-6).contains(&cp), "{cp}");
        assert!(r["geometry"]["coordinates"].as_array().unwrap().len() >= 2);
    }
    // Best score first, ids in that order (ADR 0115).
    for (i, w) in routes.windows(2).enumerate() {
        assert!(
            w[0]["score"].as_f64() >= w[1]["score"].as_f64(),
            "{} before {}",
            w[0]["score"],
            w[1]["score"]
        );
        assert_eq!(w[0]["id"], format!("loop-{i}"));
    }
}

#[tokio::test]
async fn generate_off_network_start_is_422() {
    let body = json!({"start":{"lat":47.5,"lon":8.5},"distance_m":5000});
    let (status, v) = generate(Some(graph()), body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(err(&v).contains("no trail"));
}

#[tokio::test]
async fn generate_rejects_bad_distance_and_count() {
    for body in [
        json!({"start":{"lat":LAT,"lon":7.4005},"distance_m":100}),
        json!({"start":{"lat":LAT,"lon":7.4005},"distance_m":90000}),
        json!({"start":{"lat":LAT,"lon":7.4005},"distance_m":5000,"count":0}),
        json!({"start":{"lat":LAT,"lon":7.4005},"distance_m":5000,"climb":{"target_m":-5,"strictness":0.5}}),
        json!({"start":{"lat":LAT,"lon":7.4005},"distance_m":5000,"climb":{"strictness":1.5}}),
    ] {
        let (status, _) = generate(Some(graph()), body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
}

#[tokio::test]
async fn generate_without_graph_is_503() {
    let body = json!({"start":{"lat":LAT,"lon":7.4005},"distance_m":5000});
    let (status, _) = generate(None, body).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn route_carries_in_tlm_per_vertex() {
    let (status, v) = post(Some(graph()), two((LAT, 7.4), (LAT, 7.402))).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let n = v["geometry"]["coordinates"].as_array().unwrap().len();
    let tlm: Vec<bool> = v["in_tlm"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b.as_bool().unwrap())
        .collect();
    assert_eq!(tlm.len(), n);
    // Vertex 0 starts the flagged edge; the rest lie on the unflagged one.
    assert_eq!(tlm, [true, false, false]);
}

#[tokio::test]
async fn route_carries_surface_per_vertex() {
    let (status, v) = post(Some(graph()), two((LAT, 7.4), (LAT, 7.402))).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let n = v["geometry"]["coordinates"].as_array().unwrap().len();
    let s: Vec<u64> = v["surface"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap())
        .collect();
    assert_eq!(s.len(), n);
    assert_eq!(s[0], Surface::Dirt as u64);
    assert_eq!(s[1], s[2]);
    assert_ne!(s[1], s[0]);
}

#[tokio::test]
async fn route_carries_cost_per_meter_per_vertex() {
    let plain = two((LAT, 7.4), (LAT, 7.402));
    let (status, v) = post(Some(graph()), plain.clone()).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let n = v["geometry"]["coordinates"].as_array().unwrap().len();
    let cost: Vec<f64> = v["cost_per_m"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_f64().unwrap())
        .collect();
    assert_eq!(cost.len(), n);
    assert!(cost.iter().all(|&c| c > 0.0), "{cost:?}");

    // A penalize marker over the whole route multiplies every vertex by the exclusion penalty.
    let mut marked = plain;
    marked["profile"] =
        json!({"exclude":[{"lat":LAT,"lon":7.401,"radius_m":5000,"mode":"penalize"}]});
    let (_, m) = post(Some(graph()), marked).await;
    let mc: Vec<f64> = m["cost_per_m"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_f64().unwrap())
        .collect();
    assert!(
        (mc[0] / cost[0] - 5.0).abs() < 1e-3,
        "{} vs {}",
        mc[0],
        cost[0]
    );
}

#[tokio::test]
async fn route_carries_per_stretch_term_ratios() {
    let (status, v) = post(Some(graph()), two((LAT, 7.4), (LAT, 7.402))).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let n = v["geometry"]["coordinates"].as_array().unwrap().len() as u64;
    let terms = v["terms"].as_array().unwrap();
    assert!(!terms.is_empty());
    assert_eq!(terms[0]["i"], 0);
    let mut prev = None;
    for t in terms {
        let i = t["i"].as_u64().unwrap();
        assert!(
            i < n && prev.is_none_or(|p| i > p),
            "starts must increase: {terms:?}"
        );
        prev = Some(i);
        for k in [
            "official", "surface", "slope", "tech", "forest", "urban", "traffic",
        ] {
            // Each term relative to the best factor the weights allow: 1 is ideal, never below.
            assert!(t[k].as_f64().unwrap() >= 0.999, "{k} in {t}");
        }
    }
}

#[tokio::test]
async fn climb_target_adds_an_elevation_bar_that_counts_in_the_score() {
    let plain = two((LAT, 7.4), (LAT, 7.402));
    let (_, a) = post(Some(graph()), plain.clone()).await;
    assert!(
        a["breakdown"]
            .as_array()
            .unwrap()
            .iter()
            .all(|b| b["key"] != "climb"),
        "no target, no bar"
    );

    let mut with = plain;
    with["climb_target_m"] = json!(500.0);
    let (status, b) = post(Some(graph()), with).await;
    assert_eq!(status, StatusCode::OK, "{b}");
    let bars = b["breakdown"].as_array().unwrap();
    assert_eq!(bars[0]["key"], "climb", "elevation leads the bars");
    let c = bars[0]["value"].as_f64().unwrap();
    let climb = b["climb_m"].as_f64().unwrap();
    assert!(
        (c - climb.clamp(1.0, 500.0) / climb.max(500.0)).abs() < 1e-6,
        "{c} for {climb} m of 500"
    );
    // ADR 0120, 0129: score = 100 · (preference · climb match)^(1/8): a missed target lowers it.
    let pref = b["stats"]["preference"].as_f64().unwrap();
    assert!(
        (b["score"].as_f64().unwrap() - 100.0 * (pref * c).powf(1.0 / 8.0)).abs() < 0.05,
        "{b}"
    );
    assert!(b["score"].as_f64().unwrap() < a["score"].as_f64().unwrap());
}

#[tokio::test]
async fn score_is_how_close_the_loop_gets_to_the_best_the_weights_allow() {
    // ADR 0120, 0129: 100 · preference^(1/7); preference is 1 when every meter is as good as it gets, and
    // all weights off makes every meter ideal.
    for w in [
        json!({}),
        json!({"urban": 4.0, "official": 0.0}),
        json!({"slope": 0.0, "surface": 0.0, "tech": 0.0, "official": 0.0, "forest": 0.0, "urban": 0.0, "traffic": 0.0}),
    ] {
        let mut body = two((LAT, 7.4), (LAT, 7.402));
        body["profile"] = json!({ "weights": w });
        let (status, v) = post(Some(graph()), body).await;
        assert_eq!(status, StatusCode::OK, "{v}");
        let (s, pref) = (
            v["score"].as_f64().unwrap(),
            v["stats"]["preference"].as_f64().unwrap(),
        );
        assert!((0.0..=1.0).contains(&pref), "{pref}");
        assert!(
            (s - 100.0 * pref.powf(1.0 / 7.0)).abs() < 0.05,
            "{s} for {w}: {v}"
        );
    }
    let mut off = two((LAT, 7.4), (LAT, 7.402));
    off["profile"] = json!({"weights": {"slope": 0.0, "surface": 0.0, "tech": 0.0, "official": 0.0, "forest": 0.0, "urban": 0.0, "traffic": 0.0}});
    assert!((post(Some(graph()), off).await.1["score"].as_f64().unwrap() - 100.0).abs() < 0.05);
}

#[tokio::test]
async fn share_link_page_carries_a_link_preview() {
    let t = router(Some(graph()));
    let dir = t._tmp.path();
    std::fs::write(
        dir.join("index.html"),
        "<html><head><title>ayoo</title></head></html>",
    )
    .unwrap();
    let page = |uri: &'static str| {
        let app = t.router.clone();
        async move {
            let res = app
                .oneshot(
                    Request::get(uri)
                        .header("host", "ayoo.test")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
        }
    };
    let html = page("/?s=46.9,7.4005&d=0.5&c=max&t=0.6&x=3&v=0").await;
    assert!(
        html.contains(r#"property="og:title" content="Loop A · 0."#),
        "{html}"
    );
    assert!(
        html.contains(r#"content="http://ayoo.test/api/og.jpg?s=46.9,7.4005&amp;d=0.5"#),
        "{html}"
    );
    let html = page("/?s=46.9,7.4&e=46.9,7.402&d=0.6&c=max&t=0.6&x=3&v=0").await;
    assert!(html.contains(r#"content="Route A · 0."#), "{html}");
    assert!(html.contains("A trail-running route on ayoo"), "{html}");
    assert!(!page("/").await.contains("og:title"));
    assert!(!page("/?s=nonsense").await.contains("og:title"));
}

#[tokio::test]
async fn generate_ab_ends_at_the_last_stop() {
    let (s, v) = generate(Some(graph()), json!({"start": {"lat": 46.9, "lon": 7.4}, "stops": [{"lat": 46.9, "lon": 7.402}], "distance_m": 600})).await;
    assert_eq!(s, StatusCode::OK);
    let wps = v["routes"][0]["waypoints"].as_array().unwrap();
    assert_eq!(wps.last().unwrap()["lon"], json!(7.402));
}

#[tokio::test]
async fn generate_ab_too_short_names_the_minimum() {
    // Four back-and-forth legs of ~152 m: direct ~608 m, over 500 m × 1.1.
    let (s, v) = generate(Some(graph()), json!({"start": {"lat": 46.9, "lon": 7.4}, "stops": [{"lat": 46.9, "lon": 7.402}, {"lat": 46.9, "lon": 7.4}, {"lat": 46.9, "lon": 7.402}, {"lat": 46.9, "lon": 7.4}], "distance_m": 500})).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(err(&v).contains("need at least"));
    // With a must-pass area the message names both.
    let (_, v) = generate(Some(graph()), json!({"start": {"lat": 46.9, "lon": 7.4}, "stops": [{"lat": 46.9, "lon": 7.402}, {"lat": 46.9, "lon": 7.4}, {"lat": 46.9, "lon": 7.402}, {"lat": 46.9, "lon": 7.4}], "distance_m": 500, "profile": {"exclude": [{"lat": 46.9, "lon": 7.401, "radius_m": 30, "mode": "must"}]}})).await;
    assert!(
        err(&v).starts_with("these stops and must-pass areas need at least"),
        "{}",
        err(&v)
    );
}

#[tokio::test]
async fn generate_ab_rejects_too_many_stops_and_names_off_network_stop() {
    let p = json!({"lat": 46.9, "lon": 7.402});
    let (s, v) = generate(Some(graph()), json!({"start": {"lat": 46.9, "lon": 7.4}, "stops": vec![p.clone(); 9], "distance_m": 5000})).await;
    assert_eq!(
        (s, err(&v)),
        (StatusCode::UNPROCESSABLE_ENTITY, "too many stops")
    );
    let (_, v) = generate(Some(graph()), json!({"start": {"lat": 46.9, "lon": 7.4}, "stops": [p, {"lat": 47.5, "lon": 8.0}], "distance_m": 5000})).await;
    assert_eq!(err(&v), "no trail near the finish");
}

#[tokio::test]
async fn tile_merges_countries() {
    // z=10 tile 536/359 (eastern CH): one grid on each side of its middle meridian.
    let (z, x, y) = (10u8, 536u32, 359u32);
    let n = f64::from(1u32 << z);
    let lon = |px: f64| (f64::from(x) + px / 256.0) / n * 360.0 - 180.0;
    let lat = |py: f64| {
        (std::f64::consts::PI * (1.0 - 2.0 * (f64::from(y) + py / 256.0) / n))
            .sinh()
            .atan()
            .to_degrees()
    };
    let grid = |w_px: f64, e_px: f64| {
        let crs = trail_calc::crs::Crs::Lv95;
        let corners = [(lat(0.0), lon(w_px)), (lat(256.0), lon(e_px))];
        let (e0, n0) = crs.fwd(corners[0].0, corners[0].1);
        let (e1, n1) = crs.fwd(corners[1].0, corners[1].1);
        let cell = 500.0;
        let (w, h) = (((e1 - e0) / cell) as usize, ((n0 - n1) / cell) as usize);
        Some(Arc::new(ViewGrid {
            crs,
            e0,
            n0,
            cell,
            w,
            h,
            v: GridBytes::Owned(vec![200; w * h]),
        }))
    };
    let country = |code: &str, view: Option<Arc<ViewGrid>>| Country {
        code: code.into(),
        bbox: Bbox {
            min_lat: 46.9,
            min_lon: 7.4,
            max_lat: 47.0,
            max_lon: 7.5,
        },
        osm_date: 0,
        polygons: geo::MultiPolygon(vec![]),
        view,
        town: None,
        roads: None,
        transit: LazyTransit::from_path(std::path::PathBuf::from("/nonexistent")),
    };
    let world_with = |countries| {
        app(ServerConfig {
            static_dir: std::env::temp_dir(),
            world: Arc::new(World {
                cells: std::env::temp_dir().join("cells"),
                countries,
            }),
            windy_key: None,
        })
    };
    let res = world_with(vec![
        country("a", grid(5.0, 110.0)),
        country("b", grid(146.0, 251.0)),
    ])
    .oneshot(
        Request::get(format!("/api/tiles/view/{z}/{x}/{y}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let png = res.into_body().collect().await.unwrap().to_bytes();
    let mut dec = png::Decoder::new(std::io::Cursor::new(png.to_vec()))
        .read_info()
        .unwrap();
    let mut rgba = vec![0; dec.output_buffer_size()];
    dec.next_frame(&mut rgba).unwrap();
    let alpha = |px: usize, py: usize| rgba[(py * 256 + px) * 4 + 3];
    assert!(alpha(40, 128) > 0 && alpha(215, 128) > 0);
    assert_eq!(alpha(128, 128), 0, "the gap between the grids stays empty");
    // Neither country has town data: 404.
    let res = world_with(vec![country("a", None), country("b", None)])
        .oneshot(
            Request::get(format!("/api/tiles/town/{z}/{x}/{y}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

mod world_tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use trail_calc::crs::Crs;
    use trail_calc::import::{import_region, CountryMeta, ImportConfig, RegionSpec};
    use trail_calc::transit::Transit;
    use trail_calc::world::World;

    fn spec(code: &str, label: [u8; 2], osm: &str) -> RegionSpec {
        RegionSpec {
            code: code.to_string(),
            labels: vec![label],
            osm: PathBuf::from("tests/fixtures").join(osm),
            clip_bbox: None,
            crs: Crs::Lv95,
        }
    }

    fn write_asc(dir: &Path) -> PathBuf {
        let p = dir.join("flat.asc");
        std::fs::write(
            &p,
            "ncols 2\nnrows 2\nxllcorner 2700000\nyllcorner 1200000\ncellsize 50000\n\
             NODATA_value -9999\n700 700\n700 700\n",
        )
        .unwrap();
        p
    }

    fn build_ab_world() -> (tempfile::TempDir, Arc<World>) {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let asc = write_asc(tmp.path());
        let aa = spec("aa", *b"AA", "two_countries_a.osm");
        let bb = spec("bb", *b"BB", "two_countries_b.osm");
        for r in [aa.clone(), bb.clone()] {
            import_region(&ImportConfig {
                data_dir: data.clone(),
                region: r,
                regions: vec![aa.clone(), bb.clone()],
                countries_geojson: PathBuf::from("tests/fixtures/countries.geojson"),
                alti3d: None,
                glo30: None,
                asc: Some(asc.clone()),
                official: None,
                tlm: None,
                force: true,
                rebuild_view: false,
            })
            .unwrap();
        }
        let world = Arc::new(World::open(&data).unwrap());
        (tmp, world)
    }

    fn world_app(world: Arc<World>) -> axum::Router {
        app(ServerConfig {
            static_dir: std::env::temp_dir(),
            world,
            windy_key: None,
        })
    }

    #[tokio::test]
    async fn generate_returns_loops() {
        let (_tmp, world) = build_ab_world();
        let body = json!({
            "start": {"lat": 47.301, "lon": 9.095},
            "distance_m": 1500,
            "profile": {},
            "count": 3
        });
        let req = Request::post("/api/generate")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let (status, v) = send(world_app(world), req).await;
        assert_eq!(status, StatusCode::OK, "{v}");
        assert!(!v["routes"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn route_across_country_border() {
        let (_tmp, world) = build_ab_world();
        // A->B from AA (lon 9.085) across the border (lon 9.1) into BB (lon 9.117).
        let body = json!({
            "start": {"lat": 47.301, "lon": 9.085},
            "stops": [{"lat": 47.301, "lon": 9.117}],
            "distance_m": 3000,
            "profile": {}
        });
        let req = Request::post("/api/generate")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let (status, v) = send(world_app(world.clone()), req).await;
        assert_eq!(status, StatusCode::OK, "{v}");
        assert!(!v["routes"].as_array().unwrap().is_empty());

        // Direct /api/route across the border also succeeds.
        let req = Request::post("/api/route")
            .header("content-type", "application/json")
            .body(Body::from(
                two((47.301, 9.085), (47.301, 9.117)).to_string(),
            ))
            .unwrap();
        let (status, v) = send(world_app(world.clone()), req).await;
        assert_eq!(status, StatusCode::OK, "{v}");
        assert!(v["distance_m"].as_f64().unwrap() > 1000.0);

        // /api/route with waypoints > 100 km apart gives 422 "waypoints too far apart".
        let req = Request::post("/api/route")
            .header("content-type", "application/json")
            .body(Body::from(two((47.301, 9.085), (48.5, 9.117)).to_string()))
            .unwrap();
        let (status, v) = send(world_app(world.clone()), req).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{v}");
        assert_eq!(err(&v), "waypoints too far apart");

        // Multi-stop A->B with stops > 100 km apart gives 422, not NaN/500.
        let far = json!({
            "start": {"lat": 47.301, "lon": 9.085},
            "stops": [
                {"lat": 47.301, "lon": 9.117},
                {"lat": 48.5, "lon": 9.117}
            ],
            "distance_m": 5000,
            "profile": {}
        });
        let req = Request::post("/api/generate")
            .header("content-type", "application/json")
            .body(Body::from(far.to_string()))
            .unwrap();
        let (status, v) = send(world_app(world.clone()), req).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{v}");

        // Multi-stop A->B within 100 km but distance_m < |p_i - p_{i+1}| clamps ellipse without NaN.
        let short_budget = json!({
            "start": {"lat": 47.301, "lon": 9.085},
            "stops": [
                {"lat": 47.301, "lon": 9.117},
                {"lat": 47.6, "lon": 9.117}
            ],
            "distance_m": 500,
            "profile": {}
        });
        let req = Request::post("/api/generate")
            .header("content-type", "application/json")
            .body(Body::from(short_budget.to_string()))
            .unwrap();
        let (status, v) = send(world_app(world), req).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{v}");
    }

    #[tokio::test]
    async fn start_in_uncovered_country_is_422() {
        let (_tmp, world) = build_ab_world();
        let body = json!({
            "start": {"lat": 48.5, "lon": 7.7},
            "distance_m": 5000,
            "profile": {}
        });
        let req = Request::post("/api/generate")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let (status, v) = send(world_app(world), req).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{v}");
    }

    #[tokio::test]
    async fn no_cells_is_503() {
        for with_meta in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            if with_meta {
                let dir = tmp.path().join("aa");
                std::fs::create_dir_all(&dir).unwrap();
                let meta = CountryMeta {
                    code: "aa".into(),
                    bbox: trail_calc::graph::Bbox {
                        min_lat: 47.1,
                        min_lon: 8.6,
                        max_lat: 47.5,
                        max_lon: 9.1,
                    },
                    osm_date: 1_700_000_000,
                    labels: vec!["AA".into()],
                    polygons: vec![],
                };
                std::fs::write(dir.join("meta.json"), serde_json::to_vec(&meta).unwrap()).unwrap();
            }
            let world = Arc::new(World::open(tmp.path()).unwrap());
            let app = world_app(world);
            let (_, h) = send(
                app.clone(),
                Request::get("/api/health").body(Body::empty()).unwrap(),
            )
            .await;
            assert!(h["countries"].as_array().unwrap().is_empty(), "{h}");
            assert!(h["bbox"].is_null(), "{h}");

            let req = Request::post("/api/generate")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"start": {"lat": 47.3, "lon": 9.1}, "distance_m": 5000}).to_string(),
                ))
                .unwrap();
            let (status, _) = send(app, req).await;
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        }
    }

    #[tokio::test]
    async fn low_zoom_tile_is_204() {
        let (_tmp, world) = build_ab_world();
        // `town.bin` exists from import_region.
        let app = world_app(world);
        let res = app
            .clone()
            .oneshot(
                Request::get("/api/tiles/town/8/134/89")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NO_CONTENT);

        let res = app
            .oneshot(
                Request::get("/api/tiles/nope/1/0/0")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn health_lists_countries() {
        let (_tmp, world) = build_ab_world();
        let (status, v) = send(
            world_app(world),
            Request::get("/api/health").body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let countries = v["countries"].as_array().unwrap();
        let codes: Vec<_> = countries
            .iter()
            .map(|c| c["code"].as_str().unwrap())
            .collect();
        assert_eq!(codes, ["aa", "bb"]);
        for c in countries {
            assert!(c["bbox"]["min_lat"].is_number());
            assert!(c["view"].is_boolean());
            let d = c["osm_date"].as_str().unwrap();
            assert_eq!(d.len(), 10, "ISO YYYY-MM-DD: {d}");
            assert_eq!(&d[4..5], "-");
            assert_eq!(&d[7..8], "-");
        }
    }

    #[test]
    fn transit_for_picks_by_polygon_not_bbox() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        std::fs::create_dir_all(data.join("cells")).unwrap();

        // Country A has two disjoint squares at SW and NE -> bbox covers (47.3, 8.3).
        // Country B sits inside that gap at (47.25..47.35, 8.25..8.35).
        let square = |x0: f64, y0: f64, x1: f64, y1: f64| {
            vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]]
        };
        let meta_a = CountryMeta {
            code: "aa".into(),
            bbox: trail_calc::graph::Bbox {
                min_lat: 47.0,
                min_lon: 8.0,
                max_lat: 47.6,
                max_lon: 8.6,
            },
            osm_date: 1_700_000_000,
            labels: vec!["AA".into()],
            polygons: vec![square(8.0, 47.0, 8.2, 47.2), square(8.4, 47.4, 8.6, 47.6)],
        };
        let meta_b = CountryMeta {
            code: "bb".into(),
            bbox: trail_calc::graph::Bbox {
                min_lat: 47.25,
                min_lon: 8.25,
                max_lat: 47.35,
                max_lon: 8.35,
            },
            osm_date: 1_700_000_000,
            labels: vec!["BB".into()],
            polygons: vec![square(8.25, 47.25, 8.35, 47.35)],
        };
        std::fs::create_dir_all(data.join("aa")).unwrap();
        std::fs::create_dir_all(data.join("bb")).unwrap();
        std::fs::write(
            data.join("aa/meta.json"),
            serde_json::to_vec(&meta_a).unwrap(),
        )
        .unwrap();
        std::fs::write(
            data.join("bb/meta.json"),
            serde_json::to_vec(&meta_b).unwrap(),
        )
        .unwrap();

        let gtfs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gtfs");
        let mut t_a = Transit::build(&gtfs, None).unwrap();
        t_a.date = 20261212;
        t_a.write(&data.join("aa/transit.bin")).unwrap();
        let mut t_b = Transit::build(&gtfs, None).unwrap();
        t_b.date = 20261219;
        t_b.write(&data.join("bb/transit.bin")).unwrap();

        let world = World::open(data).unwrap();
        assert!(world.has_transit());
        // Point inside B (and inside A's bbox, outside A's polygon): must pick B.
        let picked = world.transit_for(ll(47.3, 8.3)).unwrap();
        assert_eq!(picked.date, 20261219);
        // Point inside A: picks A.
        assert_eq!(world.transit_for(ll(47.1, 8.1)).unwrap().date, 20261212);
        // Point outside both polygons (inside A's bbox): None.
        assert!(world.transit_for(ll(47.5, 8.1)).is_none());
    }
}

#[tokio::test]
async fn dropped_generate_and_route_requests_unwind_and_allow_next_request() {
    let t = router(Some(graph()));
    let gen_req = || {
        Request::post("/api/generate")
            .header("content-type", "application/json")
            .body(Body::from(
                json!({
                    "start": {"lat": 46.9, "lon": 7.4},
                    "stops": [{"lat": 46.9, "lon": 7.402}],
                    "distance_m": 600
                })
                .to_string(),
            ))
            .unwrap()
    };
    // Poll once and immediately drop the future to trigger CancelGuard on Axum handler drop.
    {
        let mut fut = Box::pin(t.router.clone().oneshot(gen_req()));
        let _ = tokio::time::timeout(std::time::Duration::from_nanos(1), &mut fut).await;
        drop(fut);
    }
    let route_req = Request::post("/api/route")
        .header("content-type", "application/json")
        .body(Body::from(two((46.9, 7.4), (46.9, 7.402)).to_string()))
        .unwrap();
    {
        let mut fut = Box::pin(t.router.clone().oneshot(route_req));
        let _ = tokio::time::timeout(std::time::Duration::from_nanos(1), &mut fut).await;
        drop(fut);
    }
    // Subsequent requests still acquire permits and succeed.
    let (s1, v1) = send(t.router.clone(), gen_req()).await;
    assert_eq!(s1, StatusCode::OK, "{v1}");
    let route_req2 = Request::post("/api/route")
        .header("content-type", "application/json")
        .body(Body::from(two((46.9, 7.4), (46.9, 7.402)).to_string()))
        .unwrap();
    let (s2, v2) = send(t.router, route_req2).await;
    assert_eq!(s2, StatusCode::OK, "{v2}");
}

#[tokio::test]
async fn coverage_merges_the_countries_into_one_shape_without_inner_borders() {
    use geo::{polygon, MultiPolygon};
    // Two squares sharing the edge lon 8; the first has a hole (an uncovered enclave).
    let west = polygon!(
        exterior: [(x: 7.0, y: 46.0), (x: 8.0, y: 46.0), (x: 8.0, y: 47.0), (x: 7.0, y: 47.0)],
        interiors: [[(x: 7.4, y: 46.4), (x: 7.6, y: 46.4), (x: 7.6, y: 46.6), (x: 7.4, y: 46.6)]],
    );
    let east = polygon![(x: 8.0, y: 46.0), (x: 9.0, y: 46.0), (x: 9.0, y: 47.0), (x: 8.0, y: 47.0)];
    // Only "bb" has a timetable file (its contents are never read here).
    let timetable = tempfile::NamedTempFile::new().unwrap();
    let country = |code: &str, polygons| Country {
        code: code.into(),
        bbox: Bbox {
            min_lat: 46.0,
            min_lon: 7.0,
            max_lat: 47.0,
            max_lon: 9.0,
        },
        osm_date: 0,
        polygons,
        view: None,
        town: None,
        roads: None,
        transit: LazyTransit::from_path(if code == "bb" {
            timetable.path().to_path_buf()
        } else {
            std::path::PathBuf::from("/nonexistent")
        }),
    };
    let app = app(ServerConfig {
        static_dir: std::env::temp_dir(),
        world: Arc::new(World {
            cells: std::env::temp_dir().join("cells"),
            countries: vec![
                country("aa", MultiPolygon(vec![west])),
                country("bb", MultiPolygon(vec![east])),
                country("cc", MultiPolygon(vec![])),
            ],
        }),
        windy_key: None,
    });
    let (status, v) = send(
        app,
        Request::get("/api/coverage").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(v["type"], "FeatureCollection");
    let kinds: Vec<&str> = v["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["properties"]["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["routing", "transit"]);
    let transit = v["features"][1]["geometry"]["coordinates"]
        .as_array()
        .unwrap();
    assert_eq!(transit.len(), 1, "only bb has a timetable");
    assert!(
        transit[0][0]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| (8.0..=9.0).contains(&c[0].as_f64().unwrap())),
        "the transit area is bb alone"
    );
    let v = &v["features"][0];
    assert_eq!(v["geometry"]["type"], "MultiPolygon");
    let polys = v["geometry"]["coordinates"].as_array().unwrap();
    assert_eq!(polys.len(), 1, "adjacent countries merge into one polygon");
    let rings = polys[0].as_array().unwrap();
    assert_eq!(rings.len(), 2, "outer ring plus the enclave");
    let xs: Vec<f64> = rings[0]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c[0].as_f64().unwrap())
        .collect();
    let (lo, hi) = xs
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), &x| (a.min(x), b.max(x)));
    assert_eq!((lo, hi), (7.0, 9.0));
    // The shared edge is gone: no outer-ring vertex lies on lon 8 strictly inside the square.
    let inner = rings[0].as_array().unwrap().iter().any(|c| {
        let (x, y) = (c[0].as_f64().unwrap(), c[1].as_f64().unwrap());
        (x - 8.0).abs() < 1e-9 && y > 46.0 && y < 47.0
    });
    assert!(!inner);
}
