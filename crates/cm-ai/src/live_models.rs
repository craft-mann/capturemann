//! The files of the fast live engine (N1): download, list and remove.
//!
//! The engine ([`crate::live_tiny`]) reads the folder `<config>/ai/live`: one recognizer file per
//! language group (`vi.tzf`, `en-es-it-pt.tzf`), the speech detector `silero_vad.onnx` and the
//! language detector `tinylid.bin`. The files are hosted gzipped at a pinned commit of the
//! tinyasr repository. A download is only ever started by an explicit action behind a
//! confirmation (`download_live_model`): it fetches the gzip file (resuming a `.part` file),
//! checks its SHA-256, unpacks it, checks the size and SHA-256 of the result and only then moves
//! it into place, so a half-written or altered file is never read by the engine.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use cm_core::CmError;
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};

use crate::live_tiny::{LID_FILE, VAD_FILE};
use crate::model::{download_agent, io_error, sha256_hex, DownloadOutcome, DownloadProgress};

/// The tinyasr commit the files are pinned to.
pub const SOURCE_COMMIT: &str = "c2e03f26442ab2e4b9e14c3919a85eede2f86d84";

/// What the licence line says before a download.
pub const LICENSE: &str = "Apache-2.0 (code); trained on YODAS v3 (CC BY 3.0); Silero VAD (MIT)";

/// One hosted file.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveFile {
    /// The name in the live folder.
    pub name: String,
    /// Where the gzip file is.
    pub url: String,
    pub gz_bytes: u64,
    pub gz_sha256: String,
    /// The size and SHA-256 of the unpacked file.
    pub bytes: u64,
    pub sha256: String,
}

/// A recognizer a user can install.
#[derive(Debug, Clone, PartialEq)]
pub struct LivePack {
    /// `vi`, `en-es-it-pt`: the file stem of the recognizer.
    pub id: String,
    pub label: String,
    /// The language codes it reads.
    pub languages: Vec<String>,
    pub file: LiveFile,
}

/// What the app and the actions show of a pack.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LiveModelInfo {
    pub id: String,
    pub label: String,
    pub languages: Vec<String>,
    /// What a download fetches now, in MB (10^6 bytes): the recognizer and the shared files that
    /// are not on the computer yet.
    pub size_mb: u32,
    pub installed: bool,
    pub license: String,
}

/// The state `list` returns.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LiveModelList {
    pub models: Vec<LiveModelInfo>,
    /// The folder the files are stored in.
    pub dir: String,
}

/// The fast live engine's files in one folder.
#[derive(Debug, Clone)]
pub struct LiveModels {
    dir: PathBuf,
    packs: Vec<LivePack>,
    /// Needed by every pack: the speech detector and the language detector.
    shared: Vec<LiveFile>,
}

fn hosted(name: &str, gz_bytes: u64, gz_sha: &str, bytes: u64, sha: &str) -> LiveFile {
    LiveFile {
        name: name.to_owned(),
        url: format!(
            "https://raw.githubusercontent.com/dkaraush/tinyasr/{SOURCE_COMMIT}/models/{name}.gz"
        ),
        gz_bytes,
        gz_sha256: gz_sha.to_owned(),
        bytes,
        sha256: sha.to_owned(),
    }
}

impl LiveModels {
    /// The built-in list, stored in `dir`.
    pub fn new(dir: impl Into<PathBuf>) -> LiveModels {
        let pack = |id: &str, label: &str, langs: &[&str], file: LiveFile| LivePack {
            id: id.to_owned(),
            label: label.to_owned(),
            languages: langs.iter().map(|s| (*s).to_owned()).collect(),
            file,
        };
        LiveModels::with_catalog(
            dir,
            vec![
                pack(
                    "vi",
                    "Vietnamese",
                    &["vi"],
                    hosted(
                        "vi.tzf",
                        36_794_081,
                        "3181dd5e2382c447fb09e204b90dd43f5cf93d44dab32ee20bb2b162cee139bb",
                        41_179_177,
                        "6c4f2ad58ad6444bae8c636c98d0ed6ef8305f266bac5769d948dcb366ade31f",
                    ),
                ),
                pack(
                    "en-es-it-pt",
                    "English, Spanish, Italian, Portuguese",
                    &["en", "es", "it", "pt"],
                    hosted(
                        "en-es-it-pt.tzf",
                        32_201_841,
                        "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20",
                        36_923_569,
                        "93d31b5893148bc52012611ad0075fd84d1b51eee5b32bac8fca39fa1c8afdf3",
                    ),
                ),
            ],
            vec![
                hosted(
                    VAD_FILE,
                    1_936_861,
                    "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
                    2_204_103,
                    "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
                ),
                hosted(
                    LID_FILE,
                    3_878_012,
                    "3c5a84e8ef21c8245f07a9fe1f3ea2c0bf1366b2a2db7ecc26668d491ecf8e79",
                    4_443_098,
                    "fd4535843d26625a3267b5ca269e145007c62188da718672930bb409653e64bc",
                ),
            ],
        )
    }

    /// A list of your own (the tests).
    pub fn with_catalog(
        dir: impl Into<PathBuf>,
        packs: Vec<LivePack>,
        shared: Vec<LiveFile>,
    ) -> LiveModels {
        LiveModels {
            dir: dir.into(),
            packs,
            shared,
        }
    }

    /// The built-in list in the live folder under the config folder.
    pub fn open_default() -> LiveModels {
        LiveModels::new(crate::live_tiny::live_dir())
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn pack(&self, id: &str) -> Result<&LivePack, CmError> {
        self.packs
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| CmError::not_found(format!("there is no fast live model `{id}`")))
    }

    fn has(&self, f: &LiveFile) -> bool {
        self.dir.join(&f.name).is_file()
    }

    /// The files a download of `pack` still has to fetch: the shared ones first.
    fn missing<'a>(&'a self, pack: &'a LivePack) -> Vec<&'a LiveFile> {
        self.shared
            .iter()
            .chain(std::iter::once(&pack.file))
            .filter(|f| !self.has(f))
            .collect()
    }

    pub fn list(&self) -> LiveModelList {
        LiveModelList {
            models: self
                .packs
                .iter()
                .map(|p| {
                    let fetch: u64 = self.missing(p).iter().map(|f| f.gz_bytes).sum();
                    LiveModelInfo {
                        id: p.id.clone(),
                        label: p.label.clone(),
                        languages: p.languages.clone(),
                        size_mb: fetch.div_ceil(1_000_000) as u32,
                        installed: self.has(&p.file),
                        license: LICENSE.to_owned(),
                    }
                })
                .collect(),
            dir: self.dir.to_string_lossy().into_owned(),
        }
    }

    /// Deletes a recognizer; the shared files go with the last one. `false` when it was not there.
    pub fn remove(&self, id: &str) -> Result<bool, CmError> {
        let pack = self.pack(id)?;
        let path = self.dir.join(&pack.file.name);
        let was = path.is_file();
        if was {
            fs::remove_file(&path).map_err(io_error)?;
        }
        let _ = fs::remove_file(self.dir.join(format!("{}.part", pack.file.name)));
        let _ = fs::remove_file(self.dir.join(format!("{}.gz.part", pack.file.name)));
        if !self.packs.iter().any(|p| self.has(&p.file)) {
            for f in &self.shared {
                let _ = fs::remove_file(self.dir.join(&f.name));
            }
        }
        Ok(was)
    }

    /// Downloads a recognizer and the shared files it needs. **Call this only from an explicit
    /// user or agent action behind a confirmation**: it uses the network. `progress` gets the
    /// bytes so far of the whole download and returns `false` to cancel (the partial file stays
    /// for a resume). Errors: `network` (retryable), `disk_full`, `internal` for a checksum
    /// mismatch (the file is deleted so a retry starts clean).
    pub fn download(
        &self,
        id: &str,
        progress: &mut dyn FnMut(DownloadProgress) -> bool,
    ) -> Result<DownloadOutcome, CmError> {
        let pack = self.pack(id)?;
        let files = self.missing(pack);
        let dest = self.dir.join(&pack.file.name);
        if files.is_empty() {
            return Ok(DownloadOutcome::Done(dest));
        }
        fs::create_dir_all(&self.dir).map_err(io_error)?;
        let total: u64 = files.iter().map(|f| f.gz_bytes).sum();
        let mut before = 0u64;
        for f in files {
            let mut report = |done: u64| {
                progress(DownloadProgress {
                    model: id.to_owned(),
                    bytes_done: before + done,
                    bytes_total: total,
                })
            };
            if !self.fetch(f, &mut report)? {
                return Ok(DownloadOutcome::Cancelled);
            }
            before += f.gz_bytes;
        }
        Ok(DownloadOutcome::Done(dest))
    }

    /// One file: fetch, check, unpack, check, move. `false` when the caller cancelled.
    fn fetch(&self, f: &LiveFile, report: &mut dyn FnMut(u64) -> bool) -> Result<bool, CmError> {
        let gz_part = self.dir.join(format!("{}.gz.part", f.name));
        let mut have = fs::metadata(&gz_part).map(|m| m.len()).unwrap_or(0);
        if have > f.gz_bytes {
            let _ = fs::remove_file(&gz_part);
            have = 0;
        }
        if have < f.gz_bytes {
            let agent = download_agent();
            let mut req = agent.get(&f.url);
            if have > 0 {
                req = req.header("Range", &format!("bytes={have}-"));
            }
            let resp = req
                .call()
                .map_err(|e| CmError::network(format!("download failed: {e}")))?;
            let resumed = match resp.status().as_u16() {
                206 => true,
                200 => false,
                other => {
                    return Err(CmError::network(format!(
                        "the download server answered HTTP {other}"
                    )))
                }
            };
            if !resumed {
                have = 0;
            }
            let mut out = if resumed {
                OpenOptions::new().append(true).open(&gz_part)
            } else {
                File::create(&gz_part)
            }
            .map_err(io_error)?;
            let mut body = resp.into_body().into_reader();
            let mut buf = vec![0u8; 256 * 1024];
            let mut done = have;
            let mut last = std::time::Instant::now();
            loop {
                let n = match body.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) => {
                        let _ = out.flush();
                        return Err(CmError::network(format!("download interrupted: {e}")));
                    }
                };
                out.write_all(&buf[..n]).map_err(io_error)?;
                done += n as u64;
                if last.elapsed() >= Duration::from_millis(200) || done == f.gz_bytes {
                    last = std::time::Instant::now();
                    if !report(done) {
                        out.flush().map_err(io_error)?;
                        return Ok(false);
                    }
                }
                if done > f.gz_bytes {
                    break;
                }
            }
            out.flush().map_err(io_error)?;
            out.sync_all().map_err(io_error)?;
        }
        let size = fs::metadata(&gz_part).map_err(io_error)?.len();
        if size < f.gz_bytes {
            return Err(CmError::network(format!(
                "the download stopped at {size} of {} bytes; run it again to resume",
                f.gz_bytes
            )));
        }
        self.unpack(f, &gz_part)?;
        Ok(true)
    }

    /// Checks the gzip file, unpacks it next to its place, checks the result and moves it in.
    /// The gzip file is deleted either way once it has been used.
    fn unpack(&self, f: &LiveFile, gz: &Path) -> Result<(), CmError> {
        let bad = |what: &str| {
            let _ = fs::remove_file(gz);
            CmError::internal(format!(
                "the downloaded `{}` file failed its {what} check and was deleted; try again",
                f.name
            ))
        };
        if fs::metadata(gz).map_err(io_error)?.len() != f.gz_bytes
            || sha256_hex(gz).map_err(io_error)? != f.gz_sha256
        {
            return Err(bad("checksum"));
        }
        let part = self.dir.join(format!("{}.part", f.name));
        let unpacked = (|| -> io::Result<()> {
            let mut src = GzDecoder::new(File::open(gz)?);
            let mut out = File::create(&part)?;
            // One byte past the expected size is enough to see a file that is too big.
            io::copy(&mut (&mut src).take(f.bytes + 1), &mut out)?;
            out.sync_all()
        })();
        if let Err(e) = unpacked {
            let _ = fs::remove_file(&part);
            if e.kind() == io::ErrorKind::StorageFull {
                return Err(io_error(e));
            }
            return Err(bad("unpacking"));
        }
        if fs::metadata(&part).map_err(io_error)?.len() != f.bytes
            || sha256_hex(&part).map_err(io_error)? != f.sha256
        {
            let _ = fs::remove_file(&part);
            return Err(bad("checksum"));
        }
        fs::rename(&part, self.dir.join(&f.name)).map_err(io_error)?;
        let _ = fs::remove_file(gz);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use sha2::{Digest, Sha256};
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Arc;

    fn hex(b: &[u8]) -> String {
        Sha256::digest(b)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect()
    }

    fn gz(data: &[u8]) -> Vec<u8> {
        let mut e = GzEncoder::new(Vec::new(), Compression::fast());
        e.write_all(data).unwrap();
        e.finish().unwrap()
    }

    /// Serves `files` (path -> bytes) on a local port; understands `Range: bytes=N-`.
    fn serve(files: Vec<(String, Vec<u8>)>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let files = Arc::new(files);
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let files = files.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    let path = line.split(' ').nth(1).unwrap_or("/").to_owned();
                    let mut from = 0usize;
                    loop {
                        let mut h = String::new();
                        if r.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                            break;
                        }
                        if let Some(v) = h.to_ascii_lowercase().strip_prefix("range: bytes=") {
                            from = v.trim().trim_end_matches('-').parse().unwrap_or(0);
                        }
                    }
                    let mut s = s;
                    match files.iter().find(|(p, _)| *p == path) {
                        Some((_, body)) => {
                            let (code, slice) = if from > 0 {
                                ("206 Partial Content", &body[from..])
                            } else {
                                ("200 OK", &body[..])
                            };
                            let _ = write!(
                                s,
                                "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                slice.len()
                            );
                            let _ = s.write_all(slice);
                        }
                        None => {
                            let _ = write!(
                                s,
                                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            );
                        }
                    }
                });
            }
        });
        base
    }

    fn file(base: &str, name: &str, data: &[u8]) -> (LiveFile, Vec<u8>) {
        let z = gz(data);
        (
            LiveFile {
                name: name.to_owned(),
                url: format!("{base}/{name}.gz"),
                gz_bytes: z.len() as u64,
                gz_sha256: hex(&z),
                bytes: data.len() as u64,
                sha256: hex(data),
            },
            z,
        )
    }

    fn catalog(dir: &Path, base: &str, model: &[u8]) -> (LiveModels, Vec<(String, Vec<u8>)>) {
        let (m, mz) = file(base, "xx.tzf", model);
        let (v, vz) = file(base, VAD_FILE, b"vad bytes");
        let (l, lz) = file(base, LID_FILE, b"lid bytes");
        let pack = LivePack {
            id: "xx".into(),
            label: "Test".into(),
            languages: vec!["xx".into()],
            file: m,
        };
        (
            LiveModels::with_catalog(dir, vec![pack], vec![v, l]),
            vec![
                ("/xx.tzf.gz".into(), mz),
                (format!("/{VAD_FILE}.gz"), vz),
                (format!("/{LID_FILE}.gz"), lz),
            ],
        )
    }

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cm-live-models-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn the_built_in_list_names_the_engine_files() {
        let m = LiveModels::new("/nowhere");
        let l = m.list();
        assert_eq!(
            l.models.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(),
            ["vi", "en-es-it-pt"]
        );
        assert!(l.models.iter().all(|x| !x.installed && x.size_mb > 30));
        for p in &m.packs {
            assert!(p.file.url.contains(SOURCE_COMMIT) && p.file.url.ends_with(".gz"));
            assert_eq!(p.file.sha256.len(), 64);
            assert_eq!(p.file.gz_sha256.len(), 64);
        }
    }

    #[test]
    fn a_download_unpacks_checks_and_installs_the_files() {
        let d = dir("ok");
        let model = vec![7u8; 300_000];
        let base = serve(vec![]);
        let (_, served) = catalog(&d, &base, &model);
        let base = serve(served);
        let (m, _) = catalog(&d, &base, &model);
        let mut last = 0.0;
        let out = m
            .download("xx", &mut |p| {
                last = p.bytes_done as f64 / p.bytes_total as f64;
                true
            })
            .unwrap();
        assert!(matches!(out, DownloadOutcome::Done(_)));
        assert!((last - 1.0).abs() < 1e-9);
        assert_eq!(fs::read(d.join("xx.tzf")).unwrap(), model);
        assert_eq!(fs::read(d.join(VAD_FILE)).unwrap(), b"vad bytes");
        assert!(!d.join("xx.tzf.gz.part").exists() && !d.join("xx.tzf.part").exists());
        assert!(m.list().models[0].installed);
        // Installed: nothing more to fetch.
        assert_eq!(m.list().models[0].size_mb, 0);
        assert!(m.remove("xx").unwrap());
        assert!(!d.join("xx.tzf").exists() && !d.join(VAD_FILE).exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_changed_file_is_deleted_and_never_installed() {
        let d = dir("bad");
        let model = vec![3u8; 50_000];
        let (m, mut served) = catalog(&d, "http://unused", &model);
        // The server sends other bytes of the same length as the pinned gzip file.
        let n = served[0].1.len();
        served[0].1 = vec![9u8; n];
        let base = serve(served);
        let (m2, _) = catalog(&d, &base, &model);
        drop(m);
        let err = m2.download("xx", &mut |_| true).unwrap_err();
        assert!(err.to_string().contains("failed its checksum"), "{err}");
        assert!(!d.join("xx.tzf").exists() && !d.join("xx.tzf.gz.part").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_cancelled_download_resumes_from_its_partial_file() {
        let d = dir("resume");
        let model: Vec<u8> = (0..400_000u32).map(|i| (i * 31 % 251) as u8).collect();
        let (_, served) = catalog(&d, "http://unused", &model);
        let base = serve(served);
        let (m, _) = catalog(&d, &base, &model);
        let out = m.download("xx", &mut |_| false).unwrap();
        assert_eq!(out, DownloadOutcome::Cancelled);
        assert!(!d.join("xx.tzf").exists());
        let out = m.download("xx", &mut |_| true).unwrap();
        assert!(matches!(out, DownloadOutcome::Done(_)));
        assert_eq!(fs::read(d.join("xx.tzf")).unwrap(), model);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_unknown_model_is_not_found() {
        let m = LiveModels::new(dir("none"));
        assert!(m.download("zz", &mut |_| true).is_err());
        assert!(m.remove("zz").is_err());
    }
}
