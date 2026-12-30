//! Power state, child-process housekeeping and resource measurements.
use serde::Serialize;
use std::collections::HashMap;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Performance::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Power {
    pub on_battery: bool,
    pub has_battery: bool,
    pub percent: u8,
    pub saver: bool,
}

pub fn power() -> Power {
    let mut s = SYSTEM_POWER_STATUS::default();
    let ok = unsafe { GetSystemPowerStatus(&mut s) }.is_ok();
    Power {
        on_battery: ok && s.ACLineStatus == 0,
        has_battery: ok && s.BatteryFlag & 128 == 0,
        percent: if s.BatteryLifePercent <= 100 { s.BatteryLifePercent } else { 100 },
        saver: s.SystemStatusFlag == 1,
    }
}

/// (total, available) physical memory in MiB.
pub fn memory() -> (u64, u64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut m) };
    (m.ullTotalPhys >> 20, m.ullAvailPhys >> 20)
}

/// Ties child processes to ours: whatever happens to SAWT, no engine is ever left running.
pub struct Job(HANDLE);
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Job {
    pub fn new() -> Option<Self> {
        unsafe {
            let h = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(h, JobObjectExtendedLimitInformation, (&raw const info).cast(), size_of_val(&info) as u32).ok()?;
            Some(Self(h))
        }
    }
}

pub struct WinHost(pub Option<Job>);

impl sawt_core::engine::Host for WinHost {
    fn prepare(&self, cmd: &mut Command) {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    fn adopt(&self, child: &Child) {
        if let Some(j) = &self.0 {
            unsafe { let _ = AssignProcessToJobObject(j.0, HANDLE(child.as_raw_handle())); }
        }
    }
}

#[derive(Default, Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// Percent of the whole CPU.
    pub cpu: f32,
    pub ram_mb: f32,
    pub gpu: f32,
    pub vram_mb: f32,
}

/// Measures given processes between two calls. Runs only while the performance panel is open.
#[derive(Default)]
pub struct Meter {
    last: HashMap<u32, (u64, Instant)>,
    gpu: Option<GpuQuery>,
}

struct GpuQuery {
    query: PDH_HQUERY,
    engine: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
}
unsafe impl Send for GpuQuery {}

impl Drop for GpuQuery {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

impl GpuQuery {
    unsafe fn open() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
            return None;
        }
        let add = |path: &str| {
            let mut c = PDH_HCOUNTER::default();
            (PdhAddEnglishCounterW(query, PCWSTR(wide(path).as_ptr()), 0, &mut c) == 0).then_some(c)
        };
        let engine = add("\\GPU Engine(*)\\Utilization Percentage")?;
        let memory = add("\\GPU Process Memory(*)\\Dedicated Usage")?;
        PdhCollectQueryData(query);
        Some(Self { query, engine, memory })
    }

    unsafe fn read(&self, counter: PDH_HCOUNTER, pids: &[u32]) -> Vec<f64> {
        let (mut bytes, mut count) = (0u32, 0u32);
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None);
        if bytes == 0 {
            return vec![];
        }
        let mut buf = vec![0u64; bytes as usize / 8 + 1];
        let items = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, Some(items)) != 0 {
            return vec![];
        }
        let tags: Vec<String> = pids.iter().map(|p| format!("pid_{p}_")).collect();
        std::slice::from_raw_parts(items, count as usize)
            .iter()
            .filter(|i| i.szName.to_string().is_ok_and(|n| tags.iter().any(|t| n.starts_with(t.as_str()))))
            .map(|i| i.FmtValue.Anonymous.doubleValue)
            .collect()
    }
}

impl Meter {
    pub fn read(&mut self, pids: &[u32]) -> Usage {
        let mut u = Usage::default();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        for &pid in pids {
            unsafe {
                let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
                let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
                if GetProcessMemoryInfo(h, (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(), size_of_val(&m) as u32).is_ok() {
                    u.ram_mb += m.WorkingSetSize as f32 / 1048576.0;
                }
                let (mut a, mut b, mut k, mut us) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
                if GetProcessTimes(h, &mut a, &mut b, &mut k, &mut us).is_ok() {
                    let t = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
                    let total = t(k) + t(us);
                    if let Some((prev, at)) = self.last.insert(pid, (total, Instant::now())) {
                        let wall = at.elapsed().as_secs_f32().max(0.001);
                        u.cpu += (total.saturating_sub(prev)) as f32 / 1e7 / wall / cores * 100.0;
                    }
                }
                let _ = CloseHandle(h);
            }
        }
        unsafe {
            if self.gpu.is_none() {
                self.gpu = GpuQuery::open();
            }
            if let Some(g) = &self.gpu {
                PdhCollectQueryData(g.query);
                u.gpu = g.read(g.engine, pids).into_iter().fold(0.0, f64::max) as f32;
                u.vram_mb = (g.read(g.memory, pids).into_iter().sum::<f64>() / 1048576.0) as f32;
            }
        }
        u
    }
}
