//! Model catalogue and discovery of models other apps (Unsloth, LM Studio) already downloaded.
use serde::Serialize;
use std::path::{Path, PathBuf};

pub struct RemoteFile {
    pub name: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

pub struct Spec {
    pub id: &'static str,
    pub name: &'static str,
    pub repo: &'static str,
    /// performance | balanced | accuracy | alternative
    pub tier: &'static str,
    pub quant: &'static str,
    pub license: &'static str,
    pub license_url: &'static str,
    /// Average word error rate on the Open Universal Arabic ASR Leaderboard (published, unquantised).
    pub wer: f32,
    /// Memory the engine needs with this model, in MiB.
    pub memory_mb: u32,
    pub model: RemoteFile,
    pub mmproj: RemoteFile,
    /// Other repos carrying the same weights, searched when looking for existing downloads.
    pub aliases: &'static [&'static str],
}

const FLASH_MM: RemoteFile = RemoteFile { name: "mmproj-Audar-ASR-V1-Flash.gguf", size: 378575424, sha256: "73f06fc82a009b4a9d6c825782a3676cb553402b3a5ecc27ae77a92caa6b7fa9" };
const TURBO_MM: RemoteFile = RemoteFile { name: "mmproj-Audar-ASR-V1-Turbo.gguf", size: 641773856, sha256: "190459e806938175711779847eb62ea609cd78b8d2ec06fb96a94d69ab37a9be" };
const OPEN: (&str, &str) = ("AudarAI Open License v1.0", "https://www.audarai.com/license/audarai-open-license-v1.0/");
const COMMUNITY: (&str, &str) = ("AudarAI Community License v1.0", "https://www.audarai.com/license/audarai-community-license-v1.0/");
const APACHE: (&str, &str) = ("Apache 2.0", "https://www.apache.org/licenses/LICENSE-2.0");

pub const CATALOG: &[Spec] = &[
    Spec {
        id: "audar-flash-q4", name: "Audar Flash · Light", repo: "audarai/Audar-ASR-V1-Flash", tier: "performance", quant: "Q4_K_M",
        license: OPEN.0, license_url: OPEN.1, wer: 32.0, memory_mb: 950, aliases: &["Abu-Dju/Audar-ASR-V1-Flash"], mmproj: FLASH_MM,
        model: RemoteFile { name: "Audar-ASR-V1-Flash-Q4_K_M.gguf", size: 396700512, sha256: "8b0008ada2f47aaf7c82c10a115f6f964a70ebad71062d491db8c2f6ec8054ed" },
    },
    Spec {
        id: "audar-flash-q8", name: "Audar Flash", repo: "audarai/Audar-ASR-V1-Flash", tier: "performance", quant: "Q8_0",
        license: OPEN.0, license_url: OPEN.1, wer: 32.0, memory_mb: 1200, aliases: &["Abu-Dju/Audar-ASR-V1-Flash"], mmproj: FLASH_MM,
        model: RemoteFile { name: "Audar-ASR-V1-Flash-Q8_0.gguf", size: 639442784, sha256: "1b01c707fcf162ef8e844a89f0833bd0d005933342e0c37fa8da164497a9fb38" },
    },
    Spec {
        id: "audar-turbo-q4", name: "Audar Turbo", repo: "audarai/Audar-ASR-V1-Turbo", tier: "balanced", quant: "Q4_K_M",
        license: COMMUNITY.0, license_url: COMMUNITY.1, wer: 23.2, memory_mb: 2200, aliases: &["Abu-Dju/Audar-ASR-V1-Turbo"], mmproj: TURBO_MM,
        model: RemoteFile { name: "Audar-ASR-V1-Turbo-Q4_K_M.gguf", size: 1282434912, sha256: "c55e3c28225ef6e9b56906a6463af62d34ed417803c45f3b7b20f463af2e8cf4" },
    },
    Spec {
        id: "audar-turbo-q8", name: "Audar Turbo · Max", repo: "audarai/Audar-ASR-V1-Turbo", tier: "accuracy", quant: "Q8_0",
        license: COMMUNITY.0, license_url: COMMUNITY.1, wer: 23.2, memory_mb: 3100, aliases: &["Abu-Dju/Audar-ASR-V1-Turbo"], mmproj: TURBO_MM,
        model: RemoteFile { name: "Audar-ASR-V1-Turbo-Q8_0.gguf", size: 2165034848, sha256: "0a91ab40f6a30db06c4186e2f621f504f4625ba6058e639cc09f1cbefded10d2" },
    },
    Spec {
        id: "qwen3-asr-0.6b", name: "Qwen3-ASR 0.6B", repo: "ggml-org/Qwen3-ASR-0.6B-GGUF", tier: "alternative", quant: "Q8_0",
        license: APACHE.0, license_url: APACHE.1, wer: 42.2, memory_mb: 1150, aliases: &["unslothai/Qwen3-ASR-0.6B-GGUF", "unsloth/Qwen3-ASR-0.6B-GGUF"],
        model: RemoteFile { name: "Qwen3-ASR-0.6B-Q8_0.gguf", size: 804749536, sha256: "05c9e10cecb37f6fc0cac0e786195dba82f12c15021f0b8a09473dbf3b6f090d" },
        mmproj: RemoteFile { name: "mmproj-Qwen3-ASR-0.6B-Q8_0.gguf", size: 214392544, sha256: "3b5e371a03e7d14bc1b5a66f38ff3c5eec3a99b3f96deb72b3814da9adafb16d" },
    },
    Spec {
        id: "qwen3-asr-1.7b", name: "Qwen3-ASR 1.7B", repo: "ggml-org/Qwen3-ASR-1.7B-GGUF", tier: "alternative", quant: "Q8_0",
        license: APACHE.0, license_url: APACHE.1, wer: 33.4, memory_mb: 2800, aliases: &["unslothai/Qwen3-ASR-1.7B-GGUF", "unsloth/Qwen3-ASR-1.7B-GGUF"],
        model: RemoteFile { name: "Qwen3-ASR-1.7B-Q8_0.gguf", size: 2165035232, sha256: "cd5f5ce9d7c9c03ff47d54d7f2726e63a39e61e3001640c5d08b6e4d3aed1e6d" },
        mmproj: RemoteFile { name: "mmproj-Qwen3-ASR-1.7B-Q8_0.gguf", size: 355709376, sha256: "24eaf9a96fa94fe36ed0c1de68d44cccdb3f2229ee614e5b1b5bab951bc37883" },
    },
];

pub fn spec(id: &str) -> Option<&'static Spec> {
    CATALOG.iter().find(|s| s.id == id)
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub model: PathBuf,
    pub mmproj: PathBuf,
    pub bytes: u64,
    /// "sawt" when we own the files (and may delete them), otherwise the cache they live in.
    pub source: String,
}

#[derive(Clone)]
pub struct Store {
    pub dir: PathBuf,
    pub caches: Vec<(String, PathBuf)>,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default();
        let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let hub = env("HF_HUB_CACHE").or_else(|| env("HF_HOME").map(|p| p.join("hub"))).unwrap_or_else(|| home.join(".cache/huggingface/hub"));
        Self { dir, caches: vec![("Unsloth / Hugging Face".into(), hub), ("LM Studio".into(), home.join(".lmstudio/models"))] }
    }

    pub fn path(&self, spec: &Spec, file: &RemoteFile) -> PathBuf {
        self.dir.join(spec.repo.replace('/', "--")).join(file.name)
    }

    /// The same file, already downloaded by another application.
    pub fn cached(&self, file: &RemoteFile) -> Option<PathBuf> {
        self.caches.iter().flat_map(|(_, root)| snapshot_dirs(root)).map(|d| d.join(file.name)).find(|p| size(p) == file.size)
    }

    /// Bytes of an unfinished download that are already on disk; 0 when none was started.
    pub fn partial(&self, spec: &Spec) -> u64 {
        let (model, mmproj) = (self.path(spec, &spec.model), self.path(spec, &spec.mmproj));
        let part = |p: &Path| size(&p.with_extension("part"));
        // The model file comes first, so without any of it nothing was started: the companion file may
        // simply belong to a sibling model.
        let main = size(&model).max(part(&model));
        let side = if size(&mmproj) == spec.mmproj.size { size(&mmproj) } else { part(&mmproj) };
        if main == 0 || main + side >= spec.model.size + spec.mmproj.size { 0 } else { main + side }
    }

    /// Throws an unfinished download away.
    pub fn discard(&self, spec: &Spec) {
        if self.partial(spec) == 0 {
            return;
        }
        let (model, mmproj) = (self.path(spec, &spec.model), self.path(spec, &spec.mmproj));
        for p in [model.with_extension("part"), model, mmproj.with_extension("part")] {
            let _ = std::fs::remove_file(p);
        }
    }

    /// Every usable model on this machine: ours first, then other apps' caches, then unknown ASR pairs.
    pub fn installed(&self) -> Vec<Installed> {
        let mut out: Vec<Installed> = Vec::new();
        for s in CATALOG {
            let own = (self.path(s, &s.model), self.path(s, &s.mmproj));
            if size(&own.0) == s.model.size && size(&own.1) == s.mmproj.size {
                out.push(entry(s.id, s.name, own.0, own.1, "sawt"));
            }
        }
        for (label, root) in &self.caches {
            for dir in snapshot_dirs(root) {
                for (model, mmproj) in pairs(&dir) {
                    let file = file_name(&model);
                    let known = CATALOG.iter().find(|s| s.model.name == file);
                    let (id, name) = match known {
                        Some(s) => (s.id.to_string(), s.name.to_string()),
                        None => (format!("local:{}", model.display()), file.trim_end_matches(".gguf").to_string()),
                    };
                    if !out.iter().any(|i| i.id == id) {
                        out.push(entry(&id, &name, model, mmproj, label));
                    }
                }
            }
        }
        out
    }

    pub fn find(&self, id: &str) -> Option<Installed> {
        self.installed().into_iter().find(|i| i.id == id)
    }

    /// Deletes files we downloaded. Never touches another application's cache.
    pub fn delete(&self, id: &str) -> std::io::Result<()> {
        let Some(s) = spec(id) else { return Ok(()) };
        let _ = std::fs::remove_file(self.path(s, &s.model));
        let shared = CATALOG.iter().any(|o| o.id != id && o.mmproj.name == s.mmproj.name && self.path(o, &o.model).exists());
        if !shared {
            let _ = std::fs::remove_file(self.path(s, &s.mmproj));
        }
        if self.path(s, &s.model).exists() {
            return Err(std::io::Error::other("file is in use"));
        }
        Ok(())
    }
}

fn entry(id: &str, name: &str, model: PathBuf, mmproj: PathBuf, source: &str) -> Installed {
    Installed { id: id.into(), name: name.into(), bytes: size(&model) + size(&mmproj), model, mmproj, source: source.into() }
}

fn size(p: &Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()
}

fn subdirs(p: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()
}

/// Hugging Face: hub/models--org--name/snapshots/<rev>; LM Studio: models/org/name.
fn snapshot_dirs(root: &Path) -> Vec<PathBuf> {
    subdirs(root)
        .into_iter()
        .filter(|d| !file_name(d).starts_with('.'))
        .flat_map(|d| if d.join("snapshots").is_dir() { subdirs(&d.join("snapshots")) } else { subdirs(&d) })
        .collect()
}

/// Speech models are recognisable by name; anything else in those caches is a chat or vision model.
fn pairs(dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    let files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| file_name(p).to_lowercase().ends_with(".gguf") && size(p) > 1 << 20)
        .collect();
    let (mm, models): (Vec<_>, Vec<_>) = files.into_iter().partition(|p| file_name(p).to_lowercase().starts_with("mmproj"));
    let Some(best) = mm.iter().min_by_key(|p| size(p)) else { return vec![] };
    models.into_iter().filter(|p| file_name(p).to_lowercase().contains("asr")).map(|p| (p, best.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfinished_downloads_survive_and_can_be_discarded() {
        let store = Store { dir: std::env::temp_dir().join(format!("sawt-part-{}", std::process::id())), caches: vec![] };
        let (q4, q8) = (spec("audar-flash-q4").unwrap(), spec("audar-flash-q8").unwrap());
        assert_eq!(store.partial(q4), 0);
        let part = store.path(q4, &q4.model).with_extension("part");
        std::fs::create_dir_all(part.parent().unwrap()).unwrap();
        std::fs::write(&part, [0; 500]).unwrap();
        // The companion file is shared: its bytes alone must not make the sibling look started.
        std::fs::write(store.path(q4, &q4.mmproj).with_extension("part"), [0; 70]).unwrap();
        assert_eq!((store.partial(q4), store.partial(q8)), (570, 0));
        store.discard(q8);
        assert_eq!(store.partial(q4), 570);
        store.discard(q4);
        assert_eq!(store.partial(q4), 0);
        assert!(!part.exists());
        std::fs::remove_dir_all(&store.dir).unwrap();
    }

    #[test]
    fn discovers_other_apps_models_and_ignores_the_rest() {
        let root = std::env::temp_dir().join(format!("sawt-models-{}", std::process::id()));
        let snap = root.join("hub/models--unslothai--Qwen3-ASR-0.6B-GGUF/snapshots/abc");
        let chat = root.join("hub/models--unsloth--gemma/snapshots/abc");
        for d in [&snap, &chat] { std::fs::create_dir_all(d).unwrap(); }
        let big = vec![0u8; (1 << 20) + 1];
        std::fs::write(snap.join("Qwen3-ASR-0.6B-Q8_0.gguf"), &big).unwrap();
        std::fs::write(snap.join("mmproj-Qwen3-ASR-0.6B-Q8_0.gguf"), &big).unwrap();
        std::fs::write(chat.join("gemma.gguf"), &big).unwrap();
        std::fs::write(chat.join("mmproj-gemma.gguf"), &big).unwrap();
        let store = Store { dir: root.join("own"), caches: vec![("HF".into(), root.join("hub"))] };
        let got = store.installed();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].id.as_str(), got[0].source.as_str()), ("qwen3-asr-0.6b", "HF"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
