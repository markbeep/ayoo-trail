use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use std::path::PathBuf;
use std::sync::Arc;
use tower::ServiceExt;
use trail_calc::graph::Bbox;
use trail_calc::server::{app, ServerConfig};
use trail_calc::transit::LazyTransit;
use trail_calc::world::{Country, World};

fn config(static_dir: PathBuf) -> ServerConfig {
    let cells = static_dir.join("cells");
    ServerConfig {
        static_dir,
        world: Arc::new(World {
            cells,
            countries: Vec::new(),
        }),
        windy_key: None,
    }
}

/// `config` with one country covering (46.9..47.1, 7.9..8.4), set up by `f`.
fn with_country(f: impl FnOnce(&mut Country)) -> ServerConfig {
    let static_dir = fixture_dist();
    let poly = geo::Polygon::new(
        geo::LineString::from(vec![
            (7.9, 46.9),
            (8.4, 46.9),
            (8.4, 47.1),
            (7.9, 47.1),
            (7.9, 46.9),
        ]),
        vec![],
    );
    let mut c = Country {
        code: "ch".into(),
        bbox: Bbox {
            min_lat: 46.9,
            min_lon: 7.9,
            max_lat: 47.1,
            max_lon: 8.4,
        },
        osm_date: 0,
        polygons: geo::MultiPolygon(vec![poly]),
        view: None,
        town: None,
        roads: None,
        transit: LazyTransit::from_path(static_dir.join("missing-transit.bin")),
    };
    f(&mut c);
    ServerConfig {
        world: Arc::new(World {
            cells: static_dir.join("cells"),
            countries: vec![c],
        }),
        ..config(static_dir)
    }
}

fn fixture_dist() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trail-calc-dist-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("index.html"), "<!doctype html><title>ayoo</title>").unwrap();
    std::fs::write(dir.join("assets/app.js"), "console.log(1)").unwrap();
    dir
}

async fn get(app: axum::Router, uri: &str) -> (StatusCode, String) {
    let res = app
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test]
async fn health_reports_ok_without_a_graph() {
    let (status, body) = get(app(config(fixture_dist())), "/api/health").await;
    assert_eq!(status, StatusCode::OK);
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["status"], "ok");
    assert!(json["graph_date"].is_null());
}

#[tokio::test]
async fn unknown_api_path_is_404_not_the_client() {
    let (status, _) = get(app(config(fixture_dist())), "/api/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn serves_static_assets() {
    let (status, body) = get(app(config(fixture_dist())), "/assets/app.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "console.log(1)");
}

#[tokio::test]
async fn unknown_client_path_falls_back_to_index() {
    let (status, body) = get(app(config(fixture_dist())), "/some/deep/link").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("<title>ayoo</title>"));
}

#[tokio::test]
async fn view_tiles_are_png_inside_the_grid_204_outside_and_404_without_view() {
    use std::sync::Arc;
    use trail_calc::import::ch1903::wgs84_to_lv95;
    use trail_calc::view::{GridBytes, ViewGrid};
    let (e, n) = wgs84_to_lv95(47.3, 9.09);
    let grid = ViewGrid {
        crs: trail_calc::crs::Crs::Lv95,
        e0: e - 5000.0,
        n0: n + 5000.0,
        cell: 100.0,
        w: 100,
        h: 100,
        v: GridBytes::Owned(vec![200; 10_000]),
    };
    let with = || app(with_country(|c| c.view = Some(Arc::new(grid.clone()))));
    let res = with()
        .oneshot(
            Request::get("/api/tiles/view/12/2151/1435")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["content-type"], "image/png");
    assert_eq!(
        get(with(), "/api/tiles/view/12/0/0").await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        get(with(), "/api/tiles/view/12/9999/0").await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        get(app(config(fixture_dist())), "/api/tiles/view/12/2151/1435")
            .await
            .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn heat_tiles_serve_per_layer_and_404_when_missing() {
    use std::sync::Arc;
    use trail_calc::import::ch1903::wgs84_to_lv95;
    use trail_calc::view::{GridBytes, ViewGrid};
    let (e, n) = wgs84_to_lv95(47.3, 9.09);
    let grid = ViewGrid {
        crs: trail_calc::crs::Crs::Lv95,
        e0: e - 5000.0,
        n0: n + 5000.0,
        cell: 100.0,
        w: 100,
        h: 100,
        v: GridBytes::Owned(vec![200; 10_000]),
    };
    let with = || app(with_country(|c| c.town = Some(Arc::new(grid.clone()))));
    let res = with()
        .oneshot(
            Request::get("/api/tiles/town/12/2151/1435")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["content-type"], "image/png");
    assert_eq!(
        get(with(), "/api/tiles/town/12/0/0").await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        get(with(), "/api/tiles/roads/12/2151/1435").await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        get(with(), "/api/tiles/nope/1/0/0").await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn webcams_without_a_key_are_503_and_bad_bboxes_422() {
    assert_eq!(
        get(
            app(config(fixture_dist())),
            "/api/webcams?bbox=47.33,9.12,47.27,9.04"
        )
        .await
        .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let with_key = app(ServerConfig {
        windy_key: Some("k".into()),
        ..config(fixture_dist())
    });
    assert_eq!(
        get(with_key, "/api/webcams?bbox=48,12,46,8").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

async fn post_travel(
    app: axum::Router,
    body: serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    let res = app
        .oneshot(
            Request::post("/api/travel")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = res.status();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null),
    )
}

fn with_transit() -> ServerConfig {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gtfs");
    let t = trail_calc::transit::Transit::build(&dir, None).unwrap();
    with_country(|c| c.transit = LazyTransit::from_loaded(Arc::new(t)))
}

#[tokio::test]
async fn travel_is_503_without_transit_data() {
    let body = serde_json::json!({"origins": [{"lat": 47.0, "lon": 8.0, "minutes": 60}]});
    let (status, _) = post_travel(app(config(fixture_dist())), body).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn travel_rejects_bad_budgets_and_too_many_origins() {
    let one = |m: u32| serde_json::json!({"lat": 47.0, "lon": 8.0, "minutes": m});
    for origins in [vec![one(5)], vec![one(241)], vec![one(60); 9], vec![]] {
        let (status, _) = post_travel(
            app(with_transit()),
            serde_json::json!({ "origins": origins }),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
}

#[tokio::test]
async fn travel_returns_reached_stops_per_origin() {
    let body = serde_json::json!({"origins": [
        {"lat": 47.0, "lon": 8.0, "minutes": 30},
        {"lat": 47.0, "lon": 8.3, "minutes": 10}
    ]});
    let (status, json) = post_travel(app(with_transit()), body).await;
    assert_eq!(status, StatusCode::OK);
    let lists: Vec<Vec<[f64; 3]>> = serde_json::from_value(json["origins"].clone()).unwrap();
    assert_eq!(lists.len(), 2);
    assert_eq!(lists[0][0], [8.0, 47.0, 0.0]);
    assert!(lists[0].len() > 1 && lists[0].iter().all(|s| s[2] <= 1800.0));
}

#[tokio::test]
async fn travel_is_gzipped_when_the_client_accepts_it() {
    let body = serde_json::json!({"origins": [{"lat": 47.0, "lon": 8.0, "minutes": 30}]});
    let res = app(with_transit())
        .oneshot(
            Request::post("/api/travel")
                .header("content-type", "application/json")
                .header("accept-encoding", "gzip")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.headers()["content-encoding"], "gzip");
}
