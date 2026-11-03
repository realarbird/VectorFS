//! Terrarium tile fetch with an on-disk cache bounded by total size.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};
use tauri::ipc::Response;

const TILE_HOST: &str = "elevation-tiles-prod.s3.amazonaws.com";
const MAX_TILE_BYTES: usize = 4 * 1024 * 1024;
const MAX_CACHE_BYTES: u64 = 1024 * 1024 * 1024;
const TRIM_INTERVAL_WRITES: u32 = 256;
const MAX_ZOOM: u32 = 20;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

pub struct TileCache {
    client: reqwest::Client,
    directory: PathBuf,
    writes: AtomicU32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStatus {
    tile_bytes: u64,
    tile_files: u64,
}

/// Maps an accepted Terrarium URL to its relative cache path; anything else is refused.
pub fn tile_path(url: &str) -> Result<PathBuf, String> {
    let refused = || format!("Tile source not permitted: {url}");
    let parsed = reqwest::Url::parse(url).map_err(|_| refused())?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some(TILE_HOST)
        || parsed.port().is_some()
        || parsed.query().is_some()
    {
        return Err(refused());
    }
    let segments: Vec<&str> = parsed.path_segments().ok_or_else(refused)?.collect();
    let [root, z, x, file] = segments.as_slice() else {
        return Err(refused());
    };
    let y = file.strip_suffix(".png").ok_or_else(refused)?;
    let number = |text: &str| -> Option<u32> {
        (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    };
    let (Some(zoom), Some(column), Some(row)) = (number(z), number(x), number(y)) else {
        return Err(refused());
    };
    if *root != "terrarium" || zoom > MAX_ZOOM || column >= 1 << zoom || row >= 1 << zoom {
        return Err(refused());
    }
    Ok(PathBuf::from(zoom.to_string())
        .join(column.to_string())
        .join(format!("{row}.png")))
}

fn cached_files(directory: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let mut pending = vec![directory.to_path_buf()];
    let mut files = Vec::new();
    while let Some(folder) = pending.pop() {
        let Ok(items) = std::fs::read_dir(&folder) else {
            continue;
        };
        for item in items.flatten() {
            let Ok(metadata) = item.metadata() else {
                continue;
            };
            if metadata.is_dir() {
                pending.push(item.path());
            } else {
                let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                files.push((item.path(), metadata.len(), modified));
            }
        }
    }
    files
}

fn trim(directory: &Path, limit: u64) {
    let mut files = cached_files(directory);
    let mut total: u64 = files.iter().map(|file| file.1).sum();
    files.sort_by_key(|file| file.2);
    for (path, size, _) in files {
        if total <= limit {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            total -= size;
        }
    }
}

impl TileCache {
    pub fn new(directory: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        std::fs::create_dir_all(&directory)?;
        let client = reqwest::Client::builder()
            .user_agent("VectorFS/0.1 desktop")
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            client,
            directory,
            writes: AtomicU32::new(0),
        })
    }

    async fn download(&self, url: &str) -> Result<Vec<u8>, String> {
        let mut response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|error| format!("Terrain request failed: {error}"))?;
        let status = response.status();
        if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::FORBIDDEN {
            return Ok(Vec::new());
        }
        if !status.is_success() {
            return Err(format!("Terrain HTTP {}", status.as_u16()));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| format!("Terrain request failed: {error}"))?
        {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_TILE_BYTES {
                return Err("Terrain tile too large".to_string());
            }
        }
        Ok(body)
    }

    async fn store(&self, file: &Path, bytes: &[u8]) -> std::io::Result<()> {
        if let Some(parent) = file.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let temporary = file.with_extension(format!("{:?}.tmp", std::thread::current().id()));
        tokio::fs::write(&temporary, bytes).await?;
        tokio::fs::rename(&temporary, file).await
    }

    fn after_write(&self) {
        if self.writes.fetch_add(1, Ordering::Relaxed) % TRIM_INTERVAL_WRITES == TRIM_INTERVAL_WRITES - 1 {
            let directory = self.directory.clone();
            tauri::async_runtime::spawn_blocking(move || trim(&directory, MAX_CACHE_BYTES));
        }
    }
}

/// Returns tile bytes, or an empty body for a tile the source does not have.
#[tauri::command]
pub async fn fetch_tile(url: String, cache: tauri::State<'_, TileCache>) -> Result<Response, String> {
    let file = cache.directory.join(tile_path(&url)?);
    if let Ok(bytes) = tokio::fs::read(&file).await {
        if !bytes.is_empty() {
            return Ok(Response::new(bytes));
        }
    }
    let bytes = cache.download(&url).await?;
    if !bytes.is_empty() {
        match cache.store(&file, &bytes).await {
            Ok(()) => cache.after_write(),
            Err(error) => eprintln!("[tiles] cache write failed: {error}"),
        }
    }
    Ok(Response::new(bytes))
}

#[tauri::command]
pub async fn cache_status(cache: tauri::State<'_, TileCache>) -> Result<CacheStatus, String> {
    let directory = cache.directory.clone();
    let files = tauri::async_runtime::spawn_blocking(move || cached_files(&directory))
        .await
        .map_err(|error| error.to_string())?;
    Ok(CacheStatus {
        tile_bytes: files.iter().map(|file| file.1).sum(),
        tile_files: files.len() as u64,
    })
}

#[tauri::command]
pub async fn clear_cache(
    tiles: tauri::State<'_, TileCache>,
    metar: tauri::State<'_, crate::metar::MetarCache>,
) -> Result<(), String> {
    match tokio::fs::remove_dir_all(&tiles.directory).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    tokio::fs::create_dir_all(&tiles.directory)
        .await
        .map_err(|error| error.to_string())?;
    metar.clear().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_terrarium_tiles() {
        let url = format!("https://{TILE_HOST}/terrarium/12/1240/1516.png");
        assert_eq!(tile_path(&url).unwrap(), PathBuf::from("12/1240/1516.png"));
    }

    #[test]
    fn refuses_other_sources() {
        for url in [
            "http://elevation-tiles-prod.s3.amazonaws.com/terrarium/1/0/0.png".to_string(),
            "https://example.com/terrarium/1/0/0.png".to_string(),
            format!("https://{TILE_HOST}/terrarium/1/2/0.png"),
            format!("https://{TILE_HOST}/terrarium/1/0/0.png?x=1"),
            format!("https://{TILE_HOST}/terrarium/../1/0/0.png"),
            format!("https://{TILE_HOST}/other/1/0/0.png"),
        ] {
            assert!(tile_path(&url).is_err(), "{url}");
        }
    }

    #[test]
    fn trims_oldest_cached_tiles_to_limit() {
        let dir = std::env::temp_dir().join(format!("vectorfs-tiles-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("12/1240")).unwrap();
        let older = dir.join("12/1240/1516.png");
        let newer = dir.join("12/1240/1517.png");
        std::fs::write(&older, vec![1u8; 64]).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(&newer, vec![2u8; 64]).unwrap();
        trim(&dir, 80);
        assert!(!older.exists());
        assert!(newer.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
