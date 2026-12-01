//! Grid coordinate systems: LV95 (CH), ETRS89 / UTM 32N, EPSG:25832 (DE) and
//! ETRS89 / UTM 34N, EPSG:25834 (HU).

use crate::import::ch1903::{lv95_to_wgs84, wgs84_to_lv95};

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crs {
    Lv95 = 0,
    Utm32 = 1,
    Utm34 = 2,
}

impl Crs {
    pub fn from_u8(v: u8) -> Option<Crs> {
        match v {
            0 => Some(Crs::Lv95),
            1 => Some(Crs::Utm32),
            2 => Some(Crs::Utm34),
            _ => None,
        }
    }

    /// WGS84 degrees to grid (easting, northing) metres.
    pub fn fwd(self, lat: f64, lon: f64) -> (f64, f64) {
        match self {
            Crs::Lv95 => wgs84_to_lv95(lat, lon),
            Crs::Utm32 => utm_fwd(lat, lon, 9.0),
            Crs::Utm34 => utm_fwd(lat, lon, 21.0),
        }
    }

    /// Grid (easting, northing) metres to WGS84 (lat, lon) degrees.
    pub fn inv(self, e: f64, n: f64) -> (f64, f64) {
        match self {
            Crs::Lv95 => lv95_to_wgs84(e, n),
            Crs::Utm32 => utm_inv(e, n, 9.0),
            Crs::Utm34 => utm_inv(e, n, 21.0),
        }
    }
}

const F: f64 = 1.0 / 298.257222101; // GRS80
const K0: f64 = 0.9996;
const E0: f64 = 500_000.0;

/// Krüger series: 3 trig terms, coefficients to n^4 (meets 1 cm / 1e-8 deg within 7 deg of `lon0`).
struct K {
    a: f64,
    n: f64,
    alpha: [f64; 3],
    beta: [f64; 3],
    delta: [f64; 3],
}

fn k() -> K {
    let n = F / (2.0 - F);
    let (n2, n3, n4) = (n * n, n * n * n, n * n * n * n);
    K {
        a: 6378137.0 / (1.0 + n) * (1.0 + n2 / 4.0 + n4 / 64.0),
        n,
        alpha: [
            n / 2.0 - 2.0 * n2 / 3.0 + 5.0 * n3 / 16.0 + 41.0 * n4 / 180.0,
            13.0 * n2 / 48.0 - 3.0 * n3 / 5.0 + 557.0 * n4 / 1440.0,
            61.0 * n3 / 240.0 - 103.0 * n4 / 140.0,
        ],
        beta: [
            n / 2.0 - 2.0 * n2 / 3.0 + 37.0 * n3 / 96.0 - n4 / 360.0,
            n2 / 48.0 + n3 / 15.0 - 437.0 * n4 / 1440.0,
            17.0 * n3 / 480.0 - 37.0 * n4 / 840.0,
        ],
        delta: [
            2.0 * n - 2.0 * n2 / 3.0 - 2.0 * n3 + 116.0 * n4 / 45.0,
            7.0 * n2 / 3.0 - 8.0 * n3 / 5.0 - 227.0 * n4 / 45.0,
            56.0 * n3 / 15.0 - 136.0 * n4 / 35.0,
        ],
    }
}

fn utm_fwd(lat: f64, lon: f64, lon0: f64) -> (f64, f64) {
    let k = k();
    let (phi, lam) = (lat.to_radians(), (lon - lon0).to_radians());
    let c = 2.0 * k.n.sqrt() / (1.0 + k.n);
    let s = phi.sin();
    let t = (s.atanh() - c * (c * s).atanh()).sinh();
    let xi0 = t.atan2(lam.cos());
    let eta0 = (lam.sin() / (1.0 + t * t).sqrt()).atanh();
    let (mut xi, mut eta) = (xi0, eta0);
    for (j, al) in k.alpha.iter().enumerate() {
        let m = 2.0 * (j + 1) as f64;
        xi += al * (m * xi0).sin() * (m * eta0).cosh();
        eta += al * (m * xi0).cos() * (m * eta0).sinh();
    }
    (E0 + K0 * k.a * eta, K0 * k.a * xi)
}

fn utm_inv(e: f64, n: f64, lon0: f64) -> (f64, f64) {
    let k = k();
    let (xi, eta) = (n / (K0 * k.a), (e - E0) / (K0 * k.a));
    let (mut xi0, mut eta0) = (xi, eta);
    for (j, b) in k.beta.iter().enumerate() {
        let m = 2.0 * (j + 1) as f64;
        xi0 -= b * (m * xi).sin() * (m * eta).cosh();
        eta0 -= b * (m * xi).cos() * (m * eta).sinh();
    }
    let chi = (xi0.sin() / eta0.cosh()).asin();
    let mut phi = chi;
    for (j, d) in k.delta.iter().enumerate() {
        phi += d * (2.0 * (j + 1) as f64 * chi).sin();
    }
    (
        phi.to_degrees(),
        lon0 + eta0.sinh().atan2(xi0.cos()).to_degrees(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utm32_matches_pyproj() {
        for (lon, lat, e, n) in [
            (9.0, 48.0, 500000.000, 5316300.224),
            (13.405, 52.52, 798812.803, 5827999.900),
            (8.0, 47.9, 425260.830, 5305669.694),
            (7.85, 47.87, 414000.445, 5302491.537),
        ] {
            let (ge, gn) = Crs::Utm32.fwd(lat, lon);
            assert!(
                (ge - e).abs() < 0.01 && (gn - n).abs() < 0.01,
                "{lat},{lon}: {ge},{gn}"
            );
            let (la, lo) = Crs::Utm32.inv(e, n);
            assert!((la - lat).abs() < 1e-8 && (lo - lon).abs() < 1e-8);
        }
    }

    #[test]
    fn utm34_matches_pyproj() {
        for (lon, lat, e, n) in [
            (21.0, 47.0, 500000.000, 5205164.110),
            (19.04, 47.4979, 352382.263, 5262358.176),
            (16.11, 46.86, 127294.175, 5201225.670),
            (22.9, 48.4, 640629.347, 5362504.078),
        ] {
            let (ge, gn) = Crs::Utm34.fwd(lat, lon);
            assert!(
                (ge - e).abs() < 0.01 && (gn - n).abs() < 0.01,
                "{lat},{lon}: {ge},{gn}"
            );
            let (la, lo) = Crs::Utm34.inv(e, n);
            assert!((la - lat).abs() < 1e-8 && (lo - lon).abs() < 1e-8);
        }
        assert_eq!(Crs::from_u8(2), Some(Crs::Utm34));
    }

    #[test]
    fn lv95_is_ch1903() {
        assert_eq!(Crs::Lv95.fwd(47.3, 9.09), wgs84_to_lv95(47.3, 9.09));
    }

    #[test]
    fn from_u8_round_trips() {
        assert_eq!(Crs::from_u8(1), Some(Crs::Utm32));
        assert_eq!(Crs::from_u8(9), None);
    }
}
