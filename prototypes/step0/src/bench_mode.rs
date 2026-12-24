//! Prototype F — banc multi-onglets CEF : états ACTIVE / WARM / PARKED / COLD,
//! mémoire de l'arbre de processus AERO-STEP0 (Toolhelp32 +
//! GetProcessMemoryInfo, recoupé par PowerShell), temps de création, de
//! bascule WARM et de restauration PARKED/COLD, cycles de stabilité,
//! scénarios 10 / 30 / 50 onglets et scénario « tous vivants » (--all-live).
//!
//! Modèle : un `Browser` CEF par onglet vivant, tous enfants de la même
//! fenêtre hôte. ACTIVE = visible ; WARM = `was_hidden(1)` + HWND masqué ;
//! PARKED = `Browser` fermé, fiche en mémoire (URL, type) ; COLD = fiche
//! persistée sur disque puis recréée. Plafond WARM : `--k-warm` (défaut 2).
//!
//! Toute la machine à états s'exécute sur le thread UI via un timer Win32 ;
//! le verrou d'état n'est jamais tenu pendant un appel Win32/CEF susceptible
//! de rappeler les hooks (on_after_created, on_load_end, on_before_close).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use cef::*;

use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::UpdateWindow;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetClientRect, KillTimer, SetForegroundWindow,
    SetTimer, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, WM_CLOSE, WM_DESTROY, WM_SIZE, WM_TIMER,
    WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};

use crate::cef_common::{self, ModeHooks, Options, ProtoClient, Shared};
use crate::util::{self, default_local_dir, parse_json_strict, write_file, Json};

const BENCH_CLASS: &str = "AeroStep0Bench";
const TIMER_ID: usize = 1;
const TICK_MS: u32 = 25;
const TIMEOUT_CREATE_MS: u64 = 45_000;
const TIMEOUT_ACTIVATE_MS: u64 = 45_000;
const TIMEOUT_CLOSE_MS: u64 = 12_000;
const SETTLE_OPEN_MS: u64 = 1_200;
const TABS_PER_CYCLE: usize = 4;

static BENCH: OnceLock<Arc<Mutex<BenchCtx>>> = OnceLock::new();
static BENCH_HOOKS: OnceLock<Arc<BenchHooks>> = OnceLock::new();
static BENCH_FINISHED: AtomicBool = AtomicBool::new(false);
static TRACE_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Trace persistante, ecrite ligne par ligne (append + fermeture immediate).
/// Quand `--out` est fourni, la trace est ecrite a cote du rapport
/// (`<rapport>.trace.log`) pour rester lisible meme si le processus est arrete
/// avant `finish_bench`. Sans `--out` : `%LOCALAPPDATA%\AERO\step0\logs\bench-trace.log`.
fn trace_line(msg: &str) {
    use std::io::Write;
    let path = TRACE_PATH
        .get()
        .cloned()
        .unwrap_or_else(|| default_local_dir("logs").join("bench-trace.log"));
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(f, "{msg}");
    }
}

// ---------------------------------------------------------------------------
// Modèle d'onglet et machine à états.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TabState {
    Active,
    Warm,
    Parked,
    Cold,
}

impl TabState {
    fn as_str(self) -> &'static str {
        match self {
            TabState::Active => "ACTIVE",
            TabState::Warm => "WARM",
            TabState::Parked => "PARKED",
            TabState::Cold => "COLD",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RestoreKind {
    None,
    Initial,
    Parked,
    Cold,
}

struct BenchTab {
    index: usize,
    kind: &'static str,
    url: String,
    state: TabState,
    browser: Option<Browser>,
    browser_id: Option<i32>,
    hwnd: HWND,
    last_used: u64,
    load_started: Option<Instant>,
    restore_kind: RestoreKind,
    cycle_record: bool,
    loaded: bool,
    loads: u32,
    activations: u32,
    initial_load_ms: Option<f64>,
    parked_restore_ms: Option<f64>,
    last_activation_ms: Option<f64>,
}

struct PendingCreate {
    idx: usize,
    kind: RestoreKind,
    cycle: bool,
}

#[derive(Clone)]
struct CloseJob {
    idx: usize,
    id: i32,
    hwnd: HWND,
    browser: Option<Browser>,
}

#[derive(Clone, Copy)]
struct HideJob {
    hwnd: HWND,
}

enum OsJob {
    OpenTab {
        idx: usize,
        url: String,
        hide: Option<HideJob>,
        park: Vec<CloseJob>,
    },
    ActivateWarm {
        idx: usize,
        cycle: bool,
        hwnd: HWND,
        browser: Option<Browser>,
        hide: Option<HideJob>,
        park: Vec<CloseJob>,
    },
    ActivateParked {
        idx: usize,
        url: String,
        hide: Option<HideJob>,
        park: Vec<CloseJob>,
    },
    CloseTabs(Vec<CloseJob>),
}

impl OsJob {
    fn label(&self) -> String {
        match self {
            OsJob::OpenTab { idx, park, .. } => format!("OpenTab idx={idx} park={}", park.len()),
            OsJob::ActivateWarm { idx, park, .. } => {
                format!("ActivateWarm idx={idx} park={}", park.len())
            }
            OsJob::ActivateParked { idx, park, .. } => {
                format!("ActivateParked idx={idx} park={}", park.len())
            }
            OsJob::CloseTabs(jobs) => format!("CloseTabs n={}", jobs.len()),
        }
    }
}

fn wait_label(kind: &WaitKind) -> String {
    match kind {
        WaitKind::Simple => "Simple".to_string(),
        WaitKind::Created { idx } => format!("Created idx={idx}"),
        WaitKind::Activated { idx } => format!("Activated idx={idx}"),
        WaitKind::Closes => "Closes".to_string(),
    }
}

#[derive(Default)]
struct OsResult {
    error: Option<String>,
    error_idx: Option<usize>,
    warm: Option<(usize, bool, f64)>,
}

#[derive(Clone)]
enum WaitKind {
    Simple,
    Created { idx: usize },
    Activated { idx: usize },
    Closes,
}

#[derive(Clone)]
struct Wait {
    kind: WaitKind,
    until: Instant,
    min_until: Option<Instant>,
}

enum Step {
    Snapshot { label: String, pwsh: bool },
    Verify { label: &'static str },
    Wait { ms: u64 },
    CreateTab { idx: usize },
    Activate { idx: usize, cycle: bool },
    StartCycle { tour: usize },
    EndCycle { tour: usize },
    PersistCold,
    CloseAll,
    RestoreCold { idx: usize },
    Finish,
}

struct MemProc {
    pid: u32,
    ws: u64,
    private: u64,
}

struct PwshMem {
    n: u64,
    ws: u64,
    private: u64,
}

struct Snapshot {
    label: String,
    t_ms: f64,
    living: usize,
    active: usize,
    warm: usize,
    parked: usize,
    cold: usize,
    procs: Vec<MemProc>,
    total_ws: u64,
    total_private: u64,
    pwsh: Option<PwshMem>,
    tabs_alive: usize,
}

struct Check {
    name: String,
    pass: bool,
    detail: String,
}

struct CycleRound {
    tour: usize,
    samples_ms: Vec<f64>,
}

struct SnapshotCounts {
    living: usize,
    active: usize,
    warm: usize,
    parked: usize,
    cold: usize,
}

struct BenchCtx {
    opts: Options,
    hwnd: HWND,
    tabs: Vec<BenchTab>,
    by_browser: HashMap<i32, usize>,
    pending_create: VecDeque<PendingCreate>,
    pending_closes: HashSet<i32>,
    seq: u64,
    active_tab: Option<usize>,
    steps: VecDeque<Step>,
    wait: Option<Wait>,
    started: Instant,
    lifecycle: Vec<String>,
    snapshots: Vec<Snapshot>,
    open_times_ms: Vec<f64>,
    warm_switches_ms: Vec<f64>,
    parked_restores_ms: Vec<f64>,
    cycle_rounds: Vec<CycleRound>,
    cycle_current_times: Vec<f64>,
    checks: Vec<Check>,
    errors: Vec<String>,
    timeouts: usize,
    unexpected_closes: usize,
    load_end_count: usize,
    cold_restore_ms: Option<f64>,
    cold_session_path: PathBuf,
    cold_session_bytes: usize,
    cold_session_tabs: usize,
    max_living_seen: usize,
    finished: bool,
    out_path: Option<PathBuf>,
    window_created_ms: f64,
}

// HWND et Browser ne sont manipulés que sur le thread UI ; le verrou protège
// uniquement l'état partagé avec les callbacks CEF (eux aussi sur le thread UI).
unsafe impl Send for BenchCtx {}

fn ms_since(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn opts_trace_path(opts: &Options) -> PathBuf {
    match &opts.out {
        Some(p) => {
            let mut os = p.as_os_str().to_owned();
            os.push(".trace.log");
            PathBuf::from(os)
        }
        None => default_local_dir("logs").join("bench-trace.log"),
    }
}

impl BenchCtx {
    fn new(opts: Options) -> Arc<Mutex<Self>> {
        let n = opts.tabs;
        let (heavy, medium) = if opts.all_live && n == 10 {
            // Même mélange que le scénario 10 onglets pour rester comparable.
            (1usize, 2usize)
        } else {
            ((n * 12 + 50) / 100, (n * 28) / 100)
        };
        let heavy = heavy.min(n);
        let medium = medium.min(n - heavy);
        let _light = n - heavy - medium;
        let mut tabs = Vec::with_capacity(n);
        for i in 0..n {
            let kind = if i < heavy {
                "heavy"
            } else if i < heavy + medium {
                "medium"
            } else {
                "light"
            };
            tabs.push(BenchTab {
                index: i,
                kind,
                url: format!("aero://bench/tab.html?kind={kind}&i={i}"),
                state: TabState::Parked,
                browser: None,
                browser_id: None,
                hwnd: ptr::null_mut(),
                last_used: 0,
                load_started: None,
                restore_kind: RestoreKind::None,
                cycle_record: false,
                loaded: false,
                loads: 0,
                activations: 0,
                initial_load_ms: None,
                parked_restore_ms: None,
                last_activation_ms: None,
            });
        }
        let mut steps: VecDeque<Step> = VecDeque::new();
        steps.push_back(Step::Snapshot {
            label: "baseline".to_string(),
            pwsh: true,
        });
        if opts.all_live {
            for i in 0..n {
                steps.push_back(Step::CreateTab { idx: i });
            }
            steps.push_back(Step::Wait { ms: SETTLE_OPEN_MS });
            steps.push_back(Step::Snapshot {
                label: "all_live_after_open".to_string(),
                pwsh: true,
            });
            steps.push_back(Step::Verify { label: "all_live" });
            steps.push_back(Step::CloseAll);
            steps.push_back(Step::Wait { ms: 600 });
            steps.push_back(Step::Snapshot {
                label: "after_close".to_string(),
                pwsh: true,
            });
            steps.push_back(Step::Verify { label: "all_closed" });
        } else {
            for i in 0..n {
                steps.push_back(Step::CreateTab { idx: i });
            }
            steps.push_back(Step::Wait { ms: SETTLE_OPEN_MS });
            steps.push_back(Step::Snapshot {
                label: "after_open".to_string(),
                pwsh: true,
            });
            steps.push_back(Step::Verify { label: "after_open" });
            for i in 0..n {
                steps.push_back(Step::Activate { idx: i, cycle: false });
            }
            steps.push_back(Step::Wait { ms: 600 });
            steps.push_back(Step::Snapshot {
                label: "after_sweep".to_string(),
                pwsh: false,
            });
            steps.push_back(Step::Verify { label: "after_sweep" });
            for t in 0..opts.cycles {
                steps.push_back(Step::StartCycle { tour: t });
            }
            steps.push_back(Step::Wait { ms: 500 });
            steps.push_back(Step::Snapshot {
                label: "after_cycles".to_string(),
                pwsh: false,
            });
            steps.push_back(Step::Verify { label: "after_cycles" });
            steps.push_back(Step::PersistCold);
            steps.push_back(Step::Snapshot {
                label: "before_close".to_string(),
                pwsh: false,
            });
            steps.push_back(Step::CloseAll);
            steps.push_back(Step::Wait { ms: 700 });
            steps.push_back(Step::Snapshot {
                label: "after_close".to_string(),
                pwsh: true,
            });
            steps.push_back(Step::Verify { label: "all_closed" });
            steps.push_back(Step::RestoreCold { idx: 0 });
            steps.push_back(Step::Wait { ms: 300 });
            steps.push_back(Step::Snapshot {
                label: "after_cold_restore".to_string(),
                pwsh: false,
            });
            steps.push_back(Step::Verify { label: "cold_active" });
            steps.push_back(Step::CloseAll);
            steps.push_back(Step::Wait { ms: 600 });
            steps.push_back(Step::Snapshot {
                label: "final".to_string(),
                pwsh: false,
            });
            steps.push_back(Step::Verify { label: "final_closed" });
        }
        steps.push_back(Step::Finish);
        let cold_session_path = default_local_dir("profile").join("bench-session-cold.json");
        let ctx = BenchCtx {
            opts,
            hwnd: ptr::null_mut(),
            tabs,
            by_browser: HashMap::new(),
            pending_create: VecDeque::new(),
            pending_closes: HashSet::new(),
            seq: 0,
            active_tab: None,
            steps,
            wait: None,
            started: Instant::now(),
            lifecycle: Vec::new(),
            snapshots: Vec::new(),
            open_times_ms: Vec::new(),
            warm_switches_ms: Vec::new(),
            parked_restores_ms: Vec::new(),
            cycle_rounds: Vec::new(),
            cycle_current_times: Vec::new(),
            checks: Vec::new(),
            errors: Vec::new(),
            timeouts: 0,
            unexpected_closes: 0,
            load_end_count: 0,
            cold_restore_ms: None,
            cold_session_path,
            cold_session_bytes: 0,
            cold_session_tabs: 0,
            max_living_seen: 0,
            finished: false,
            out_path: None,
            window_created_ms: 0.0,
        };
        let trace_path = opts_trace_path(&ctx.opts);
        let _ = TRACE_PATH.set(trace_path.clone());
        if let Some(parent) = trace_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&trace_path, b"");
        trace_line(&format!(
            "bench_ctx_new onglets={} k_warm={} cycles={} all_live={} arch={} trace={}",
            ctx.opts.tabs,
            ctx.opts.k_warm,
            ctx.opts.cycles,
            ctx.opts.all_live,
            std::env::consts::ARCH,
            trace_path.display()
        ));
        Arc::new(Mutex::new(ctx))
    }

    fn elapsed_ms(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.0
    }

    fn log(&mut self, msg: String) {
        let line = format!("{:.0} {msg}", self.elapsed_ms());
        trace_line(&line);
        if self.lifecycle.len() < 4000 {
            self.lifecycle.push(line);
        }
    }

    fn counts(&self) -> SnapshotCounts {
        let living = self.tabs.iter().filter(|t| t.browser.is_some()).count();
        let active = self
            .tabs
            .iter()
            .filter(|t| t.state == TabState::Active && t.browser.is_some())
            .count();
        let warm = self
            .tabs
            .iter()
            .filter(|t| t.state == TabState::Warm && t.browser.is_some())
            .count();
        let parked = self
            .tabs
            .iter()
            .filter(|t| t.state == TabState::Parked)
            .count();
        let cold = self
            .tabs
            .iter()
            .filter(|t| t.state == TabState::Cold)
            .count();
        SnapshotCounts {
            living,
            active,
            warm,
            parked,
            cold,
        }
    }

    fn warm_cap(&self) -> usize {
        if self.opts.all_live {
            usize::MAX
        } else {
            self.opts.k_warm
        }
    }

    /// Passe en PARKED les WARM les moins récemment utilisés au-delà du
    /// plafond. Retourne les fermetures à exécuter hors verrou.
    fn enforce_warm_cap(&mut self) -> Vec<CloseJob> {
        let cap = self.warm_cap();
        let mut jobs = Vec::new();
        loop {
            let warm_count = self
                .tabs
                .iter()
                .filter(|t| t.state == TabState::Warm)
                .count();
            if warm_count <= cap {
                break;
            }
            let victim = self
                .tabs
                .iter()
                .enumerate()
                .filter(|(_, t)| t.state == TabState::Warm && t.browser.is_some())
                .min_by_key(|(_, t)| t.last_used)
                .map(|(i, _)| i);
            let Some(vi) = victim else { break };
            let id = self.tabs[vi].browser_id.unwrap_or(-1);
            let hwnd = self.tabs[vi].hwnd;
            let browser = self.tabs[vi].browser.clone();
            self.tabs[vi].state = TabState::Parked;
            if id >= 0 {
                self.pending_closes.insert(id);
            }
            self.log(format!(
                "tab_park idx={vi} kind={} (plafond WARM={cap})",
                self.tabs[vi].kind
            ));
            jobs.push(CloseJob {
                idx: vi,
                id,
                hwnd,
                browser,
            });
        }
        jobs
    }

    /// Dégrade l'onglet ACTIVE courant en WARM et retourne la tâche de masquage.
    fn demote_active(&mut self) -> Option<HideJob> {
        let cur = self.active_tab?;
        if self.tabs[cur].state != TabState::Active {
            return None;
        }
        self.tabs[cur].state = TabState::Warm;
        if self.tabs[cur].browser.is_some() {
            Some(HideJob {
                hwnd: self.tabs[cur].hwnd,
            })
        } else {
            None
        }
    }

    fn start_create_common(&mut self, idx: usize, kind: RestoreKind, cycle: bool) {
        let now = Instant::now();
        self.seq += 1;
        let seq = self.seq;
        let tab = &mut self.tabs[idx];
        tab.state = TabState::Active;
        tab.load_started = Some(now);
        tab.loaded = false;
        tab.restore_kind = kind;
        tab.cycle_record = cycle;
        tab.last_used = seq;
        self.active_tab = Some(idx);
        self.pending_create.push_back(PendingCreate { idx, kind, cycle });
        self.log(format!(
            "tab_{} idx={idx} kind={}",
            match kind {
                RestoreKind::Cold => "cold_restore_start",
                RestoreKind::Parked => "restore_start",
                _ => "create_start",
            },
            self.tabs[idx].kind
        ));
    }

    // --- Hooks CEF (thread UI, verrou pris brièvement) ---

    fn after_created(&mut self, browser: &mut Browser) {
        let Some(p) = self.pending_create.pop_front() else {
            self.errors
                .push("browser cree sans onglet en attente".to_string());
            return;
        };
        let id = browser.identifier();
        let host = browser.host();
        let child: HWND = host
            .as_ref()
            .map(|h| h.window_handle().0.cast())
            .unwrap_or(ptr::null_mut());
        if p.idx >= self.tabs.len() {
            return;
        }
        {
            let tab = &mut self.tabs[p.idx];
            tab.browser = Some(browser.clone());
            tab.browser_id = Some(id);
            tab.hwnd = child;
            tab.restore_kind = p.kind;
            tab.cycle_record = p.cycle;
        }
        self.by_browser.insert(id, p.idx);
        if self.tabs[p.idx].state == TabState::Active {
            if let Some(h) = host.as_ref() {
                h.was_hidden(0);
            }
            let (cw, ch) = cef_common::window_client_size(self.hwnd);
            if !child.is_null() {
                unsafe {
                    SetWindowPos(
                        child,
                        ptr::null_mut(),
                        0,
                        0,
                        cw,
                        ch,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    ShowWindow(child, SW_SHOWNOACTIVATE);
                }
            }
        } else {
            if let Some(h) = host.as_ref() {
                h.was_hidden(1);
            }
            if !child.is_null() {
                unsafe {
                    ShowWindow(child, SW_HIDE);
                }
            }
        }
        let living = self.tabs.iter().filter(|t| t.browser.is_some()).count();
        if living > self.max_living_seen {
            self.max_living_seen = living;
        }
        self.log(format!(
            "tab_created idx={} browser_id={id} hwnd={child:?} living={living}",
            p.idx
        ));
    }

    fn after_load_end(&mut self, browser_id: i32, http_status: i32) {
        let Some(&idx) = self.by_browser.get(&browser_id) else {
            return;
        };
        self.load_end_count += 1;
        let elapsed = self.tabs[idx]
            .load_started
            .map(ms_since)
            .unwrap_or_default();
        let (kind, cycle) = {
            let tab = &mut self.tabs[idx];
            tab.loaded = true;
            tab.loads += 1;
            (tab.restore_kind, tab.cycle_record)
        };
        {
            let tab = &mut self.tabs[idx];
            match kind {
                RestoreKind::Initial => {
                    if tab.initial_load_ms.is_none() {
                        tab.initial_load_ms = Some(elapsed);
                        self.open_times_ms.push(elapsed);
                    }
                }
                RestoreKind::Parked => {
                    tab.parked_restore_ms = Some(elapsed);
                    tab.last_activation_ms = Some(elapsed);
                    if cycle {
                        self.cycle_current_times.push(elapsed);
                    } else {
                        self.parked_restores_ms.push(elapsed);
                    }
                }
                RestoreKind::Cold => {
                    tab.last_activation_ms = Some(elapsed);
                    self.cold_restore_ms = Some(elapsed);
                }
                RestoreKind::None => {}
            }
        }
        self.log(format!(
            "load_end idx={idx} kind={kind:?} status={http_status} ms={elapsed:.1}"
        ));
    }

    fn after_closed(&mut self, browser_id: i32) {
        let expected = self.pending_closes.remove(&browser_id);
        if let Some(idx) = self.by_browser.remove(&browser_id) {
            let was_state = self.tabs[idx].state;
            {
                let tab = &mut self.tabs[idx];
                tab.browser = None;
                tab.browser_id = None;
                tab.hwnd = ptr::null_mut();
                tab.loaded = false;
            }
            if !expected && matches!(was_state, TabState::Active | TabState::Warm) {
                self.unexpected_closes += 1;
            }
            let state = self.tabs[idx].state.as_str();
            self.log(format!(
                "tab_closed idx={idx} browser_id={browser_id} expected={expected} state={state}"
            ));
        }
    }

    fn after_console(&mut self, _msg: &str) {}

    // --- Attentes ---

    fn wait_status(&self, wait: &Wait) -> (bool, bool) {
        // (termine, expire)
        let now = Instant::now();
        let done = match &wait.kind {
            WaitKind::Simple => now >= wait.until,
            WaitKind::Created { idx } | WaitKind::Activated { idx } => {
                let Some(t) = self.tabs.get(*idx) else { return (true, false) };
                t.loaded && t.browser.is_some()
            }
            WaitKind::Closes => {
                let live = self.tabs.iter().filter(|t| t.browser.is_some()).count();
                let cleared = self.pending_closes.is_empty() && live == 0;
                let grace = wait.min_until.map(|m| now >= m).unwrap_or(true);
                cleared && grace
            }
        };
        if done {
            (true, false)
        } else if now >= wait.until {
            (false, true)
        } else {
            (false, false)
        }
    }

    fn on_wait_timeout(&mut self, wait: &Wait) {
        self.timeouts += 1;
        match &wait.kind {
            WaitKind::Simple => {}
            WaitKind::Created { idx } => {
                let msg = format!("timeout_creation idx={idx}");
                self.errors.push(msg.clone());
                self.log(msg);
                if let Some(t) = self.tabs.get_mut(*idx) {
                    t.loaded = true;
                    if t.browser.is_none() {
                        t.state = TabState::Parked;
                    }
                }
                self.pending_create.retain(|p| p.idx != *idx);
            }
            WaitKind::Activated { idx } => {
                let msg = format!("timeout_activation idx={idx}");
                self.errors.push(msg.clone());
                self.log(msg);
                if let Some(t) = self.tabs.get_mut(*idx) {
                    t.loaded = true;
                }
            }
            WaitKind::Closes => {
                let live = self.tabs.iter().filter(|t| t.browser.is_some()).count();
                let msg = format!(
                    "timeout_fermeture live={live} pending_closes={}",
                    self.pending_closes.len()
                );
                self.errors.push(msg.clone());
                self.log(msg);
            }
        }
    }

    // --- Exécution d'une étape ---

    fn verify(&mut self, label: &'static str) {
        let c = self.counts();
        let n = self.tabs.len();
        let live_total = c.active + c.warm;
        let (pass, detail) = match label {
            "after_open" => {
                let expected = if self.opts.all_live {
                    n
                } else {
                    (1 + self.opts.k_warm).min(n)
                };
                let capped = if self.opts.all_live {
                    true
                } else {
                    c.warm <= self.opts.k_warm
                };
                (
                    c.living == expected && c.active == 1 && capped,
                    format!(
                        "vivants={} attendus={expected} actifs={} warm={} (plafond {}) parked={} cold={}",
                        c.living, c.active, c.warm, self.opts.k_warm, c.parked, c.cold
                    ),
                )
            }
            "after_sweep" | "after_cycles" => {
                let max_live = (1 + self.opts.k_warm).min(n);
                (
                    c.living <= max_live && c.active == 1 && c.warm <= self.opts.k_warm,
                    format!(
                        "vivants={} max={max_live} actifs={} warm={} parked={}",
                        c.living, c.active, c.warm, c.parked
                    ),
                )
            }
            "all_live" => (
                c.living == n && c.active == 1 && c.warm == n.saturating_sub(1),
                format!("vivants={} attendus={n} actifs={} warm={}", c.living, c.active, c.warm),
            ),
            "all_closed" => (
                live_total == 0 && c.living == 0 && self.pending_closes.is_empty(),
                format!(
                    "vivants={} pending_closes={}",
                    c.living,
                    self.pending_closes.len()
                ),
            ),
            "cold_active" => {
                let ok = self
                    .tabs
                    .first()
                    .map(|t| t.state == TabState::Active && t.browser.is_some() && t.loaded)
                    .unwrap_or(false);
                (
                    ok,
                    format!(
                        "onglet0 etat={} browser={} charge={} cold_restore_ms={:?}",
                        self.tabs.first().map(|t| t.state.as_str()).unwrap_or("-"),
                        self.tabs.first().map(|t| t.browser.is_some()).unwrap_or(false),
                        self.tabs.first().map(|t| t.loaded).unwrap_or(false),
                        self.cold_restore_ms
                    ),
                )
            }
            "final_closed" => (
                c.living == 0 && self.pending_closes.is_empty(),
                format!("vivants={} pending_closes={}", c.living, self.pending_closes.len()),
            ),
            _ => (true, String::new()),
        };
        self.checks.push(Check {
            name: format!("verif_{label}"),
            pass,
            detail,
        });
        self.log(format!("check {label} pass={pass}"));
    }

    fn prepare_snapshot(&mut self, label: String) -> (String, SnapshotCounts) {
        let c = self.counts();
        self.log(format!("snapshot {label}"));
        (label, c)
    }

    fn push_cold_session(&mut self) {
        let mut tabs_json = Vec::new();
        for t in &self.tabs {
            tabs_json.push(
                Json::obj()
                    .set("index", t.index as i64)
                    .set("kind", t.kind)
                    .set("url", t.url.clone())
                    .set("title", format!("Onglet {} ({})", t.index + 1, t.kind)),
            );
        }
        let doc = Json::obj()
            .set("version", 1i64)
            .set("saved_at_unix_ms", util::unix_ms() as i64)
            .set("tabs", Json::Arr(tabs_json));
        let text = doc.to_pretty();
        let n = self.tabs.len();
        match write_file(&self.cold_session_path, &text) {
            Ok(()) => {
                self.cold_session_bytes = text.len();
                self.cold_session_tabs = n;
                for t in &mut self.tabs {
                    if t.state == TabState::Parked {
                        t.state = TabState::Cold;
                    }
                }
                self.log(format!(
                    "cold_session_written path={} tabs={n} bytes={}",
                    self.cold_session_path.display(),
                    text.len()
                ));
            }
            Err(e) => {
                let msg = format!("cold_session_write_failed {e}");
                self.errors.push(msg.clone());
                self.log(msg);
            }
        }
    }

    fn read_cold_url(&mut self, idx: usize) -> Option<String> {
        let text = std::fs::read_to_string(&self.cold_session_path).ok()?;
        let doc = parse_json_strict(&text, 8).ok()?;
        let tabs = match doc.get("tabs") {
            Some(Json::Arr(list)) => list,
            _ => return None,
        };
        let mut chosen: Option<&Json> = None;
        for item in tabs {
            if item.get("index").and_then(|v| v.as_i64()) == Some(idx as i64) {
                chosen = Some(item);
                break;
            }
        }
        let item = chosen.or_else(|| tabs.first())?;
        item.get("url").and_then(|v| v.as_str()).map(|s| s.to_string())
    }
}

// ---------------------------------------------------------------------------
// Exécution des appels Win32/CEF hors verrou.
// ---------------------------------------------------------------------------

fn hide_tab_now(job: &HideJob) {
    if !job.hwnd.is_null() {
        unsafe {
            ShowWindow(job.hwnd, SW_HIDE);
        }
    }
}

fn close_tab_now(shared: &Arc<Shared>, job: &CloseJob) {
    let _ = shared;
    trace_line(&format!(
        "close_tab_begin idx={} id={} job_hwnd={:?}",
        job.idx, job.id, job.hwnd
    ));
    if let Some(host) = job.browser.as_ref().and_then(|b| b.host()) {
        let child: HWND = host.window_handle().0.cast();
        if !child.is_null() {
            unsafe {
                ShowWindow(child, SW_HIDE);
            }
        }
        // `close_browser` declenche DoClose ; le hook on_do_close du banc
        // detruit le HWND CEF enfant de CET onglet et retourne true, ce qui
        // evite que CEF ne poste WM_CLOSE a la fenetre hote partagee.
        trace_line(&format!("close_tab_close_browser idx={}", job.idx));
        host.close_browser(1);
        trace_line(&format!("close_tab_close_browser_returned idx={}", job.idx));
    } else if !job.hwnd.is_null() {
        unsafe {
            ShowWindow(job.hwnd, SW_HIDE);
            trace_line(&format!(
                "close_tab_destroy_fallback idx={} target={:?}",
                job.idx, job.hwnd
            ));
            DestroyWindow(job.hwnd);
        }
    }
    trace_line(&format!("close_tab_end idx={}", job.idx));
}

fn create_browser_now(shared: &Arc<Shared>, host_hwnd: HWND, url: &str) -> bool {
    trace_line(&format!("create_browser_begin url={url}"));
    let client = ProtoClient::new(Arc::clone(shared));
    let (cw, ch) = cef_common::window_client_size(host_hwnd);
    let window_info = WindowInfo {
        runtime_style: RuntimeStyle::ALLOY,
        ..Default::default()
    }
    .set_as_child(
        cef_common::cef_parent_handle(host_hwnd),
        &cef_common::cef_bounds(0, 0, cw.max(1), ch.max(1)),
    );
    let url_c = CefString::from(url);
    let settings = BrowserSettings::default();
    let mut client_opt = Some(client.clone());
    let created = browser_host_create_browser(
        Some(&window_info),
        client_opt.as_mut(),
        Some(&url_c),
        Some(&settings),
        None,
        None,
    );
    trace_line(&format!("create_browser_returned created={created}"));
    created == 1
}

fn exec_os_job(shared: &Arc<Shared>, host_hwnd: HWND, job: OsJob) -> OsResult {
    let mut res = OsResult::default();
    match job {
        OsJob::OpenTab {
            idx,
            url,
            hide,
            park,
        } => {
            if let Some(h) = hide.as_ref() {
                hide_tab_now(h);
            }
            for p in &park {
                close_tab_now(shared, p);
            }
            if !create_browser_now(shared, host_hwnd, &url) {
                res.error = Some(format!(
                    "browser_host_create_browser en echec (ouverture onglet {idx})"
                ));
                res.error_idx = Some(idx);
            }
        }
        OsJob::ActivateParked {
            idx,
            url,
            hide,
            park,
        } => {
            if let Some(h) = hide.as_ref() {
                hide_tab_now(h);
            }
            for p in &park {
                close_tab_now(shared, p);
            }
            if !create_browser_now(shared, host_hwnd, &url) {
                res.error = Some(format!(
                    "browser_host_create_browser en echec (restauration onglet {idx})"
                ));
                res.error_idx = Some(idx);
            }
        }
        OsJob::ActivateWarm {
            idx,
            cycle,
            hwnd,
            browser,
            hide,
            park,
        } => {
            if let Some(h) = hide.as_ref() {
                hide_tab_now(h);
            }
            for p in &park {
                close_tab_now(shared, p);
            }
            let t0 = Instant::now();
            if let Some(host) = browser.as_ref().and_then(|b| b.host()) {
                host.was_hidden(0);
            }
            if !hwnd.is_null() {
                let (cw, ch) = cef_common::window_client_size(host_hwnd);
                unsafe {
                    SetWindowPos(
                        hwnd,
                        ptr::null_mut(),
                        0,
                        0,
                        cw,
                        ch,
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    UpdateWindow(hwnd);
                    SetForegroundWindow(host_hwnd);
                }
            }
            res.warm = Some((idx, cycle, ms_since(t0)));
        }
        OsJob::CloseTabs(jobs) => {
            for j in &jobs {
                close_tab_now(shared, j);
            }
        }
    }
    res
}

// ---------------------------------------------------------------------------
// Mémoire : Toolhelp32 + GetProcessMemoryInfo + recoupement PowerShell.
// ---------------------------------------------------------------------------

fn read_processes() -> Vec<MemProc> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return out;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut pe) != 0;
        while ok {
            let name_len = pe
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(pe.szExeFile.len());
            let name = String::from_utf16_lossy(&pe.szExeFile[..name_len]);
            if name.eq_ignore_ascii_case("AERO-STEP0.exe") {
                let pid = pe.th32ProcessID;
                let mut h = OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                    0,
                    pid,
                );
                if h.is_null() {
                    h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                }
                if !h.is_null() {
                    let mut pmc = PROCESS_MEMORY_COUNTERS_EX::default();
                    pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
                    let got = GetProcessMemoryInfo(
                        h,
                        &mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
                        pmc.cb,
                    );
                    if got != 0 {
                        let private = if pmc.PrivateUsage != 0 {
                            pmc.PrivateUsage as u64
                        } else {
                            pmc.PagefileUsage as u64
                        };
                        out.push(MemProc {
                            pid,
                            ws: pmc.WorkingSetSize as u64,
                            private,
                        });
                    }
                    CloseHandle(h);
                }
            }
            ok = Process32NextW(snap, &mut pe) != 0;
        }
        CloseHandle(snap);
    }
    out.sort_by_key(|p| p.pid);
    out
}

fn pwsh_memory() -> Option<PwshMem> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = "$p = Get-Process -Name 'AERO-STEP0' -ErrorAction SilentlyContinue; \
$n = @($p).Count; $w = ($p | Measure-Object WorkingSet64 -Sum).Sum; \
$v = ($p | Measure-Object PrivateMemorySize64 -Sum).Sum; \
Write-Output ('{0} {1} {2}' -f [int64]$n, [int64]$w, [int64]$v)";
    trace_line("pwsh_memory spawn");
    let out_res = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let out = match out_res {
        Ok(o) => {
            trace_line(&format!(
                "pwsh_memory child_exit status={:?} stdout_len={} stderr_len={}",
                o.status.code(),
                o.stdout.len(),
                o.stderr.len()
            ));
            o
        }
        Err(e) => {
            trace_line(&format!("pwsh_memory spawn_failed {e}"));
            return None;
        }
    };
    let text = String::from_utf8_lossy(&out.stdout);
    trace_line(&format!("pwsh_memory stdout={:?}", text.trim()));
    let mut it = text.split_whitespace();
    let n: u64 = it.next()?.parse().ok()?;
    let ws: u64 = it.next()?.parse().ok()?;
    let private: u64 = it.next()?.parse().ok()?;
    Some(PwshMem { n, ws, private })
}

fn take_snapshot(ctx: &Arc<Mutex<BenchCtx>>, label: String, pwsh: bool, counts: SnapshotCounts) {
    trace_line(&format!("snapshot_begin {label} pwsh={pwsh}"));
    let procs = read_processes();
    trace_line(&format!("snapshot_procs_read {label} n={}", procs.len()));
    let total_ws: u64 = procs.iter().map(|p| p.ws).sum();
    let total_private: u64 = procs.iter().map(|p| p.private).sum();
    let pwr = if pwsh { pwsh_memory() } else { None };
    trace_line(&format!("snapshot_pwsh_done {label} got={}", pwr.is_some()));
    if let Ok(mut c) = ctx.lock() {
        let t_ms = c.elapsed_ms();
        let tabs_alive = c.tabs.iter().filter(|t| t.browser.is_some()).count();
        c.log(format!(
            "mem {label} procs={} ws_mo={:.1} prive_mo={:.1} pwsh={}",
            procs.len(),
            total_ws as f64 / (1024.0 * 1024.0),
            total_private as f64 / (1024.0 * 1024.0),
            pwr.as_ref()
                .map(|p| format!("{} procs ws={:.1} prive={:.1}", p.n, p.ws as f64 / (1024.0 * 1024.0), p.private as f64 / (1024.0 * 1024.0)))
                .unwrap_or_else(|| "n/d".to_string())
        ));
        c.snapshots.push(Snapshot {
            label: label.clone(),
            t_ms,
            living: counts.living,
            active: counts.active,
            warm: counts.warm,
            parked: counts.parked,
            cold: counts.cold,
            procs,
            total_ws,
            total_private,
            pwsh: pwr,
            tabs_alive,
        });
    }
    trace_line(&format!("snapshot_end {label}"));
}

// ---------------------------------------------------------------------------
// Boucle de tick (thread UI).
// ---------------------------------------------------------------------------

fn apply_os_result(ctx: &Arc<Mutex<BenchCtx>>, res: OsResult) {
    if res.warm.is_none() && res.error.is_none() {
        return;
    }
    if let Ok(mut c) = ctx.lock() {
        if let Some((idx, cycle, ms)) = res.warm {
            if let Some(t) = c.tabs.get_mut(idx) {
                t.last_activation_ms = Some(ms);
                t.activations += 1;
            }
            if cycle {
                c.cycle_current_times.push(ms);
            } else {
                c.warm_switches_ms.push(ms);
            }
            c.log(format!("warm_switch idx={idx} ms={ms:.2} cycle={cycle}"));
        }
        if let Some(e) = res.error {
            c.errors.push(e.clone());
            c.log(format!("erreur {e}"));
            if let Some(idx) = res.error_idx {
                if let Some(w) = c.wait.clone() {
                    let same = matches!(
                        w.kind,
                        WaitKind::Created { idx: wi } | WaitKind::Activated { idx: wi } if wi == idx
                    );
                    if same {
                        c.wait = None;
                        if let Some(t) = c.tabs.get_mut(idx) {
                            t.loaded = true;
                        }
                    }
                }
            }
        }
    }
}

fn tick(ctx: &Arc<Mutex<BenchCtx>>, shared: &Arc<Shared>) {
    loop {
        let mut os_job: Option<OsJob> = None;
        let mut snap_job: Option<(String, bool, SnapshotCounts)> = None;
        let mut finish_now = false;
        let mut wait_just_finished = false;
        {
            let Ok(mut c) = ctx.lock() else { return };
            if c.finished {
                return;
            }
            if let Some(wait) = c.wait.clone() {
                let (done, expired) = c.wait_status(&wait);
                if done {
                    c.wait = None;
                    c.log(format!("wait_done {}", wait_label(&wait.kind)));
                    wait_just_finished = true;
                } else if expired {
                    c.wait = None;
                    c.log(format!("wait_expired {}", wait_label(&wait.kind)));
                    c.on_wait_timeout(&wait);
                    wait_just_finished = true;
                } else {
                    return;
                }
            }
            // Si une attente vient de se terminer, on poursuit avec l'étape
            // suivante dans le même tick.
            let _ = wait_just_finished;
            loop {
                let Some(step) = c.steps.pop_front() else {
                    finish_now = true;
                    break;
                };
                match step {
                    Step::Snapshot { label, pwsh } => {
                        let (label, counts) = c.prepare_snapshot(label);
                        snap_job = Some((label, pwsh, counts));
                        break;
                    }
                    Step::Verify { label } => {
                        c.verify(label);
                    }
                    Step::Wait { ms } => {
                        let now = Instant::now();
                        c.log(format!("wait_debut ms={ms}"));
                        c.wait = Some(Wait {
                            kind: WaitKind::Simple,
                            until: now + Duration::from_millis(ms),
                            min_until: None,
                        });
                        break;
                    }
                    Step::CreateTab { idx } => {
                        if idx >= c.tabs.len() {
                            continue;
                        }
                        let hide = c.demote_active().and_then(|h| {
                            let cur = c.active_tab?;
                            if c.tabs[cur].browser.is_some() {
                                Some(h)
                            } else {
                                None
                            }
                        });
                        c.start_create_common(idx, RestoreKind::Initial, false);
                        let park = c.enforce_warm_cap();
                        let url = c.tabs[idx].url.clone();
                        c.wait = Some(Wait {
                            kind: WaitKind::Created { idx },
                            until: Instant::now() + Duration::from_millis(TIMEOUT_CREATE_MS),
                            min_until: None,
                        });
                        os_job = Some(OsJob::OpenTab {
                            idx,
                            url,
                            hide,
                            park,
                        });
                        break;
                    }
                    Step::Activate { idx, cycle } => {
                        if idx >= c.tabs.len() {
                            continue;
                        }
                        if c.active_tab == Some(idx) && c.tabs[idx].state == TabState::Active {
                            continue;
                        }
                        let target_state = c.tabs[idx].state;
                        match target_state {
                            TabState::Active => {
                                // déjà actif
                                continue;
                            }
                            TabState::Warm => {
                                let hide = c.demote_active();
                                let old = c.active_tab;
                                let hide = hide.and_then(|h| {
                                    if let Some(oi) = old {
                                        if c.tabs[oi].browser.is_some() {
                                            Some(h)
                                        } else {
                                            None
                                        }
                                    } else {
                                        None
                                    }
                                });
                                c.seq += 1;
                                let seq = c.seq;
                                {
                                    let t = &mut c.tabs[idx];
                                    t.state = TabState::Active;
                                    t.last_used = seq;
                                }
                                c.active_tab = Some(idx);
                                let park = c.enforce_warm_cap();
                                let hwnd = c.tabs[idx].hwnd;
                                let browser = c.tabs[idx].browser.clone();
                                let kind_log = c.tabs[idx].kind;
                                c.log(format!(
                                    "activate idx={idx} depuis=WARM kind={kind_log} cycle={cycle}"
                                ));
                                os_job = Some(OsJob::ActivateWarm {
                                    idx,
                                    cycle,
                                    hwnd,
                                    browser,
                                    hide,
                                    park,
                                });
                                break;
                            }
                            TabState::Parked => {
                                let hide = c.demote_active();
                                let old = c.active_tab;
                                let hide = hide.and_then(|h| {
                                    if let Some(oi) = old {
                                        if c.tabs[oi].browser.is_some() {
                                            Some(h)
                                        } else {
                                            None
                                        }
                                    } else {
                                        None
                                    }
                                });
                                // Réactive l'onglet (placeholder ACTIVE) avant création.
                                c.seq += 1;
                                let seq = c.seq;
                                c.tabs[idx].last_used = seq;
                                c.tabs[idx].activations += 1;
                                c.start_create_common(idx, RestoreKind::Parked, cycle);
                                let park = c.enforce_warm_cap();
                                let url = c.tabs[idx].url.clone();
                                let kind_log = c.tabs[idx].kind;
                                c.log(format!(
                                    "activate idx={idx} depuis=PARKED kind={kind_log} cycle={cycle}"
                                ));
                                c.wait = Some(Wait {
                                    kind: WaitKind::Activated { idx },
                                    until: Instant::now()
                                        + Duration::from_millis(TIMEOUT_ACTIVATE_MS),
                                    min_until: None,
                                });
                                os_job = Some(OsJob::ActivateParked {
                                    idx,
                                    url,
                                    hide,
                                    park,
                                });
                                break;
                            }
                            TabState::Cold => {
                                // Un onglet COLD doit passer par RestoreCold.
                                c.errors
                                    .push(format!("activation_cold_inattendue idx={idx}"));
                            }
                        }
                    }
                    Step::StartCycle { tour } => {
                        let mut order: Vec<(u64, usize)> = c
                            .tabs
                            .iter()
                            .filter(|t| t.state != TabState::Cold)
                            .map(|t| (t.last_used, t.index))
                            .collect();
                        order.sort_by(|a, b| b.0.cmp(&a.0));
                        let mut picks: Vec<usize> = order
                            .into_iter()
                            .take(TABS_PER_CYCLE.min(c.tabs.len()))
                            .map(|(_, i)| i)
                            .collect();
                        if !picks.is_empty() {
                            let rot = tour % picks.len();
                            picks.rotate_left(rot);
                        }
                        c.cycle_current_times.clear();
                        c.log(format!("cycle_start tour={tour} onglets={picks:?}"));
                        c.steps.push_front(Step::EndCycle { tour });
                        for idx in picks.into_iter().rev() {
                            c.steps.push_front(Step::Activate {
                                idx,
                                cycle: true,
                            });
                        }
                    }
                    Step::EndCycle { tour } => {
                        let samples = std::mem::take(&mut c.cycle_current_times);
                        c.log(format!("cycle_end tour={tour} samples={samples:?}"));
                        c.cycle_rounds.push(CycleRound { tour, samples_ms: samples });
                    }
                    Step::PersistCold => {
                        c.push_cold_session();
                    }
                    Step::CloseAll => {
                        let mut jobs = Vec::new();
                        let mut pending = Vec::new();
                        for t in c.tabs.iter_mut() {
                            if t.browser.is_some() {
                                let id = t.browser_id.unwrap_or(-1);
                                if id >= 0 {
                                    pending.push(id);
                                }
                                jobs.push(CloseJob {
                                    idx: t.index,
                                    id,
                                    hwnd: t.hwnd,
                                    browser: t.browser.clone(),
                                });
                                t.state = TabState::Parked;
                            }
                        }
                        for id in pending {
                            c.pending_closes.insert(id);
                        }
                        c.active_tab = None;
                        c.log(format!("close_all jobs={}", jobs.len()));
                        let now = Instant::now();
                        c.wait = Some(Wait {
                            kind: WaitKind::Closes,
                            until: now + Duration::from_millis(TIMEOUT_CLOSE_MS),
                            min_until: Some(now + Duration::from_millis(350)),
                        });
                        if jobs.is_empty() {
                            continue;
                        }
                        os_job = Some(OsJob::CloseTabs(jobs));
                        break;
                    }
                    Step::RestoreCold { idx } => {
                        if idx >= c.tabs.len() {
                            continue;
                        }
                        let Some(url) = c.read_cold_url(idx) else {
                            c.errors
                                .push(format!("cold_restore_url_introuvable idx={idx}"));
                            continue;
                        };
                        c.tabs[idx].url = url.clone();
                        c.start_create_common(idx, RestoreKind::Cold, false);
                        c.log(format!("cold_restore_start idx={idx} url={url}"));
                        let url = c.tabs[idx].url.clone();
                        c.wait = Some(Wait {
                            kind: WaitKind::Activated { idx },
                            until: Instant::now()
                                + Duration::from_millis(TIMEOUT_ACTIVATE_MS),
                            min_until: None,
                        });
                        os_job = Some(OsJob::ActivateParked {
                            idx,
                            url,
                            hide: None,
                            park: Vec::new(),
                        });
                        break;
                    }
                    Step::Finish => {
                        finish_now = true;
                        break;
                    }
                }
            }
        }
        if let Some(job) = os_job {
            trace_line(&format!("os_job_begin {}", job.label()));
            let res = exec_os_job(shared, host_hwnd_of(ctx), job);
            trace_line("os_job_end");
            apply_os_result(ctx, res);
            continue;
        }
        if let Some((label, pwsh, counts)) = snap_job {
            take_snapshot(ctx, label, pwsh, counts);
            continue;
        }
        if finish_now {
            finish_bench(ctx, shared);
            return;
        }
        return;
    }
}

fn host_hwnd_of(ctx: &Arc<Mutex<BenchCtx>>) -> HWND {
    ctx.lock().map(|c| c.hwnd).unwrap_or(ptr::null_mut())
}

// ---------------------------------------------------------------------------
// Rapport.
// ---------------------------------------------------------------------------

fn stats_json(samples: &[f64]) -> Json {
    let mut sorted: Vec<f64> = samples.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let count = sorted.len();
    let sum: f64 = sorted.iter().sum();
    let mean = if count > 0 { sum / count as f64 } else { 0.0 };
    let median = if count == 0 {
        0.0
    } else if count % 2 == 1 {
        sorted[count / 2]
    } else {
        (sorted[count / 2 - 1] + sorted[count / 2]) / 2.0
    };
    let p90 = if count == 0 {
        0.0
    } else {
        sorted[((count as f64 * 0.9).ceil() as usize).saturating_sub(1).min(count - 1)]
    };
    Json::obj()
        .set("count", count as i64)
        .set("min", sorted.first().copied().unwrap_or(0.0))
        .set("moyenne", mean)
        .set("mediane", median)
        .set("p90", p90)
        .set("max", sorted.last().copied().unwrap_or(0.0))
        .set(
            "echantillons",
            Json::Arr(sorted.into_iter().map(Json::Num).collect()),
        )
}

fn snapshot_json(s: &Snapshot) -> Json {
    Json::obj()
        .set("label", s.label.clone())
        .set("t_ms", s.t_ms)
        .set("onglets_vivants", s.living as i64)
        .set("actifs", s.active as i64)
        .set("warm", s.warm as i64)
        .set("parked", s.parked as i64)
        .set("cold", s.cold as i64)
        .set("processus", s.procs.len() as i64)
        .set("working_set_octets", s.total_ws as i64)
        .set("memoire_privee_octets", s.total_private as i64)
        .set("working_set_mo", (s.total_ws as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)
        .set("memoire_privee_mo", (s.total_private as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)
        .set(
            "pwsh",
            match &s.pwsh {
                Some(p) => Json::obj()
                    .set("processus", p.n as i64)
                    .set("working_set_octets", p.ws as i64)
                    .set("memoire_privee_octets", p.private as i64)
                    .set("working_set_mo", (p.ws as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)
                    .set("memoire_privee_mo", (p.private as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0),
                None => Json::Null,
            },
        )
        .set(
            "detail_processus",
            Json::Arr(
                s.procs
                    .iter()
                    .map(|p| {
                        Json::obj()
                            .set("pid", p.pid as i64)
                            .set("working_set_mo", (p.ws as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)
                            .set("memoire_privee_mo", (p.private as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)
                    })
                    .collect(),
            ),
        )
}

fn finish_bench(ctx: &Arc<Mutex<BenchCtx>>, shared: &Arc<Shared>) {
    trace_line("finish_bench begin");
    let (report, out_path, overall, passed, total) = {
        let Ok(mut c) = ctx.lock() else { return };
        if c.finished {
            return;
        }
        c.finished = true;
        let no_err = Check {
            name: "sans_erreur".to_string(),
            pass: c.errors.is_empty() && c.timeouts == 0 && c.unexpected_closes == 0,
            detail: format!(
                "erreurs={} timeouts={} fermetures_inattendues={}",
                c.errors.len(),
                c.timeouts,
                c.unexpected_closes
            ),
        };
        c.checks.push(no_err);
        let passed = c.checks.iter().filter(|k| k.pass).count();
        let total = c.checks.len();
        let all_checks = c.checks.iter().all(|k| k.pass);
        let overall = all_checks
            && c.errors.is_empty()
            && c.timeouts == 0
            && c.unexpected_closes == 0;

        let n = c.tabs.len();
        let heavy = c.tabs.iter().filter(|t| t.kind == "heavy").count();
        let medium = c.tabs.iter().filter(|t| t.kind == "medium").count();
        let light = c.tabs.iter().filter(|t| t.kind == "light").count();

        let per_tab = Json::Arr(
            c.tabs
                .iter()
                .map(|t| {
                    Json::obj()
                        .set("index", t.index as i64)
                        .set("kind", t.kind)
                        .set("url", t.url.clone())
                        .set("etat_final", t.state.as_str())
                        .set("chargements", t.loads as i64)
                        .set("activations", t.activations as i64)
                        .set("creation_ms", t.initial_load_ms.map(Json::Num).unwrap_or(Json::Null))
                        .set("restauration_parked_ms", t.parked_restore_ms.map(Json::Num).unwrap_or(Json::Null))
                        .set("derniere_activation_ms", t.last_activation_ms.map(Json::Num).unwrap_or(Json::Null))
                })
                .collect(),
        );

        let cycles_json = Json::Arr(
            c.cycle_rounds
                .iter()
                .map(|r| {
                    Json::obj()
                        .set("tour", r.tour as i64)
                        .set("echantillons_ms", Json::Arr(r.samples_ms.iter().map(|v| Json::Num(*v)).collect()))
                })
                .collect(),
        );

        let baseline = c.snapshots.first();
        let delta_mo = |snap: Option<&Snapshot>, base: Option<&Snapshot>, private: bool| -> Json {
            match (snap, base) {
                (Some(s), Some(b)) => {
                    let d = if private {
                        s.total_private as i64 - b.total_private as i64
                    } else {
                        s.total_ws as i64 - b.total_ws as i64
                    };
                    Json::Num((d as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)
                }
                _ => Json::Null,
            }
        };

        let report = Json::obj()
            .set("prototype", "F-banc-onglets")
            .set("arch", std::env::consts::ARCH)
            .set("os", std::env::consts::OS)
            .set("date_unix_ms", util::unix_ms() as i64)
            .set("duree_totale_ms", c.elapsed_ms())
            .set("config", Json::obj()
                .set("onglets", n as i64)
                .set("k_warm", c.opts.k_warm as i64)
                .set("cycles", c.opts.cycles as i64)
                .set("tous_vivants", c.opts.all_live)
                .set("duree_stabilisation_ouverture_ms", SETTLE_OPEN_MS as i64)
                .set("delai_timeout_creation_ms", TIMEOUT_CREATE_MS as i64)
                .set("delai_timeout_activation_ms", TIMEOUT_ACTIVATE_MS as i64)
                .set("melange", Json::obj()
                    .set("heavy", heavy as i64)
                    .set("medium", medium as i64)
                    .set("light", light as i64)
                    .set("ordre", "heavy puis medium puis light")
                    .set("page", "aero://bench/tab.html?kind=<kind>&i=<index> (tab.js : ballast memoire controle)"))
                .set("modele", "un Browser CEF par onglet vivant, enfant de la fenetre hote ; ACTIVE=visible ; WARM=was_hidden(1)+HWND masque ; PARKED=Browser ferme, fiche memoire ; COLD=fiche persistee"))
            .set("mesures_memoire", Json::obj()
                .set("source", "Toolhelp32 (tous les processus AERO-STEP0.exe) + GetProcessMemoryInfo (WorkingSetSize, PrivateUsage) ; recoupement PowerShell Get-Process")
                .set("working_set_octets", "somme des working sets (peut compter des pages partagees)")
                .set("memoire_privee_octets", "somme de PrivateUsage (octets prives engages)")
                .set("working_set_baseline_mo", baseline.map(|s| Json::Num((s.total_ws as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)).unwrap_or(Json::Null))
                .set("memoire_privee_baseline_mo", baseline.map(|s| Json::Num((s.total_private as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)).unwrap_or(Json::Null))
                .set("processus_baseline", baseline.map(|s| s.procs.len() as i64).unwrap_or(0))
                .set("working_set_apres_ouverture_mo", c.snapshots.iter().find(|s| s.label == "after_open" || s.label == "all_live_after_open").map(|s| Json::Num((s.total_ws as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)).unwrap_or(Json::Null))
                .set("memoire_privee_apres_ouverture_mo", c.snapshots.iter().find(|s| s.label == "after_open" || s.label == "all_live_after_open").map(|s| Json::Num((s.total_private as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)).unwrap_or(Json::Null))
                .set("delta_private_apres_ouverture_mo", delta_mo(c.snapshots.iter().find(|s| s.label == "after_open" || s.label == "all_live_after_open"), baseline, true))
                .set("delta_ws_apres_ouverture_mo", delta_mo(c.snapshots.iter().find(|s| s.label == "after_open" || s.label == "all_live_after_open"), baseline, false)))
            .set("instantanes", Json::Arr(c.snapshots.iter().map(snapshot_json).collect()))
            .set("temps_ms", Json::obj()
                .set("creation_onglet", stats_json(&c.open_times_ms))
                .set("bascule_warm", stats_json(&c.warm_switches_ms))
                .set("restauration_parked", stats_json(&c.parked_restores_ms))
                .set("restauration_cold", c.cold_restore_ms.map(Json::Num).unwrap_or(Json::Null))
                .set("cycles", cycles_json))
            .set("onglets", per_tab)
            .set("cold", Json::obj()
                .set("fichier", c.cold_session_path.display().to_string())
                .set("octets", c.cold_session_bytes as i64)
                .set("onglets_persistes", c.cold_session_tabs as i64)
                .set("restauration_ms", c.cold_restore_ms.map(Json::Num).unwrap_or(Json::Null)))
            .set("stabilite", Json::obj()
                .set("cycles_termines", c.cycle_rounds.len() as i64)
                .set("cycles_demandes", c.opts.cycles as i64)
                .set("load_end", c.load_end_count as i64)
                .set("erreurs", c.errors.len() as i64)
                .set("timeouts", c.timeouts as i64)
                .set("fermetures_inattendues", c.unexpected_closes as i64)
                .set("max_onglets_vivants_observes", c.max_living_seen as i64)
                .set("orphelins_apres_sortie", "a verifier hors processus (PowerShell apres EXIT)"))
            .set("verifications", Json::Arr(c.checks.iter().map(|k| Json::obj().set("nom", k.name.clone()).set("ok", k.pass).set("detail", k.detail.clone())).collect()))
            .set("verifications_reussies", passed as i64)
            .set("verifications_total", total as i64)
            .set("overall_pass", overall)
            .set("erreurs", Json::Arr(c.errors.iter().map(|e| Json::from(e.clone())).collect()))
            .set("journal_cycle_de_vie", Json::Arr(c.lifecycle.iter().map(|e| Json::from(e.clone())).collect()));

        let path = c
            .out_path
            .clone()
            .unwrap_or_else(|| default_local_dir("reports").join(format!("bench-{n}.json")));
        let overall = report.get("overall_pass").and_then(|v| v.as_bool()).unwrap_or(false);
        (report, path, overall, passed, total)
    };

    match write_file(&out_path, &report.to_pretty()) {
        Ok(()) => println!(
            "AERO-STEP0 bench arch={} onglets={} overall_pass={} verifs={}/{} out={}",
            std::env::consts::ARCH,
            shared.opts.tabs,
            overall,
            passed,
            total,
            out_path.display()
        ),
        Err(e) => {
            eprintln!("AERO-STEP0 bench: rapport non ecrit: {e}");
            println!(
                "AERO-STEP0 bench arch={} onglets={} overall_pass=false verifs={}/{} out=echec",
                std::env::consts::ARCH,
                shared.opts.tabs,
                passed,
                total
            );
        }
    }
    BENCH_FINISHED.store(true, Ordering::SeqCst);
    let hwnd = host_hwnd_of(ctx);
    if !hwnd.is_null() {
        trace_line("finish_destroy_window begin");
        unsafe {
            DestroyWindow(hwnd);
        }
        trace_line("finish_destroy_window end");
    }
    trace_line("finish_quit_message_loop");
    cef::quit_message_loop();
}

// ---------------------------------------------------------------------------
// Fenêtre hôte.
// ---------------------------------------------------------------------------

unsafe extern "system" fn bench_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW;
    match msg {
        WM_SIZE => {
            let Some(ctx) = BENCH.get() else {
                return 0;
            };
            let child = {
                let Ok(c) = ctx.lock() else { return 0 };
                c.active_tab
                    .and_then(|i| c.tabs.get(i))
                    .filter(|t| t.state == TabState::Active && t.browser.is_some())
                    .map(|t| t.hwnd)
                    .unwrap_or(ptr::null_mut())
            };
            if !child.is_null() {
                let mut rc = windows_sys::Win32::Foundation::RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                unsafe {
                    GetClientRect(hwnd, &mut rc);
                }
                unsafe {
                    SetWindowPos(
                        child,
                        ptr::null_mut(),
                        0,
                        0,
                        (rc.right - rc.left).max(1),
                        (rc.bottom - rc.top).max(1),
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ID {
                if let Some(ctx) = BENCH.get() {
                    if let Some(shared) = cef_common::ACTIVE_SHARED.get() {
                        tick(ctx, shared);
                    }
                }
            }
            0
        }
        WM_CLOSE => {
            // CEF envoie WM_CLOSE à la fenêtre racine lorsqu'un Browser est
            // fermé ; le banc garde la fenêtre hôte ouverte jusqu'à Finish.
            if BENCH_FINISHED.load(Ordering::SeqCst) {
                let r = unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
                return r;
            }
            0
        }
        WM_DESTROY => {
            unsafe {
                KillTimer(hwnd, TIMER_ID);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ---------------------------------------------------------------------------
// Hooks CEF du mode banc.
// ---------------------------------------------------------------------------

pub struct BenchHooks {
    ctx: Arc<Mutex<BenchCtx>>,
}

pub fn make_hooks() -> Arc<dyn ModeHooks> {
    // Options lues une seule fois ici ; le contexte est créé avec.
    let opts = Options::from_args();
    let ctx = BenchCtx::new(opts);
    let hooks = Arc::new(BenchHooks {
        ctx: Arc::clone(&ctx),
    });
    let _ = BENCH.set(Arc::clone(&ctx));
    let _ = BENCH_HOOKS.set(Arc::clone(&hooks));
    hooks
}

impl ModeHooks for BenchHooks {
    fn on_context_initialized(&self, shared: &Arc<Shared>) -> Option<Client> {
        let hinst = cef_common::register_window_class(BENCH_CLASS, Some(bench_wnd_proc));
        let hwnd = cef_common::create_host_window(
            BENCH_CLASS,
            "AERO - Banc onglets (Etape 0)",
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            0,
            80,
            60,
            1200,
            820,
            hinst,
        );
        if hwnd.is_null() {
            eprintln!("AERO-STEP0 bench: CreateWindowExW a echoue");
            cef::quit_message_loop();
            return None;
        }
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            let _ = SetTimer(hwnd, TIMER_ID, TICK_MS, None);
        }
        if let Ok(mut c) = self.ctx.lock() {
            c.hwnd = hwnd;
            c.out_path = shared.opts.out.clone();
            c.window_created_ms = c.elapsed_ms();
            c.log(format!(
                "fenetre_hote_creee hwnd={hwnd:?} onglets={} k_warm={} cycles={} all_live={}",
                shared.opts.tabs, shared.opts.k_warm, shared.opts.cycles, shared.opts.all_live
            ));
        }
        shared.log_event("bench_window_created");
        Some(ProtoClient::new(Arc::clone(shared)))
    }

    fn on_after_created(&self, _shared: &Arc<Shared>, browser: &mut Browser) {
        trace_line("hook on_after_created begin");
        if let Ok(mut c) = self.ctx.lock() {
            c.after_created(browser);
        }
        trace_line("hook on_after_created end");
    }

    fn on_do_close(&self, _shared: &Arc<Shared>, browser: &mut Browser) -> bool {
        let id = browser.identifier();
        let child: HWND = browser
            .host()
            .map(|h| h.window_handle().0.cast())
            .unwrap_or(ptr::null_mut());
        trace_line(&format!("hook on_do_close id={id} child={child:?}"));
        if !child.is_null() {
            // Detruit uniquement la fenetre CEF de cet onglet : WM_NCDESTROY
            // fait appeler WindowDestroyed() puis on_before_close par CEF.
            unsafe {
                DestroyWindow(child);
            }
        }
        true
    }

    fn on_before_close(&self, _shared: &Arc<Shared>, browser: &mut Browser) {
        let id = browser.identifier();
        trace_line(&format!("hook on_before_close begin id={id}"));
        if let Ok(mut c) = self.ctx.lock() {
            c.after_closed(id);
        }
        trace_line(&format!("hook on_before_close end id={id}"));
    }

    fn on_load_end(
        &self,
        _shared: &Arc<Shared>,
        browser: &mut Browser,
        frame: &mut Frame,
        http_status: i32,
    ) {
        if frame.is_main() != 1 {
            return;
        }
        let id = browser.identifier();
        trace_line(&format!("hook on_load_end begin id={id} status={http_status}"));
        if let Ok(mut c) = self.ctx.lock() {
            c.after_load_end(id, http_status);
        }
        trace_line(&format!("hook on_load_end end id={id}"));
    }

    fn on_console(&self, _shared: &Arc<Shared>, _browser: Option<&mut Browser>, message: &str) {
        if let Ok(mut c) = self.ctx.lock() {
            c.after_console(message);
        }
    }

    fn on_before_browse(
        &self,
        _shared: &Arc<Shared>,
        _browser: Option<&mut Browser>,
        _frame: Option<&mut Frame>,
        _current_url: &str,
        target_url: &str,
        _is_main: bool,
    ) -> bool {
        // Le banc n'autorise que les pages internes aero://bench.
        target_url.starts_with("aero://bench/")
    }
}
