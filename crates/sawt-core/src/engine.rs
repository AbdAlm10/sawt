//! The speech engine: llama.cpp's server in its own process.
//!
//! A separate process means a driver crash or out-of-memory error cannot take the app down, and that
//! unloading really gives every byte of RAM and VRAM back: the process is simply gone.
use crate::audio::wav16;
use crate::pipeline::Heard;
use crate::text::strip_protocol;
use base64::Engine as _;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct EngineConfig {
    pub exe: PathBuf,
    pub model: PathBuf,
    pub mmproj: PathBuf,
    /// Backend device id from `devices()`, or `None` for CPU only.
    pub device: Option<String>,
    pub threads: usize,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub total_mb: u64,
    pub free_mb: u64,
    /// Shares system memory: the frugal choice on battery.
    pub integrated: bool,
}

/// Lets the host app hide the console window, tie the child to its own lifetime, and so on.
pub trait Host: Send + Sync {
    fn prepare(&self, _cmd: &mut Command) {}
    fn adopt(&self, _child: &Child) {}
}

pub struct Engine {
    child: Mutex<Child>,
    agent: ureq::Agent,
    base: String,
    key: String,
    log: Arc<Mutex<Vec<String>>>,
    pub config: EngineConfig,
    pub load_ms: u64,
}

fn free_port() -> std::io::Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

fn nonce() -> String {
    use std::hash::{BuildHasher, Hasher};
    // RandomState is seeded by the OS; this only has to keep other local programs out.
    (0..2).map(|_| format!("{:016x}", std::collections::hash_map::RandomState::new().build_hasher().finish())).collect()
}

impl Engine {
    pub fn start(config: EngineConfig, host: &dyn Host, cancelled: &dyn Fn() -> bool) -> Result<Self, String> {
        let t0 = Instant::now();
        let port = free_port().map_err(|e| e.to_string())?;
        let key = nonce();
        let mut cmd = Command::new(&config.exe);
        cmd.arg("-m").arg(&config.model).arg("--mmproj").arg(&config.mmproj)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            // 27 s of speech is ~350 tokens plus its text; a small context keeps memory low.
            .args(["-c", "2048", "-np", "1", "--cache-ram", "0", "--no-ui"])
            .args(["-t", &config.threads.to_string(), "--threads-http", "2"])
            // Via the environment, so the key never shows up in process listings.
            .env("LLAMA_API_KEY", &key);
        match &config.device {
            Some(d) => cmd.args(["--device", d, "-ngl", "99"]),
            None => cmd.args(["--device", "none", "-ngl", "0", "--no-mmproj-offload"]),
        };
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        host.prepare(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| format!("cannot start engine: {e}"))?;
        host.adopt(&child);
        let log = Arc::new(Mutex::new(Vec::new()));
        if let Some(err) = child.stderr.take() {
            let log = log.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(err).split(b'\n').map_while(Result::ok) {
                    let mut l = log.lock().unwrap();
                    if l.len() > 200 { l.drain(..100); }
                    l.push(String::from_utf8_lossy(&line).trim_end().to_string());
                }
            });
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut e = Engine { child: Mutex::new(child), agent, base: format!("http://127.0.0.1:{port}"), key, log, config, load_ms: 0 };
        loop {
            if !e.alive() {
                return Err(format!("engine exited while loading: {}", e.last_error()));
            }
            if cancelled() {
                return Err("cancelled".into());
            }
            let health = e.agent.get(format!("{}/health", e.base)).config().timeout_global(Some(Duration::from_millis(800))).build().call();
            if health.is_ok_and(|r| r.status() == 200) {
                break;
            }
            if t0.elapsed() > Duration::from_secs(180) {
                return Err(format!("engine did not become ready: {}", e.last_error()));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        e.load_ms = t0.elapsed().as_millis() as u64;
        Ok(e)
    }

    pub fn alive(&self) -> bool {
        matches!(self.child.lock().unwrap().try_wait(), Ok(None))
    }

    pub fn pid(&self) -> u32 {
        self.child.lock().unwrap().id()
    }

    pub fn last_error(&self) -> String {
        let log = self.log.lock().unwrap();
        log.iter().rev().find(|l| { let l = l.to_lowercase(); l.contains("error") || l.contains("failed") || l.contains("out of memory") })
            .or(log.last()).cloned().unwrap_or_default()
    }

    /// Returns what was said, or `None` when the model heard no speech. With `known`, the model only
    /// writes what comes after those words.
    pub fn transcribe(&self, pcm: &[f32], language: &str, context: &str, known: Option<&Heard>) -> Result<Option<Heard>, String> {
        // Fast speech is ~6 tokens a second; the ceiling only exists to stop runaway loops.
        let limit = 48 + pcm.len() / crate::RATE as usize * 14;
        let begin = format!("language {language}<asr_text>{}", known.map_or("", |k| &k.text));
        let (raw, _) = self.request(pcm, &begin, context, limit, false)?;
        Ok(strip_protocol(&raw).map(|text| Heard { language: language.into(), text }))
    }

    /// Reads the beginning of `pcm` as `language`; also returns the average log-probability.
    pub fn probe(&self, pcm: &[f32], language: &str) -> Result<(String, f32), String> {
        let (raw, score) = self.request(pcm, &format!("language {language}<asr_text>"), "", 24, true)?;
        Ok((strip_protocol(&raw).unwrap_or_default(), score))
    }

    /// Always returns the complete reply, including the given beginning.
    fn request(&self, pcm: &[f32], begin: &str, context: &str, limit: usize, score: bool) -> Result<(String, f32), String> {
        let audio = base64::engine::general_purpose::STANDARD.encode(wav16(pcm));
        let mut messages = Vec::new();
        if !context.is_empty() {
            messages.push(json!({"role": "system", "content": context}));
        }
        messages.push(json!({"role": "user", "content": [{"type": "input_audio", "input_audio": {"data": audio, "format": "wav"}}]}));
        messages.push(json!({"role": "assistant", "content": begin}));
        let body = json!({"messages": messages, "temperature": 0, "max_tokens": limit, "logprobs": score}).to_string();
        let mut res = self.agent.post(format!("{}/v1/chat/completions", self.base))
            .header("Authorization", format!("Bearer {}", self.key))
            .header("Content-Type", "application/json")
            .send(body)
            .map_err(|e| format!("engine unreachable: {e}"))?;
        let status = res.status();
        let text = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(format!("engine error {status}: {}", text.chars().take(300).collect::<String>()));
        }
        let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let reply = v["choices"][0]["message"]["content"].as_str().unwrap_or_default();
        let scores: Vec<f64> = v["choices"][0]["logprobs"]["content"].as_array().into_iter().flatten().filter_map(|t| t["logprob"].as_f64()).collect();
        let score = (scores.iter().sum::<f64>() / scores.len().max(1) as f64) as f32;
        // Some server versions repeat the given beginning and some do not.
        Ok((if reply.starts_with("language ") { reply.to_string() } else { format!("{begin}{reply}") }, score))
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let mut c = self.child.lock().unwrap();
        let _ = c.kill();
        let _ = c.wait();
    }
}

pub fn devices(exe: &Path, host: &dyn Host) -> Vec<Device> {
    let mut cmd = Command::new(exe);
    cmd.arg("--list-devices").stdin(Stdio::null());
    host.prepare(&mut cmd);
    let Ok(out) = cmd.output() else { return vec![] };
    let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    parse_devices(&text)
}

fn parse_devices(text: &str) -> Vec<Device> {
    text.lines()
        .filter_map(|l| {
            let (id, rest) = l.trim().split_once(": ")?;
            let (name, mem) = rest.rsplit_once(" (")?;
            let (total, free) = mem.strip_suffix(" free)")?.split_once(',')?;
            let mb = |s: &str| s.trim().trim_end_matches(" MiB").parse::<u64>().ok();
            let n = name.to_lowercase();
            let discrete = n.contains("nvidia") || n.contains("geforce") || n.contains("arc(tm) a") || n.contains("arc(tm) b") || n.contains("radeon rx") || n.contains("radeon pro");
            Some(Device { id: id.into(), name: name.into(), total_mb: mb(total)?, free_mb: mb(free)?, integrated: !discrete })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_device_listing() {
        let t = "0.00.001.814 I srv  llama_server: initializing ...\nAvailable devices:\n  Vulkan0: Intel(R) Graphics (18347 MiB, 17579 MiB free)\n  Vulkan1: NVIDIA GeForce RTX 5060 Laptop GPU (7899 MiB, 7131 MiB free)\n";
        let d = parse_devices(t);
        assert_eq!(d.len(), 2);
        assert!(d[0].integrated && !d[1].integrated);
        assert_eq!((d[1].id.as_str(), d[1].free_mb), ("Vulkan1", 7131));
        assert!(parse_devices("Available devices:\n  (none)").is_empty());
    }
}
