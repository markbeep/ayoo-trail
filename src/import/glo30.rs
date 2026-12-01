//! Copernicus DEM GLO-30 Cloud-Optimized GeoTIFF tiles (1° × 1°, WGS84),
//! decoded lazily. The geotransform comes from the GeoTIFF scale and tiepoint
//! tags, since pixel width in degrees varies with latitude.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tiff::decoder::{Decoder, DecodingResult};
use tiff::tags::Tag;

use super::dem::{bilinear, ElevationSource, DEM_GLO30};
use super::ImportError;

const CACHE_TILES: usize = 16;
const MAX_TILE_PX: u32 = 8192;

/// Tile key: south-west corner in whole degrees (lat, lon).
type Key = (i32, i32);
type Cache = (u64, HashMap<Key, (u64, Option<Arc<Tile>>)>);

pub struct Glo30Tiles {
    paths: HashMap<Key, PathBuf>,
    cache: Mutex<Cache>,
    decodes: AtomicU64,
}

struct Tile {
    w: usize,
    h: usize,
    /// Center of the top-left pixel (PixelIsPoint), and pixel size in degrees.
    lon0: f64,
    lat0: f64,
    dx: f64,
    dy: f64,
    /// Row-major, north row first.
    z: Vec<f32>,
}

impl Tile {
    /// Bilinear between pixel centers; edge pixels are clamped at the tile border.
    // shortcut: no cross-tile reads at seams (≤ half a 30 m pixel of error), add if seams show.
    fn sample(&self, lat: f64, lon: f64) -> Option<f32> {
        let (gx, gy) = ((lon - self.lon0) / self.dx, (self.lat0 - lat) / self.dy);
        let (x0, y0) = (gx.floor(), gy.floor());
        let px = |x: f64, y: f64| {
            let c = (x.max(0.0) as usize).min(self.w - 1);
            let r = (y.max(0.0) as usize).min(self.h - 1);
            let v = self.z[r * self.w + c];
            // Void is 0 or NaN in GLO-30.
            (v != 0.0 && v.is_finite()).then_some(v)
        };
        bilinear(
            [
                px(x0, y0),
                px(x0 + 1.0, y0),
                px(x0, y0 + 1.0),
                px(x0 + 1.0, y0 + 1.0),
            ],
            gx - x0,
            gy - y0,
        )
    }
}

/// `Copernicus_DSM_COG_10_N47_00_E008_00_DEM.tif` → (47, 8).
fn parse_name(name: &str) -> Option<Key> {
    let rest = name
        .strip_prefix("Copernicus_DSM_COG_10_N")?
        .strip_suffix("_00_DEM.tif")?;
    let (lat, lon) = rest.split_once("_00_E")?;
    Some((lat.parse().ok()?, lon.parse().ok()?))
}

fn load_tile(path: &Path, (lat, lon): Key) -> Result<Tile, ImportError> {
    let bad = |m: String| ImportError::Format(format!("{}: {m}", path.display()));
    let tiff = |e: tiff::TiffError| bad(e.to_string());
    let mut dec = Decoder::new(BufReader::new(File::open(path)?)).map_err(tiff)?;
    let (w, h) = dec.dimensions().map_err(tiff)?;
    if w == 0 || h == 0 || w > MAX_TILE_PX || h > MAX_TILE_PX {
        return Err(bad(format!("tile of {w}×{h} px out of range")));
    }
    let tag = |dec: &mut Decoder<_>, t| -> Result<Vec<f64>, ImportError> {
        dec.find_tag(t)
            .map_err(tiff)?
            .ok_or_else(|| bad(format!("missing {t:?}")))?
            .into_f64_vec()
            .map_err(tiff)
    };
    let scale = tag(&mut dec, Tag::ModelPixelScaleTag)?;
    let tie = tag(&mut dec, Tag::ModelTiepointTag)?;
    if scale.len() < 2 || tie.len() < 6 {
        return Err(bad("short GeoTIFF scale/tiepoint tags".into()));
    }
    // GTRasterTypeGeoKey (1025) must be PixelIsPoint (2), as in every Copernicus tile:
    // raster (i, j) is then a pixel center. Absent means PixelIsArea per the spec.
    let keys = dec
        .find_tag(Tag::GeoKeyDirectoryTag)
        .map_err(tiff)?
        .map(|v| v.into_u16_vec())
        .transpose()
        .map_err(tiff)?
        .unwrap_or_default();
    let raster_type = keys
        .get(4..)
        .unwrap_or_default()
        .as_chunks::<4>()
        .0
        .iter()
        .find(|k| k[0] == 1025 && k[1] == 0)
        .map(|k| k[3]);
    if raster_type != Some(2) {
        return Err(bad(format!(
            "GTRasterTypeGeoKey {raster_type:?}, expected PixelIsPoint (2)"
        )));
    }
    // Tiepoint raster (i, j) maps to model (x, y); the origin is pixel (0,0)'s center.
    let (lon0, lat0) = (tie[3] - tie[0] * scale[0], tie[4] + tie[1] * scale[1]);
    if (lon0 - lon as f64).abs() > 1e-6 || (lat0 - (lat + 1) as f64).abs() > 1e-6 {
        return Err(bad(format!(
            "tiepoint {tie:?} does not match tile N{lat} E{lon}"
        )));
    }
    let z = match dec.read_image().map_err(tiff)? {
        DecodingResult::F32(z) if z.len() == (w * h) as usize => z,
        _ => return Err(bad("expected one float32 band".into())),
    };
    Ok(Tile {
        w: w as usize,
        h: h as usize,
        lon0,
        lat0,
        dx: scale[0],
        dy: scale[1],
        z,
    })
}

impl Glo30Tiles {
    pub fn open(dir: &Path) -> Result<Glo30Tiles, ImportError> {
        let mut paths = HashMap::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            if let Some(key) = entry.file_name().to_str().and_then(parse_name) {
                paths.insert(key, entry.path());
            }
        }
        if paths.is_empty() {
            return Err(ImportError::Format(format!(
                "no GLO-30 tiles in {}",
                dir.display()
            )));
        }
        Ok(Glo30Tiles {
            paths,
            cache: Mutex::new((0, HashMap::new())),
            decodes: AtomicU64::new(0),
        })
    }

    pub fn tile_count(&self) -> usize {
        self.paths.len()
    }

    /// Tile decodes so far, re-decodes after cache eviction included.
    pub fn decode_count(&self) -> u64 {
        self.decodes.load(Ordering::Relaxed)
    }

    /// Cached tile; decoded outside the lock so other threads keep sampling.
    fn tile(&self, key: Key) -> Option<Arc<Tile>> {
        let path = self.paths.get(&key)?;
        {
            let mut guard = self.cache.lock().unwrap_or_else(|p| p.into_inner());
            let (tick, map) = &mut *guard;
            *tick += 1;
            if let Some(entry) = map.get_mut(&key) {
                entry.0 = *tick;
                return entry.1.clone();
            }
        }
        self.decodes.fetch_add(1, Ordering::Relaxed);
        let tile = match load_tile(path, key) {
            Ok(t) => Some(Arc::new(t)),
            Err(err) => {
                tracing::warn!(%err, "skipping GLO-30 tile");
                None
            }
        };
        let mut guard = self.cache.lock().unwrap_or_else(|p| p.into_inner());
        let (tick, map) = &mut *guard;
        if map.len() >= CACHE_TILES {
            if let Some(old) = map.iter().min_by_key(|(_, v)| v.0).map(|(k, _)| *k) {
                map.remove(&old);
            }
        }
        *tick += 1;
        map.insert(key, (*tick, tile.clone()));
        tile
    }
}

impl ElevationSource for Glo30Tiles {
    fn sample(&self, lat: f64, lon: f64) -> Option<f32> {
        self.tile((lat.floor() as i32, lon.floor() as i32))?
            .sample(lat, lon)
    }
    fn source_id(&self) -> u8 {
        DEM_GLO30
    }
}
