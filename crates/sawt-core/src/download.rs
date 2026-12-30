//! Resumable, verified model downloads. The only code in SAWT that talks to the internet.
use crate::models::{RemoteFile, Spec, Store};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq)]
pub enum DownloadError {
    /// Stopped on request; everything received so far stays on disk.
    Stopped,
    Network(String),
    Disk(String),
    Corrupt,
}

const TRIES: u32 = 8;

/// No data for this long means the connection is dead, even if nobody told us.
const STALL: Duration = Duration::from_secs(40);

/// Two quantisations of a model share a companion file: only one download may write it at a time.
static BUSY: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

struct Claim(PathBuf);

impl Claim {
    fn wait(path: &Path, stop: &AtomicBool) -> Result<Self, DownloadError> {
        loop {
            {
                let mut busy = BUSY.lock().unwrap();
                if !busy.iter().any(|p| p == path) {
                    busy.push(path.into());
                    return Ok(Self(path.into()));
                }
            }
            pause(Duration::from_millis(200), stop)?;
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        BUSY.lock().unwrap().retain(|p| *p != self.0);
    }
}

fn pause(time: Duration, stop: &AtomicBool) -> Result<(), DownloadError> {
    let t = Instant::now();
    while t.elapsed() < time {
        if stop.load(Ordering::Relaxed) {
            return Err(DownloadError::Stopped);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// Downloads both files of a model, continuing whatever is already there.
/// `progress(done, bytes_per_second)`.
pub fn model(store: &Store, spec: &Spec, stop: &AtomicBool, mut progress: impl FnMut(u64, f64)) -> Result<(), DownloadError> {
    let present = |f: &RemoteFile| size(&store.path(spec, f)) == f.size;
    // Counted from the start, so the total never jumps when a file turns out to be here already.
    let side = if present(&spec.mmproj) { spec.mmproj.size } else { size(&store.path(spec, &spec.mmproj).with_extension("part")) };
    for (f, base) in [(&spec.model, side), (&spec.mmproj, spec.model.size)] {
        let dst = store.path(spec, f);
        let _claim = Claim::wait(&dst, stop)?;
        if !present(f) {
            if let Some(copy) = store.cached(f) {
                // Another application has this exact file: copy it instead of downloading it again.
                let part = dst.with_extension("part");
                let made = fs::create_dir_all(dst.parent().unwrap_or(Path::new("."))).and_then(|()| fs::copy(copy, &part));
                if made.is_err() || sha256(&part).ok().as_deref() != Some(f.sha256) {
                    let _ = fs::remove_file(&part);
                }
            }
            let url = format!("https://huggingface.co/{}/resolve/main/{}", spec.repo, f.name);
            fetch(&url, f, &dst, stop, |done, speed| progress(base + done, speed))?;
        }
    }
    progress(spec.model.size + spec.mmproj.size, 0.0);
    Ok(())
}

fn size(p: &Path) -> u64 {
    fs::metadata(p).map_or(0, |m| m.len())
}

pub fn fetch(url: &str, f: &RemoteFile, dst: &Path, stop: &AtomicBool, mut progress: impl FnMut(u64, f64)) -> Result<(), DownloadError> {
    let disk = |e: std::io::Error| DownloadError::Disk(e.to_string());
    fs::create_dir_all(dst.parent().unwrap_or(Path::new("."))).map_err(disk)?;
    let part = dst.with_extension("part");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build())
        .user_agent("SAWT")
        .build()
        .into();
    let mut failures = 0;
    loop {
        let have = size(&part);
        if have == f.size {
            break;
        }
        if have > f.size {
            fs::remove_file(&part).map_err(disk)?;
            continue;
        }
        if stop.load(Ordering::Relaxed) {
            return Err(DownloadError::Stopped);
        }
        match stream(&agent, url, have, &part, stop, &mut progress) {
            Ok(()) => {}
            Err(DownloadError::Network(e)) => {
                // Any progress resets the counter: slow, flaky lines must still finish eventually.
                failures = if size(&part) > have { 0 } else { failures + 1 };
                if failures >= TRIES {
                    return Err(DownloadError::Network(e));
                }
                pause(Duration::from_secs(1 << failures.min(4)), stop)?;
            }
            Err(e) => return Err(e),
        }
    }
    if sha256(&part).map_err(disk)? != f.sha256 {
        let _ = fs::remove_file(&part);
        return Err(DownloadError::Corrupt);
    }
    fs::rename(&part, dst).map_err(disk)
}

fn stream(agent: &ureq::Agent, url: &str, have: u64, part: &Path, stop: &AtomicBool, progress: &mut impl FnMut(u64, f64)) -> Result<(), DownloadError> {
    let net = |e: String| DownloadError::Network(e);
    let mut req = agent.get(url);
    if have > 0 {
        req = req.header("Range", format!("bytes={have}-"));
    }
    let res = req.call().map_err(|e| net(e.to_string()))?;
    let resumed = res.status() == 206;
    let mut file: File = OpenOptions::new().create(true).append(resumed).write(true).truncate(!resumed).open(part)
        .map_err(|e| DownloadError::Disk(e.to_string()))?;
    let mut done = if resumed { have } else { 0 };
    let (mut mark, mut mark_bytes, mut speed) = (Instant::now(), done, 0.0);
    // A blocked read cannot be interrupted, so it happens on its own thread. That keeps "pause"
    // immediate and lets us notice a connection that silently died.
    let (tx, rx) = sync_channel::<std::io::Result<Vec<u8>>>(16);
    let mut body = res.into_body().into_with_config().limit(u64::MAX).reader();
    std::thread::spawn(move || loop {
        let mut buf = vec![0u8; 64 * 1024];
        let part = body.read(&mut buf).map(|n| {
            buf.truncate(n);
            buf
        });
        let last = !matches!(&part, Ok(b) if !b.is_empty());
        if tx.send(part).is_err() || last {
            return;
        }
    });
    let mut heard = Instant::now();
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(DownloadError::Stopped);
        }
        let buf = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Ok(b)) if b.is_empty() => return Ok(()),
            Ok(Ok(b)) => b,
            Ok(Err(e)) => return Err(net(e.to_string())),
            Err(RecvTimeoutError::Timeout) if heard.elapsed() < STALL => continue,
            Err(_) => return Err(net("connection stalled".into())),
        };
        heard = Instant::now();
        file.write_all(&buf).map_err(|e| DownloadError::Disk(e.to_string()))?;
        done += buf.len() as u64;
        let dt = mark.elapsed().as_secs_f64();
        if dt >= 0.5 {
            let now = (done - mark_bytes) as f64 / dt;
            speed = if speed == 0.0 { now } else { speed * 0.7 + now * 0.3 };
            (mark, mark_bytes) = (Instant::now(), done);
            progress(done, speed);
        }
    }
}

pub fn sha256(p: &Path) -> std::io::Result<String> {
    let mut f = File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// Pause must take effect at once even when the server has gone silent, and keep the bytes.
    #[test]
    fn pause_is_immediate_and_resumes_where_it_stopped() {
        let data: Vec<u8> = (0..150_000u32).map(|i| (i % 249) as u8).collect();
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m", l.local_addr().unwrap());
        let body = data.clone();
        let srv = std::thread::spawn(move || {
            let mut open = vec![];
            let mut from = 0usize;
            for i in 0..2 {
                let (mut c, _) = l.accept().unwrap();
                let mut r = BufReader::new(c.try_clone().unwrap());
                loop {
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    if let Some(v) = line.to_lowercase().strip_prefix("range: bytes=") {
                        from = v.trim().trim_end_matches('-').parse().unwrap();
                    }
                    if line.trim().is_empty() { break; }
                }
                let status = if from > 0 { "206 Partial Content" } else { "200 OK" };
                write!(c, "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n", body.len() - from).unwrap();
                c.write_all(&body[from..if i == 0 { 60_000 } else { body.len() }]).unwrap();
                open.push(c); // stays connected and silent
            }
            from
        });
        let dir = std::env::temp_dir().join(format!("sawt-pause-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("ref"), &data).unwrap();
        let sum: &'static str = Box::leak(sha256(&dir.join("ref")).unwrap().into_boxed_str());
        let f = RemoteFile { name: "m", size: data.len() as u64, sha256: sum };
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let (s, u, d) = (stop.clone(), url.clone(), dir.join("m.gguf"));
        let first = std::thread::spawn(move || fetch(&u, &RemoteFile { name: "m", size: 150_000, sha256: sum }, &d, &s, |_, _| {}));
        while size(&dir.join("m.part")) < 60_000 {
            std::thread::sleep(Duration::from_millis(5));
        }
        let t = Instant::now();
        stop.store(true, Ordering::Relaxed);
        assert_eq!(first.join().unwrap(), Err(DownloadError::Stopped));
        assert!(t.elapsed() < Duration::from_millis(400), "{:?}", t.elapsed());
        assert_eq!(size(&dir.join("m.part")), 60_000);
        fetch(&url, &f, &dir.join("m.gguf"), &AtomicBool::new(false), |_, _| {}).unwrap();
        assert_eq!(fs::read(dir.join("m.gguf")).unwrap(), data);
        assert_eq!(srv.join().unwrap(), 60_000);
        fs::remove_dir_all(dir).unwrap();
    }

    /// A server that drops the connection half-way: the download must resume, not restart.
    #[test]
    fn resumes_after_interruption_and_rejects_corruption() {
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m", l.local_addr().unwrap());
        let body = data.clone();
        let srv = std::thread::spawn(move || {
            let mut ranges = vec![];
            for (i, c) in l.incoming().take(3).enumerate() {
                let mut c = c.unwrap();
                let mut from = 0usize;
                let mut r = BufReader::new(c.try_clone().unwrap());
                loop {
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    if let Some(v) = line.to_lowercase().strip_prefix("range: bytes=") {
                        from = v.trim().trim_end_matches('-').parse().unwrap();
                    }
                    if line.trim().is_empty() { break; }
                }
                ranges.push(from);
                let status = if from > 0 { "206 Partial Content" } else { "200 OK" };
                write!(c, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len() - from).unwrap();
                let end = if i == 0 { 90_000 } else { body.len() };
                c.write_all(&body[from..end]).unwrap();
            }
            ranges
        });
        let dir = std::env::temp_dir().join(format!("sawt-dl-{}", std::process::id()));
        let good: &'static str = Box::leak({ let p = dir.join("ref"); fs::create_dir_all(&dir).unwrap(); fs::write(&p, &data).unwrap(); sha256(&p).unwrap() }.into_boxed_str());
        let f = RemoteFile { name: "m", size: data.len() as u64, sha256: good };
        fetch(&url, &f, &dir.join("m.gguf"), &AtomicBool::new(false), |_, _| {}).unwrap();
        assert_eq!(fs::read(dir.join("m.gguf")).unwrap(), data);
        let bad = RemoteFile { name: "m", size: data.len() as u64, sha256: "00" };
        assert_eq!(fetch(&url, &bad, &dir.join("bad.gguf"), &AtomicBool::new(false), |_, _| {}), Err(DownloadError::Corrupt));
        assert!(!dir.join("bad.gguf").exists());
        let ranges = srv.join().unwrap();
        assert!(ranges[0] == 0 && ranges[1] > 0 && ranges[2] == 0, "{ranges:?}");
        fs::remove_dir_all(dir).unwrap();
    }
}
