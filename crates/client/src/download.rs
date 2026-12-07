//! Files from the edcas server's `/download/` folder, fetched on a thread with the part done
//! reported as it grows: the 3DMigoto files (`shader_mods`) and the client's own update
//! (`updater`).

use std::io::Read;
use std::time::Duration;

pub const DEFAULT_BASE_URL: &str = "https://edcas.de";

/// The address of `name` in the download folder of `base_url` (the settings' server; empty
/// means the default).
pub fn url(base_url: &str, name: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    let base = if base.is_empty() { DEFAULT_BASE_URL } else { base };
    format!("{base}/download/{name}")
}

pub fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(600))
        .user_agent(format!("edcas-client/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("can't start the download: {e}"))
}

/// Largest file [`fetch`] takes. The biggest download (the client program) is well under
/// 100 MB; without a cap, a broken or hostile server could fill the memory before the
/// signature check refuses the file.
pub const MAX_DOWNLOAD: usize = 512 << 20;

/// Downloads `url` whole, at most [`MAX_DOWNLOAD`] bytes. `progress` gets the part done, 0
/// to 1, whenever a whole percent is added, if the server says how long the file is.
pub fn fetch(client: &reqwest::blocking::Client, url: &str, progress: impl FnMut(f32)) -> Result<Vec<u8>, String> {
    fetch_at_most(client, url, MAX_DOWNLOAD, progress)
}

fn fetch_at_most(
    client: &reqwest::blocking::Client,
    url: &str,
    max: usize,
    mut progress: impl FnMut(f32),
) -> Result<Vec<u8>, String> {
    let too_big = || format!("can't download {url}: the file is larger than {}", size(max));
    let mut resp = client.get(url).send().map_err(|e| format!("can't download {url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("can't download {url}: the server answered {}", resp.status()));
    }
    let total = resp.content_length().filter(|t| *t > 0);
    if total.is_some_and(|t| t > max as u64) {
        return Err(too_big());
    }
    let mut data = Vec::with_capacity(total.unwrap_or(0).min(256 << 20) as usize);
    let mut chunk = vec![0u8; 64 << 10];
    let mut shown = -1i64;
    loop {
        let n = resp.read(&mut chunk).map_err(|e| format!("can't download {url}: {e}"))?;
        if n == 0 {
            break;
        }
        if data.len() + n > max {
            return Err(too_big());
        }
        data.extend_from_slice(&chunk[..n]);
        if let Some(total) = total {
            let percent = (data.len() as u64 * 100 / total) as i64;
            if percent != shown {
                shown = percent;
                progress(percent as f32 / 100.0);
            }
        }
    }
    Ok(data)
}

/// A size as a player reads it: "31.4 MB".
pub fn size(bytes: usize) -> String {
    if bytes >= 1 << 20 {
        format!("{:.1} MB", bytes as f64 / (1 << 20) as f64)
    } else {
        format!("{} kB", bytes.div_ceil(1 << 10))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_download_folder_of_the_settings_server() {
        assert_eq!(url("", "SHA256SUMS"), "https://edcas.de/download/SHA256SUMS");
        assert_eq!(url(" http://localhost:8080/ ", "a.zip"), "http://localhost:8080/download/a.zip");
        assert_eq!(size(32_925_696), "31.4 MB");
        assert_eq!(size(1500), "2 kB");
    }

    /// A server that answers one request with `body`, saying its length or not.
    fn serve_once(body: Vec<u8>, say_length: bool) -> String {
        use std::io::{BufRead, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = std::io::BufReader::new(stream);
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                line.clear();
            }
            let mut stream = reader.into_inner();
            let head = if say_length {
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())
            } else {
                "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_string()
            };
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        });
        format!("http://{addr}/file")
    }

    #[test]
    fn a_download_stops_at_its_cap() {
        let c = client().unwrap();
        assert_eq!(fetch_at_most(&c, &serve_once(vec![1; 1000], true), 1000, |_| {}).unwrap().len(), 1000);
        // Refused from the length the server gives, or while reading when it gives none.
        assert!(fetch_at_most(&c, &serve_once(vec![1; 1001], true), 1000, |_| {}).unwrap_err().contains("larger"));
        assert!(fetch_at_most(&c, &serve_once(vec![1; 200_000], false), 1000, |_| {}).unwrap_err().contains("larger"));
    }
}
