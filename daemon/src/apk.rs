//! The APK the phone updates itself from: `GET /apportd.json` says which version it is, how big
//! and its SHA-256, and `GET /apportd.apk` serves it, from an offset with `Range: bytes=N-` so
//! a download cut short on a bad link can carry on.

use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

pub struct Apk {
    pub path: PathBuf,
    /// The last file's size, change time and SHA-256, so it is hashed once per build.
    hashed: Mutex<Option<(u64, SystemTime, String)>>,
}

impl Apk {
    pub fn new(path: PathBuf) -> Self { Self { path, hashed: Mutex::new(None) } }

    /// The versionCode phone/build.sh wrote next to the APK.
    pub fn code(&self) -> Option<u32> {
        fs::read_to_string(self.path.with_extension("version")).ok()?.trim().parse().ok()
    }

    /// `{"code":N,"size":N,"sha256":"hex"}`, or None while there is no APK.
    pub fn info(&self) -> Option<String> {
        let meta = fs::metadata(&self.path).ok()?;
        let (size, at) = (meta.len(), meta.modified().ok()?);
        let mut hashed = self.hashed.lock().unwrap_or_else(|e| e.into_inner());
        let sha = match &*hashed {
            Some((s, t, sha)) if *s == size && *t == at => sha.clone(),
            _ => {
                let mut file = File::open(&self.path).ok()?;
                let mut hasher = Sha256::new();
                let mut buf = vec![0u8; 1 << 16];
                loop {
                    let n = file.read(&mut buf).ok()?;
                    if n == 0 { break; }
                    hasher.update(&buf[..n]);
                }
                let sha: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
                *hashed = Some((size, at, sha.clone()));
                sha
            }
        };
        Some(serde_json::json!({ "code": self.code(), "size": size, "sha256": sha }).to_string())
    }

    /// Sends the APK, all of it or from `from` on.
    pub fn send(&self, stream: &mut TcpStream, head_only: bool, from: Option<u64>) {
        let Ok(mut file) = File::open(&self.path) else {
            let body = "apportd.apk not built yet\n";
            let _ = write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), if head_only { "" } else { body });
            return;
        };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let start = from.unwrap_or(0);
        if start > len || (from.is_some() && start == len && len > 0) {
            let _ = write!(stream, "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return;
        }
        let (status, range) = match from {
            Some(_) => ("206 Partial Content", format!("Content-Range: bytes {start}-{}/{len}\r\n", len.saturating_sub(1))),
            None => ("200 OK", String::new()),
        };
        let header = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/vnd.android.package-archive\r\nContent-Disposition: attachment; filename=\"apportd.apk\"\r\nAccept-Ranges: bytes\r\n{range}Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            len - start
        );
        if stream.write_all(header.as_bytes()).is_err() || head_only || file.seek(SeekFrom::Start(start)).is_err() {
            return;
        }
        let mut buf = vec![0u8; 1 << 16];
        while let Ok(n) = file.read(&mut buf) {
            if n == 0 || stream.write_all(&buf[..n]).is_err() {
                break;
            }
        }
    }
}

/// The offset of a `Range: bytes=N-` header line; other ranges are served whole.
pub fn range_from(line: &str) -> Option<u64> {
    let (name, value) = line.split_once(':')?;
    if !name.trim().eq_ignore_ascii_case("range") { return None; }
    let rest = value.trim().strip_prefix("bytes=")?;
    let (from, to) = rest.split_once('-')?;
    if !to.trim().is_empty() { return None; }
    from.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_open_ranges_are_taken() {
        assert_eq!(range_from("Range: bytes=1000-\r\n"), Some(1000));
        assert_eq!(range_from("range:bytes=0-"), Some(0));
        assert_eq!(range_from("Range: bytes=0-99"), None);
        assert_eq!(range_from("Host: x"), None);
    }

    #[test]
    fn the_hash_is_the_files() {
        let dir = std::env::temp_dir().join(format!("apportd-apk-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("apportd.apk");
        fs::write(&path, b"abc").unwrap();
        fs::write(dir.join("apportd.version"), "7\n").unwrap();
        let info: serde_json::Value = serde_json::from_str(&Apk::new(path).info().unwrap()).unwrap();
        assert_eq!(info["sha256"], "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!((info["size"].as_u64(), info["code"].as_u64()), (Some(3), Some(7)));
        let _ = fs::remove_dir_all(dir);
    }
}
