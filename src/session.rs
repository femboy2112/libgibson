use crate::capability::{Capability, ColorDepth, TerminalCapabilities};
use crate::graphics::kitty::kitty_delete_all;
#[cfg(not(unix))]
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use crossterm::{
    cursor::Show,
    event::{
        DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
        EnableFocusChange, EnableMouseCapture,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen},
};
use std::collections::BTreeSet;
use std::io::{self, stdout, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread::ThreadId;

static PANIC_HOOK_SET: AtomicBool = AtomicBool::new(false);

/// Process-global terminal-ownership lease. Exactly one interactive
/// `TerminalSession` may hold the real terminal at a time; the panic hook and
/// restore path consult it so a session that never took the terminal can't have
/// its stdout mangled by someone else's cleanup. One patient on the table.
static TERMINAL_LEASE: AtomicU8 = AtomicU8::new(LEASE_AVAILABLE);

const LEASE_AVAILABLE: u8 = 0;
const LEASE_OWNED: u8 = 1;
const LEASE_RESTORING: u8 = 2;

/// Reporting modes the lease owner currently has enabled, so the panic hook can
/// disable exactly those that were turned on (it cannot reach the session). Set by
/// the owning session's `set_mouse_capture` / `set_focus_reporting`, cleared by
/// `restore()`. Lease-scoped: only the single interactive owner ever writes it.
static REPORTING_MODES: AtomicU8 = AtomicU8::new(0);

const REPORT_MOUSE: u8 = 0b01;
const REPORT_FOCUS: u8 = 0b10;
const REPORT_KEY_RELEASE: u8 = 0b100;

/// The owner-thread panic hook attempted to disable mouse reporting. A caught panic leaves
/// cleanup owed, but the next enable must issue a fresh request rather than trust the old one.
static PANIC_MOUSE_CAPTURE_INVALIDATED: AtomicBool = AtomicBool::new(false);
// The panic hook cannot borrow the owning session. It sets this notice before attempting its
// focus disable so a caught panic cannot leave the session believing its previous enable is live.
static FOCUS_REPORTING_INVALIDATED: AtomicBool = AtomicBool::new(false);

/// Set by the panic hook when it ends key-release reporting; taken once, by the owner's next
/// `Context` poll or by the Unix source before the next answer it decodes, which then delivers
/// `KeyReleaseReporting::Unsupported` (see [`TerminalSession::take_key_releases_ended`] and
/// [`take_key_releases_ended_notice`]). An atomic: the hook takes no lock.
static KEY_RELEASES_ENDED: AtomicBool = AtomicBool::new(false);

/// The owner-thread panic hook has attempted to leave raw input and bracketed paste. A caught
/// panic leaves the session alive, so its next interactive entry must not trust its old flags.
/// This notice is lease-scoped; it does not claim recovery of screen, cursor, renderer or capture.
static PANIC_INPUT_MODES_INVALIDATED: AtomicBool = AtomicBool::new(false);

/// The owner-thread panic hook has written screen cleanup: it left the alternate screen, showed
/// the cursor and reset SGR (#328). A caught panic leaves the session alive, so the next frame
/// must neither trust the session's screen and cursor flags nor diff against the renderer's
/// picture of the screen. Lease-scoped, like the input notice; taken by `Context` before it next
/// writes through the renderer.
static PANIC_SCREEN_INVALIDATED: AtomicBool = AtomicBool::new(false);

/// Takes the panic hook's notice that reporting ended, for the Unix source to queue just before an
/// answer it decodes (#275 review 8). One swap against the owner's
/// [`take_key_releases_ended`](TerminalSession::take_key_releases_ended): exactly one of them
/// says it, and an answer decoded after the end never overtakes it, whichever poll hands it out.
#[cfg(unix)]
pub(crate) fn take_key_releases_ended_notice() -> bool {
    KEY_RELEASES_ENDED.swap(false, Ordering::SeqCst)
}

/// The kitty keyboard flags pushed when key-release reporting is enabled (#275): disambiguate
/// escape codes (1), report event types (2), report alternate keys (4), report all keys as escape
/// codes (8). Measured on kitty 0.32.2: without 8, Enter, Tab, Backspace and Esc report their
/// release as their legacy byte, which reads as a second press; without 4, shift+1 reads as `1`
/// with shift, not `!`.
pub(crate) const KEY_RELEASE_FLAGS: u8 = 15;

/// Pushes [`KEY_RELEASE_FLAGS`] onto the kitty keyboard stack of the current screen, then asks
/// for the flags now in force (`CSI ? u`) and the primary device attributes (`CSI c`). Every
/// terminal answers the last query; a kitty-protocol terminal answers the flags query before it.
/// The answers reach the application as `Event::KeyReleaseReporting`.
fn request_key_releases(out: &mut impl Write) -> io::Result<()> {
    #[cfg(unix)]
    crate::tty_source::expect_keyboard_reply();
    let sent = write!(out, "\x1b[>{KEY_RELEASE_FLAGS}u\x1b[?u\x1b[c").and_then(|()| out.flush());
    // The request was recorded before the write, so an answer read at once is expected. A failed
    // write takes it back: no answer is coming, and a request left outstanding would hold the
    // screen-switch window (#312) open until the next restore.
    #[cfg(unix)]
    {
        if sent.is_err() {
            crate::tty_source::retract_keyboard_reply();
        }
    }
    sent
}

/// Pops the entry [`request_key_releases`] pushed. The kitty stacks are per screen (main and
/// alternate, each kept across switches), so this must run on the screen the push ran on.
fn pop_key_releases(out: &mut impl Write) -> io::Result<()> {
    out.write_all(b"\x1b[<u")?;
    out.flush()
}

/// Whether this process's push is still on the terminal: the `REPORT_KEY_RELEASE` bit, set
/// before the push and cleared by whichever path pops first (the panic hook, restore, disable),
/// so the push is popped exactly once; a second pop would remove another program's entry.
fn key_releases_pushed() -> bool {
    REPORTING_MODES.load(Ordering::SeqCst) & REPORT_KEY_RELEASE != 0
}

/// Claims the pop: true for exactly one caller after a push.
fn take_key_releases_pushed() -> bool {
    REPORTING_MODES.fetch_and(!REPORT_KEY_RELEASE, Ordering::SeqCst) & REPORT_KEY_RELEASE != 0
}

/// The thread that currently holds the terminal lease, if any. The panic hook
/// restores the terminal only when the *panicking* thread is this owner, so a
/// recoverable panic on a non-owner worker thread cannot tear down the owner's
/// live terminal (issue #11, B3). Terminal ownership is therefore thread-affine:
/// the owner is whichever thread called [`TerminalSession::new`], and the session
/// is expected to be created and driven on that one thread. Moving a session to
/// another thread and driving it there is outside the supported contract — a
/// panic on the driving thread would not be recognised as the owner.
static OWNER_THREAD: Mutex<Option<ThreadId>> = Mutex::new(None);

// A weak reference cannot keep a relinquished session's descriptor alive. The hook upgrades it
// only for the duration of its cleanup; neither this mutex nor OWNER_THREAD is held across I/O.
static OWNER_OUTPUT: Mutex<Weak<SessionEndpoint>> = Mutex::new(Weak::new());

/// Kitty image ids that may be resident on the terminal, process-global so the panic hook can
/// free them without reaching the session's graphics adapter (design section 8). Fed on every
/// successful graphics commit; drained (take) by whichever of the panic hook or [`restore`] runs
/// first, so neither double-frees and an orderly close leaves nothing behind. Superset-safe: it
/// still holds ids transmitted before a torn-write `reset_graphics`, and freeing an id kitty has
/// already dropped is a harmless no-op.
static RESIDENT_IMAGE_IDS: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

/// Records ids now resident on the terminal. A no-op for the empty slice, so a session that
/// never drew pixels never touches the lock.
fn note_resident_images(ids: &[u32]) {
    if ids.is_empty() {
        return;
    }
    RESIDENT_IMAGE_IDS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .extend(ids.iter().copied());
}

/// Reconciles this session's slice of the resident-id registry (design section 8, bounded
/// residency). `prev` is what the session registered at its last commit; `now` is the ids
/// resident after this one. Newly resident ids are added; ids the session had registered that
/// are no longer resident (evicted and freed with `d=I`) are retracted. It retracts ONLY ids
/// present in `prev` — ids this session registered — so an image another owner put in the
/// process-global registry is never removed by us. This keeps the registry bounded by the live
/// sessions' resident sets instead of growing with every distinct image ever shown.
fn reconcile_resident_images(prev: &BTreeSet<u32>, now: &[u32]) {
    note_resident_images(now); // add the now-resident ids (the registry's only growth path)
    let now_set: BTreeSet<u32> = now.iter().copied().collect();
    let retract: Vec<u32> = prev.difference(&now_set).copied().collect();
    if retract.is_empty() {
        return;
    }
    let mut guard = RESIDENT_IMAGE_IDS.lock().unwrap_or_else(|p| p.into_inner());
    for id in retract {
        guard.remove(&id);
    }
}

/// Drains the resident-id registry for the orderly restore path (a blocking lock: restore is not
/// in a panic context). Returns the ids to free, leaving the registry empty.
fn take_resident_images() -> Vec<u32> {
    let mut guard = RESIDENT_IMAGE_IDS.lock().unwrap_or_else(|p| p.into_inner());
    std::mem::take(&mut *guard).into_iter().collect()
}

/// Drains the resident-id registry for the panic hook: `try_lock`, so a contended (or poisoned
/// mid-write) lock skips image cleanup rather than risk the hook stalling during unwinding. The
/// orderly `restore` that runs if the panic is caught will free whatever this pass left.
fn take_resident_images_best_effort() -> Vec<u32> {
    match RESIDENT_IMAGE_IDS.try_lock() {
        Ok(mut guard) => std::mem::take(&mut *guard).into_iter().collect(),
        Err(_) => Vec::new(),
    }
}

/// The active capability probe's deadline: a terminal that has not replied within this is treated
/// as not answering, so the capability stays `Unknown` and the route falls back to cells. 200 ms
/// (GOD, #475) is the max budget — it favours a slow or remote terminal over startup latency,
/// because the safe floor ("no pixels") is never wrong, only less capable.
#[cfg(unix)]
const GRAPHICS_PROBE_BUDGET: std::time::Duration = std::time::Duration::from_millis(200);

/// One captured output destination, shared only within a managed session's lifetime.
/// On Unix this owns a duplicated kernel descriptor, not an fd-number identity guess.
struct SessionEndpoint {
    #[cfg(unix)]
    file: std::fs::File,
}

impl SessionEndpoint {
    fn capture_stdout() -> io::Result<Arc<Self>> {
        #[cfg(unix)]
        {
            use std::os::fd::AsFd;
            let file = stdout().as_fd().try_clone_to_owned()?.into();
            Ok(Arc::new(Self { file }))
        }
        #[cfg(not(unix))]
        {
            // Native Windows endpoint pinning is not qualified by this Unix experiment.
            Ok(Arc::new(Self {}))
        }
    }

    /// The geometry of this endpoint: `TIOCGWINSZ` on the held descriptor (Unix). A zero
    /// size, which a terminal reports while it is going away, is an error.
    fn size(&self) -> io::Result<(u16, u16)> {
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            let mut ws = std::mem::MaybeUninit::<libc::winsize>::zeroed();
            // SAFETY: TIOCGWINSZ writes one `winsize` into the pointer; the descriptor is
            // owned by `self.file` and stays open for the duration of this call.
            let rc =
                unsafe { libc::ioctl(self.file.as_raw_fd(), libc::TIOCGWINSZ, ws.as_mut_ptr()) };
            if rc != 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the ioctl succeeded, so the struct is initialized.
            let ws = unsafe { ws.assume_init() };
            if ws.ws_col == 0 || ws.ws_row == 0 {
                return Err(io::Error::other("terminal reported a zero size"));
            }
            Ok((ws.ws_col, ws.ws_row))
        }
        #[cfg(not(unix))]
        {
            crossterm::terminal::size()
        }
    }

    fn is_terminal(&self) -> bool {
        #[cfg(unix)]
        {
            self.file.is_terminal()
        }
        #[cfg(not(unix))]
        {
            stdout().is_terminal()
        }
    }
}

/// A short-lived strong reference used for a single managed operation.
struct SessionWriter(Option<Arc<SessionEndpoint>>);

impl SessionWriter {
    fn endpoint(&self) -> io::Result<&SessionEndpoint> {
        self.0.as_deref().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotConnected,
                "session output was relinquished",
            )
        })
    }
}

impl Write for SessionWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        #[cfg(unix)]
        {
            (&self.endpoint()?.file).write(bytes)
        }
        #[cfg(not(unix))]
        {
            stdout().write(bytes)
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        #[cfg(unix)]
        {
            (&self.endpoint()?.file).flush()
        }
        #[cfg(not(unix))]
        {
            stdout().flush()
        }
    }
}

/// Context output borrows the session endpoint without extending descriptor ownership.
pub(crate) struct SessionOutput(Weak<SessionEndpoint>);

impl Write for SessionOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.writer()?.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer()?.flush()
    }
}

impl SessionOutput {
    fn writer(&self) -> io::Result<SessionWriter> {
        self.0
            .upgrade()
            .map(|p| SessionWriter(Some(p)))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotConnected,
                    "session output was relinquished",
                )
            })
    }
}

fn set_owner_output(output: Weak<SessionEndpoint>) {
    *OWNER_OUTPUT.lock().unwrap_or_else(|p| p.into_inner()) = output;
}

/// The geometry the input source reports with a resize: the acquired output's size while a
/// managed lease holds one, otherwise crossterm's (`/dev/tty`, else stdout).
///
/// The lease's endpoint is reached through its `Weak` reference, upgraded only for this one
/// call. Restore clears that reference before it drops the descriptor, so the size is never
/// read from a descriptor number the lease no longer owns (or that an unrelated file reused),
/// and nothing is allocated per poll.
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) fn managed_output_size() -> io::Result<(u16, u16)> {
    let endpoint = OWNER_OUTPUT
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .upgrade();
    match endpoint {
        Some(endpoint) => endpoint.size(),
        None => crossterm::terminal::size(),
    }
}

fn owner_output() -> Option<SessionWriter> {
    OWNER_OUTPUT
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .upgrade()
        .map(|p| SessionWriter(Some(p)))
}

/// Records (or clears) the lease-owning thread. The lock is held only for this
/// one assignment — never across terminal I/O — so it cannot be poisoned by a
/// panic mid-restore, and the panic hook can always read it back.
fn set_owner_thread(id: Option<ThreadId>) {
    let mut guard = OWNER_THREAD
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    *guard = id;
}

/// The thread that currently owns the terminal lease, if any.
fn owner_thread() -> Option<ThreadId> {
    OWNER_THREAD
        .lock()
        .map(|guard| *guard)
        .unwrap_or_else(|poison| *poison.into_inner())
}

/// Observable state of the process-global terminal lease. Read-only diagnosis:
/// you don't get to hand-set it, the session takes and releases it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TerminalLease {
    /// No session currently owns the terminal.
    Available,
    /// An interactive session holds the terminal.
    Owned,
    /// The owning session is mid-restoration and about to release.
    Restoring,
}

/// Manages the terminal lifecycle, raw mode, alternate screen, and restoration guards.
pub struct TerminalSession {
    /// The interactive lease owns its captured output descriptor until restore or Drop.
    output_endpoint: Option<Arc<SessionEndpoint>>,
    pub is_tty: bool,
    /// When true, all direct OS terminal manipulation is suppressed while the
    /// session still behaves like a TTY for the renderer. This enables
    /// byte-stream tests against a virtual terminal (e.g. `vt100`).
    headless: bool,
    headless_size: (u16, u16),
    raw_mode_enabled: bool,
    alt_screen_active: bool,
    cursor_hidden: bool,
    /// A paste-enable may have reached the terminal and requires a disable on cleanup.
    bracketed_paste_enabled: bool,
    /// A paste-enable write and flush succeeded since the last owner-thread panic.
    bracketed_paste_confirmed: bool,
    /// Opt-in SGR mouse-capture reporting is on. Tracked so `restore`, `Drop` and
    /// the panic hook unwind it (the raw `input::set_mouse_capture` free function
    /// does not, so its enable leaks on any early return or panic).
    mouse_capture_enabled: bool,
    /// A mouse-enable write and flush completed since the last uncertain transition.
    mouse_capture_confirmed: bool,
    /// A focus enable may have reached the terminal; a disable is required on cleanup.
    focus_reporting_enabled: bool,
    /// The latest focus-enable write and flush succeeded. A failed transition invalidates this
    /// without clearing cleanup ownership, because a partial write may have reached the terminal.
    focus_reporting_confirmed: bool,
    /// Opt-in key-release reporting is on (#275): kitty keyboard flags pushed on the current
    /// screen, popped by `restore`, `Drop` and the panic hook.
    key_release_reporting_enabled: bool,
    sync_updates_enabled: bool,
    capabilities: TerminalCapabilities,
    /// True when this instance holds the process-global terminal lease. Only an
    /// interactive (`is_tty`, non-headless) session ever takes it.
    owns_lease: bool,
    /// One-shot latch: `restore()` sets this the moment it *begins*, so the
    /// later `Drop` (and any repeat `restore()`) is a clean no-op instead of
    /// emitting the reset blob a second time. Named for what it means — restore
    /// was *attempted* once — not that it succeeded: a restore that returns
    /// `Err` still latches this and still releases the lease (issue #11, B2).
    restore_attempted: bool,
    /// The terminal graphics adapter: owns the kitty frame plan and image cache and makes
    /// the per-frame pixel-vs-cell decision on the lowered frame (kitty graphics route,
    /// `docs/graphics`). Driven by the renderer each frame; inert until a frame carries a
    /// pixel-image box and `capabilities.kitty_graphics` is `Supported`.
    graphics: crate::graphics::adapter::TerminalGraphicsAdapter,
    /// The image ids this session last contributed to the process-global [`RESIDENT_IMAGE_IDS`].
    /// On each commit the session reconciles its slice (adds the newly resident, retracts the ids
    /// it registered that are no longer resident — evicted and freed), so the registry stays
    /// bounded under churn. It only ever retracts ids *this* session registered, so another
    /// owner's image in the registry is never dropped by us.
    graphics_registered: std::collections::BTreeSet<u32>,
    /// Whether the active graphics probe has already been attempted this session. The probe is a
    /// one-shot startup handshake: `enter_interactive` runs on every poll (to recover raw mode),
    /// and a non-answering terminal leaves `kitty_graphics` `Unknown` (the safe cells floor), so
    /// without this latch the probe would re-fire — and re-read input — on every poll.
    graphics_probe_attempted: bool,
    /// The most recent measured physical window metrics (pixel size and pixels-per-cell),
    /// refreshed each frame from `crossterm::terminal::window_size` before the graphics adapt,
    /// and pushed onto the adapter so a keyed body is fitted into the measured rectangle (kitty
    /// living-stage seam, `femboy2112/libgibson#146`). `None` until the first refresh, on a
    /// headless/non-interactive session, or when the terminal does not report pixel size — in
    /// which case a keyed body keeps its truthful cell fallback. Carried separately from the
    /// legacy cell geometry; the two are never conflated.
    physical_metrics: Option<crate::graphics::metrics::PhysicalMetrics>,
}

impl TerminalSession {
    /// Creates a new terminal session, detecting whether stdout is an interactive terminal.
    pub fn new() -> io::Result<Self> {
        let output = stdout();
        let mut output_lock = output.lock();
        // Preserve non-TTY construction, including a closed stdout. Capture a descriptor only
        // for a candidate interactive session, before any terminal effects or lease publication.
        let endpoint = if output_lock.is_terminal() {
            Some(SessionEndpoint::capture_stdout()?)
        } else {
            None
        };
        let is_tty = endpoint.as_ref().is_some_and(|p| p.is_terminal());

        // `new()` is never headless, so a real TTY means we must be the sole
        // owner of this process's terminal. The CAS is the whole contract: lose
        // the race and we refuse to operate rather than fight another session
        // over the same fd. A non-TTY stdout owns nothing and never errors.
        let owns_lease = if is_tty {
            TERMINAL_LEASE
                .compare_exchange(
                    LEASE_AVAILABLE,
                    LEASE_OWNED,
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                )
                .map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        "terminal already owned by another LibGibson TerminalSession in this process",
                    )
                })?;
            // Drain pre-existing Rust stdout buffering before bypassing it with the captured
            // descriptor. Do this only after the lease CAS: a rejected second owner must not
            // flush another owner's pending output. No reporting state has been published yet.
            if let Err(error) = output_lock.flush() {
                TERMINAL_LEASE.store(LEASE_AVAILABLE, Ordering::SeqCst);
                return Err(error);
            }
            // Sole owner now: record which thread holds it, so the panic hook
            // only restores for a panic on *this* thread (issue #11, B3).
            set_owner_thread(Some(std::thread::current().id()));
            if let Some(endpoint) = &endpoint {
                set_owner_output(Arc::downgrade(endpoint));
            }
            true
        } else {
            false
        };

        let session = Self {
            is_tty,
            output_endpoint: if owns_lease { endpoint } else { None },
            headless: false,
            headless_size: (80, 24),
            raw_mode_enabled: false,
            alt_screen_active: false,
            cursor_hidden: false,
            bracketed_paste_enabled: false,
            bracketed_paste_confirmed: false,
            mouse_capture_enabled: false,
            mouse_capture_confirmed: false,
            focus_reporting_enabled: false,
            focus_reporting_confirmed: false,
            key_release_reporting_enabled: false,
            sync_updates_enabled: true,
            capabilities: TerminalCapabilities::detect_from_env(),
            owns_lease,
            restore_attempted: false,
            graphics: crate::graphics::adapter::TerminalGraphicsAdapter::new(),
            graphics_registered: std::collections::BTreeSet::new(),
            graphics_probe_attempted: false,
            physical_metrics: None,
        };

        drop(output_lock);
        Self::ensure_panic_hook();

        Ok(session)
    }

    fn output_writer(&self) -> SessionWriter {
        SessionWriter(self.output_endpoint.clone())
    }

    pub(crate) fn output_sink(&self) -> Option<SessionOutput> {
        self.output_endpoint
            .as_ref()
            .map(|p| SessionOutput(Arc::downgrade(p)))
    }

    /// Current process-global terminal-lease state. A vitals monitor, not a
    /// control: it reports who holds the terminal, it does not hand it over.
    pub fn lease_state() -> TerminalLease {
        match TERMINAL_LEASE.load(Ordering::SeqCst) {
            LEASE_OWNED => TerminalLease::Owned,
            LEASE_RESTORING => TerminalLease::Restoring,
            _ => TerminalLease::Available,
        }
    }

    /// Creates a deterministic, non-destructive session that reports itself as a
    /// TTY of the requested geometry but never touches the real terminal.
    ///
    /// This is the controlled geometry abstraction used to drive the *whole*
    /// renderer pipeline (`Renderer -> TerminalTransaction -> bytes`) through a
    /// virtual terminal in tests.
    pub fn headless(cols: u16, rows: u16) -> Self {
        Self {
            is_tty: true,
            output_endpoint: None,
            headless: true,
            headless_size: (cols, rows),
            raw_mode_enabled: false,
            alt_screen_active: false,
            cursor_hidden: false,
            bracketed_paste_enabled: false,
            bracketed_paste_confirmed: false,
            mouse_capture_enabled: false,
            mouse_capture_confirmed: false,
            focus_reporting_enabled: false,
            focus_reporting_confirmed: false,
            key_release_reporting_enabled: false,
            sync_updates_enabled: true,
            capabilities: TerminalCapabilities::truecolor(),
            // A headless session is a mannequin, not a patient: it performs no OS
            // terminal ops, so it never takes the lease and never restores one.
            owns_lease: false,
            restore_attempted: false,
            graphics: crate::graphics::adapter::TerminalGraphicsAdapter::new(),
            graphics_registered: std::collections::BTreeSet::new(),
            graphics_probe_attempted: false,
            physical_metrics: None,
        }
    }

    /// Current passive capability snapshot.
    pub fn capabilities(&self) -> TerminalCapabilities {
        self.capabilities
    }

    /// Overrides capabilities (used by capability-injection tests and callers
    /// that know better than the environment).
    pub fn set_capabilities(&mut self, caps: TerminalCapabilities) {
        self.capabilities = caps;
    }

    /// Convenience: current color depth.
    pub fn color_depth(&self) -> ColorDepth {
        self.capabilities.color_depth
    }

    /// Runs the terminal graphics adapter on this frame's lowered tree (kitty graphics
    /// route), BEFORE layout: each pixel-image box is routed to kitty placeholder cells or
    /// left as the cell fallback, from the live capability, colour depth and environment.
    /// Returns the per-frame route report. The renderer calls this, then
    /// [`take_graphics`](Self::take_graphics), then [`commit_graphics`](Self::commit_graphics)
    /// once the write succeeds. `force` is the application's tmux-passthrough opt-in.
    pub(crate) fn adapt_graphics(
        &mut self,
        root: &mut crate::Node,
        force: bool,
    ) -> crate::graphics::adapter::RouteReport {
        // Measure the physical viewport for this frame and push it onto the adapter BEFORE the
        // route runs, so a keyed body is fitted into the measured rectangle (seam #146). A
        // refresh every rendered frame (not only on resize) also catches a font zoom that
        // changes pixels-per-cell without changing the cell grid. It emits no bytes and reads a
        // cheap `TIOCGWINSZ`, so quiet-idle is unaffected: unchanged metrics place the same box.
        self.refresh_physical_metrics();
        let cap = self.capabilities.kitty_graphics;
        let depth = self.capabilities.color_depth;
        // A headless session is a virtual terminal with no meaningful process env for the
        // multiplexer/ssh policy, so its route decision is deterministic (empty env). A real
        // session reads the live env, re-checked each frame (design section 9 rule 2).
        if self.headless {
            self.graphics.adapt(root, cap, depth, force, |_| None)
        } else {
            self.graphics
                .adapt(root, cap, depth, force, |k| std::env::var(k).ok())
        }
    }

    /// This frame's queued graphics bytes, to write before the cell bytes in the same
    /// transaction. Empty unless a pixel box changed this frame.
    pub(crate) fn take_graphics(&mut self) -> Vec<u8> {
        self.graphics.take_graphics()
    }

    /// Confirms the frame's graphics write succeeded: its uploads are now resident and its
    /// placements recorded. Call after a successful commit. Mirrors the now-resident image ids
    /// into the process-global registry so the panic hook (which cannot reach this adapter) can
    /// free them on an abnormal exit (design section 8).
    pub(crate) fn commit_graphics(&mut self) {
        self.graphics.commit();
        let now = self.graphics.resident_image_ids();
        reconcile_resident_images(&self.graphics_registered, &now);
        self.graphics_registered = now.into_iter().collect();
    }

    /// Forgets graphics residency after a torn/uncertain write: the next frame re-uploads. The
    /// process-global registry keeps the prior ids so restore/panic still free whatever the tear
    /// left on screen; but the session drops them from its own reconciled slice, so the next
    /// commit does not retract those uncertain ids (they stay registered until teardown drains).
    pub(crate) fn reset_graphics(&mut self) {
        self.graphics.reset();
        self.graphics_registered.clear();
    }

    /// Re-measures the physical window (pixel size and pixels-per-cell) and pushes it onto the
    /// graphics adapter, for this frame's keyed-body placement (seam #146). A headless or
    /// non-interactive session, and a terminal that does not report a pixel size, leave the
    /// metric `None`/degenerate, so a keyed body keeps its truthful cell fallback. Called at the
    /// top of [`adapt_graphics`](Self::adapt_graphics); separate so a resize/zoom path can force
    /// it too.
    pub(crate) fn refresh_physical_metrics(&mut self) {
        let metrics = if self.headless || !self.is_tty {
            None
        } else {
            crossterm::terminal::window_size().ok().map(|ws| {
                crate::graphics::metrics::PhysicalMetrics::from_window_size(
                    (ws.width, ws.height),
                    (ws.columns, ws.rows),
                )
            })
        };
        self.physical_metrics = metrics;
        self.graphics.set_physical_metrics(metrics);
    }

    /// The physical window metrics measured for the most recent frame, or `None` before the
    /// first frame / on a session with no measurable pixel viewport. A pull accessor for an
    /// application that wants to inspect the measured geometry (seam #146).
    pub fn physical_metrics(&self) -> Option<crate::graphics::metrics::PhysicalMetrics> {
        self.physical_metrics
    }

    /// Readback for the most recently placed keyed body this frame: what image id it resolved
    /// to, the placeholder cell box chosen, and the master vs. sampled pixel sizes (seam #146
    /// READBACK). `None` when no keyed body was placed as pixels in the last frame.
    pub fn last_placement(&self) -> Option<crate::graphics::adapter::PlacedImage> {
        self.graphics.last_placement()
    }

    /// Placement of a keyed image in the most recent adaptation, if the pixel route placed it.
    pub fn image_placement(
        &self,
        key: crate::ImageKey,
    ) -> Option<crate::graphics::adapter::PlacedImage> {
        self.graphics.placement(key)
    }

    /// Route of a keyed image in the most recent adaptation, including cell fallback reasons.
    pub fn image_route(&self, key: crate::ImageKey) -> Option<crate::graphics::adapter::BoxRoute> {
        self.graphics.image_route(key)
    }

    /// Convenience: override color depth while keeping other capabilities.
    pub fn set_color_depth(&mut self, depth: ColorDepth) {
        self.capabilities.color_depth = depth;
    }

    /// Whether `CSI L` insertion is explicitly known to be supported.
    pub fn insert_line_supported(&self) -> bool {
        self.capabilities.insert_line == Capability::Supported
    }

    /// Updates the geometry reported by a headless session. Used to simulate
    /// terminal resize without a real PTY.
    pub fn set_terminal_size(&mut self, cols: u16, rows: u16) {
        self.headless_size = (cols, rows);
    }

    /// True when this session must not perform direct OS terminal manipulation.
    pub fn is_headless(&self) -> bool {
        self.headless
    }

    /// True once [`restore`](TerminalSession::restore) has begun on this session (explicitly or
    /// from `Drop`): it has handed the terminal back and released its lease.
    pub(crate) fn restore_attempted(&self) -> bool {
        self.restore_attempted
    }

    /// Installs the process-global panic hook that best-effort restores the
    /// terminal on panic. Host-integration contract (issue #11, B4/B5):
    ///
    /// * Installed **once** per process (guarded by `PANIC_HOOK_SET`), and it
    ///   **chains** whatever hook was present at install time, so a host hook set
    ///   *before* the first [`TerminalSession::new`] still runs after LibGibson's
    ///   cleanup. A host that installs its hook *after* the first session replaces
    ///   LibGibson's and takes responsibility for restoration itself.
    /// * The restoration body is owner-thread-scoped (see [`owner_thread`]): it
    ///   fires only for a panic on the lease-owning thread, so a recoverable
    ///   non-owner worker-thread panic never touches the terminal (B3).
    fn ensure_panic_hook() {
        if !PANIC_HOOK_SET.swap(true, Ordering::SeqCst) {
            let default_hook = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                // Best-effort terminal restoration on panic, but only when the
                // panicking thread is the lease owner. Two gates: the lease must
                // be held (or mid-release), AND this must be the thread that took
                // it. A recoverable panic on a non-owner worker thread must not
                // tear down the owner's live terminal (issue #11, B3); if nobody
                // owns the terminal, the panic came from code that never touched
                // it. Either way, keep our hands off stdout and just chain through.
                if TERMINAL_LEASE.load(Ordering::SeqCst) != LEASE_AVAILABLE
                    && owner_thread() == Some(std::thread::current().id())
                {
                    PANIC_INPUT_MODES_INVALIDATED.store(true, Ordering::SeqCst);
                    #[cfg(unix)]
                    crate::input_endpoint::leave_raw_from_panic_hook();
                    #[cfg(not(unix))]
                    let _ = disable_raw_mode();
                    if let Some(mut out) = owner_output() {
                        // Set before writing: a partial write still changed the screen.
                        PANIC_SCREEN_INVALIDATED.store(true, Ordering::SeqCst);
                        // Disable exactly the reporting modes the owner turned on; the
                        // hook can't see the session, so it reads the lease-scoped flags.
                        if take_key_releases_pushed() {
                            // Before leaving the alternate screen: the push is on its stack. Claimed,
                            // so the restore that unwinding runs next does not pop again.
                            let _ = pop_key_releases(&mut out);
                            // No release will be reported now: stop delivering them (and late
                            // answers) even if the panic is caught and the caller keeps polling.
                            crate::input::set_key_releases_delivered(false);
                            KEY_RELEASES_ENDED.store(true, Ordering::SeqCst);
                        }
                        let modes = REPORTING_MODES.load(Ordering::SeqCst);
                        if modes & REPORT_FOCUS != 0 {
                            FOCUS_REPORTING_INVALIDATED.store(true, Ordering::SeqCst);
                            let _ = execute!(out, DisableFocusChange);
                        }
                        if modes & REPORT_MOUSE != 0 {
                            PANIC_MOUSE_CAPTURE_INVALIDATED.store(true, Ordering::SeqCst);
                            let _ = execute!(out, DisableMouseCapture);
                        }
                        // Free resident kitty images before leaving the alternate screen, so a
                        // panic doesn't strand pictures on the user's main screen (section 8).
                        // `try_lock` (best-effort): never stall the hook during unwinding; a
                        // caught panic's `restore` frees whatever this left.
                        let resident_images = take_resident_images_best_effort();
                        if !resident_images.is_empty() {
                            let _ = out.write_all(&kitty_delete_all(&resident_images));
                        }
                        let _ = execute!(out, Show, LeaveAlternateScreen, DisableBracketedPaste);
                        let _ = out.write_all(b"\x1b[0m\x1b[?2026l\x1b[?7h\x1b[?25h\r\n");
                        let _ = out.flush();
                    }
                }

                default_hook(info);
            }));
        }
    }

    /// Enables raw mode and bracketed paste for interactive operation. If the owner-thread panic
    /// hook ran and the panic was caught, requests both again on the next interactive entry.
    /// This is input recovery only. A `Context` recovers the alternate screen, cursor and its
    /// renderer's picture of the screen on its next write after such a panic (#328); code that
    /// drives a bare `TerminalSession` does not get that.
    pub fn enter_interactive(&mut self) -> io::Result<()> {
        if !self.is_tty || self.headless {
            return Ok(());
        }

        if self.restore_attempted || !self.owns_lease {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "enter_interactive after restore: this session has released the terminal",
            ));
        }

        self.reconcile_panic_input_modes();

        // Identity, not liveness: record that input is now a live controlling
        // terminal, so a later hangup (after which `isatty` reports false) still
        // routes through the hangup-aware poll path instead of demoting to the
        // spin-on-a-hung-fd backend (issue #79). Sampled BEFORE raw mode is entered, so a
        // hangup during the acquisition itself cannot recast a hung-up stdin as "reach the
        // terminal through /dev/tty" (#269 review); a no-op once latched.
        //
        // The input terminal itself is acquired here too (#345): raw mode, its restore and the
        // input source all use the lease's own descriptor for it, never a later stdin.
        #[cfg(unix)]
        let (acquired_kind, acquired_now) = crate::input_endpoint::acquire()?;
        #[cfg(unix)]
        let latched_now = crate::input::note_tty_source_acquired_as(acquired_kind);
        #[cfg(not(unix))]
        let latched_now = crate::input::note_tty_source_acquired();

        if !self.raw_mode_enabled {
            #[cfg(unix)]
            let entered = crate::input_endpoint::enter_raw();
            #[cfg(not(unix))]
            let entered = enable_raw_mode();
            if let Err(e) = entered {
                // Not acquired after all: withdraw the identity this call latched, if it
                // latched one. A latch (and source, with its queued events) established
                // earlier, by a public poll for instance, is not this call's to undo.
                if let Some(identity) = latched_now {
                    crate::input::forget_tty_source_acquisition(identity);
                }
                #[cfg(unix)]
                if acquired_now {
                    crate::input_endpoint::release();
                }
                return Err(e);
            }
            self.raw_mode_enabled = true;
            // Only once the acquisition has succeeded (a failed one leaves any existing source
            // and its queue alone): a source opened before it (an unmanaged public poll)
            // belongs to no lease. Retire it, so neither its queued events nor the result of
            // a poll already blocked on it are delivered as this owner's input.
            #[cfg(unix)]
            if acquired_now {
                crate::tty_source::reset();
            }
        }

        self.enable_bracketed_paste_on(&mut self.output_writer())?;

        // Active capability probe (kitty active-probe slice, #475), progressive and non-blocking:
        // fold in the verdict first if a probe armed earlier has since resolved (its reply — or its
        // deadline — reached the one event-loop input reader), then arm a fresh probe when the
        // environment left kitty-graphics unsettled. The probe NEVER blocks here and NEVER reads a
        // second descriptor, so first paint is not gated and the first keystrokes are not eaten;
        // detection simply upgrades `Unknown` → resolved a frame or two later, then pixels follow.
        #[cfg(unix)]
        {
            if let Some(evidence) = crate::tty_source::take_graphics_probe_result() {
                use crate::capability::probe::decide;
                let verdict = decide(&evidence, |k| std::env::var(k).ok());
                self.capabilities = self.capabilities.with_probe(&verdict);
            }
            if self.capabilities.kitty_graphics == Capability::Unknown
                && !self.graphics_probe_attempted
            {
                self.run_graphics_probe();
            }
        }

        Ok(())
    }

    /// Writes the capability-probe request and arms the input reader's fold to read the reply
    /// (kitty active-probe slice). It does NOT read or block here: the one event-loop reader folds
    /// the reply out of the normal input stream — forwarding any keystroke typed during the probe
    /// straight through, so input is never eaten and first paint is never gated — and
    /// [`enter_interactive`](Self::enter_interactive) folds the resolved verdict into `capabilities`
    /// on a later entry. Best-effort: a write error or a non-answering terminal simply leaves the
    /// capability `Unknown` → cells. It only extends detection, never turning an env-set value off.
    #[cfg(unix)]
    fn run_graphics_probe(&mut self) {
        use crate::capability::probe::probe_request_bytes;
        // One-shot: a single handshake per session, whatever its outcome. Latched before the early
        // returns below so a terminal that never answers is not re-armed on every poll.
        self.graphics_probe_attempted = true;
        // The reply is read by the one event-loop input reader (the capability-probe fold), from
        // the descriptor identity that loop uses; without a latched terminal source there is
        // nothing to read from, so skip.
        if crate::input::probe_terminal_source().is_none() {
            return;
        }
        {
            let mut out = self.output_writer();
            if out.write_all(probe_request_bytes()).is_err() || out.flush().is_err() {
                return;
            }
        }
        crate::tty_source::arm_graphics_probe(GRAPHICS_PROBE_BUDGET);
    }

    /// Takes the owner-thread panic hook's screen notice (#328). On `true` the hook has shown the
    /// cursor, so the cursor flag is cleared and the next hide is written again; the caller must
    /// also discard its renderer's picture of the screen and call
    /// [`reenter_alternate_screen_after_panic`](Self::reenter_alternate_screen_after_panic).
    pub(crate) fn take_panic_screen_notice(&mut self) -> bool {
        if !(self.owns_lease && PANIC_SCREEN_INVALIDATED.swap(false, Ordering::SeqCst)) {
            return false;
        }
        self.cursor_hidden = false;
        true
    }

    /// Re-enters the alternate screen that the owner-thread panic hook left, when this session was
    /// on it (#328). `alt_screen_active` stays set throughout, so a failed re-entry write keeps
    /// the obligation to leave the alternate screen on restore.
    pub(crate) fn reenter_alternate_screen_after_panic(&mut self) -> io::Result<()> {
        if !self.is_tty || self.headless || !self.alt_screen_active {
            return Ok(());
        }
        self.ensure_mode_owner()?;
        let mut out = self.output_writer();
        self.switch_screen_on(&mut out, |o| execute!(o, EnterAlternateScreen), true)
    }

    fn reconcile_panic_input_modes(&mut self) {
        if self.owns_lease && PANIC_INPUT_MODES_INVALIDATED.swap(false, Ordering::SeqCst) {
            self.raw_mode_enabled = false;
            // A failed panic-hook disable may have left paste enabled. Keep cleanup ownership
            // even if raw-mode re-entry fails before another paste request can be made.
            self.bracketed_paste_confirmed = false;
        }
    }

    fn enable_bracketed_paste_on(&mut self, out: &mut impl Write) -> io::Result<()> {
        if !self.bracketed_paste_confirmed {
            // A failed write or flush may still have enabled paste at the terminal. Retain a
            // cleanup obligation, but retry the request until a write and flush both succeed.
            self.bracketed_paste_enabled = true;
            execute!(out, EnableBracketedPaste)?;
            self.bracketed_paste_confirmed = true;
        }
        Ok(())
    }

    fn disable_bracketed_paste_on(&mut self, out: &mut impl Write) -> io::Result<()> {
        if !self.bracketed_paste_enabled {
            return Ok(());
        }
        let result = execute!(out, DisableBracketedPaste);
        self.bracketed_paste_enabled = false;
        self.bracketed_paste_confirmed = false;
        result
    }

    /// Enters alternate screen mode (fullscreen). A restored session no longer owns the
    /// terminal and returns `NotConnected` rather than changing a later owner's screen.
    pub fn enter_alternate_screen(&mut self) -> io::Result<()> {
        if !self.is_tty || self.headless {
            return Ok(());
        }
        self.ensure_mode_owner()?;
        if self.alt_screen_active {
            return Ok(());
        }
        let mut out = self.output_writer();
        self.switch_screen_on(&mut out, |o| execute!(o, EnterAlternateScreen), true)
    }

    /// Leaves alternate screen mode. On a restored session (or one that never held the lease)
    /// this is a no-op that writes nothing and returns `Ok`: teardown never fails after restore.
    pub fn leave_alternate_screen(&mut self) -> io::Result<()> {
        if !self.is_tty || self.headless || self.restore_attempted || !self.owns_lease {
            return Ok(());
        }
        if !self.alt_screen_active {
            return Ok(());
        }
        let mut out = self.output_writer();
        self.switch_screen_on(&mut out, |o| execute!(o, LeaveAlternateScreen), false)
    }

    /// A relinquished interactive session must not operate on a later owner's terminal.
    fn ensure_mode_owner(&self) -> io::Result<()> {
        if self.restore_attempted || !self.owns_lease {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "terminal session has released its ownership lease",
            ));
        }
        Ok(())
    }

    /// Relocates this process's key-release push across a screen switch, then performs the
    /// switch, for [`enter_alternate_screen`](Self::enter_alternate_screen) and
    /// [`leave_alternate_screen`](Self::leave_alternate_screen). The kitty keyboard-flag
    /// stacks are per screen, so the push on the old screen is popped and a fresh one placed
    /// on the new one. Generic over the writer so the failure paths can be tested without a
    /// real terminal.
    ///
    /// #305: the push bit is CLAIMED (via [`take_key_releases_pushed`]) the moment the pop
    /// *succeeds*, so if the switch below then fails, no later `restore`/`Drop`/retry
    /// pops a second time and removes another program's keyboard-stack entry. A pop that *fails*
    /// leaves the bit set and propagates, allowing restore to try a pop. A failed write or flush
    /// does not prove whether the terminal applied that pop. The re-push sets the bit *before*
    /// its write, because a torn re-push may already have placed our push on the new screen and
    /// so must stay
    /// poppable (the same defensive unwinding the initial enable uses). A failed switch marks
    /// reporting ended via [`on_key_release_push_lost`](Self::on_key_release_push_lost) without
    /// touching raw mode.
    ///
    /// This closes the specific #305 case — a successful pop followed by a failed switch. Under a
    /// buffered pop whose flush tears then recovers, or a re-push that writes nothing, the
    /// best-effort bit can still mis-pop once on restore: the same non-atomic-write limitation the
    /// initial enable carries and `docs/RELEASE_CONTRACT.md` §9 discloses, which a per-screen
    /// push/pop protocol over buffered stdout cannot fully avoid.
    fn switch_screen_on<W: Write>(
        &mut self,
        out: &mut W,
        switch: impl FnOnce(&mut W) -> io::Result<()>,
        alt_active_after: bool,
    ) -> io::Result<()> {
        let follow = self.key_release_reporting_live();
        if follow {
            // Leave the bit set on failure, so restore can try to pop. A failed write or flush
            // cannot establish whether the terminal has already applied the pop.
            pop_key_releases(out)?;
            // The pop succeeded: claim the bit now, so a failed switch does not cause a later
            // restore/Drop to pop a second time and remove another program's entry (#305).
            take_key_releases_pushed();
        }
        if let Err(e) = switch(&mut *out) {
            if follow {
                self.on_key_release_push_lost();
            }
            return Err(e);
        }
        self.alt_screen_active = alt_active_after;
        if follow {
            // Set the bit BEFORE the re-push: a torn or failed re-push write may already have
            // placed our push on the new screen's stack, so it must stay poppable by restore/Drop
            // (the same defensive unwinding the initial enable uses). This is deliberately the
            // opposite of the pop above, which clears the bit after success. Neither choice
            // guarantees ownership after an ambiguous I/O failure.
            REPORTING_MODES.fetch_or(REPORT_KEY_RELEASE, Ordering::SeqCst);
            request_key_releases(out)?;
        }
        Ok(())
    }

    /// Reconciles session state after a key-release push was lost mid screen-switch (#305):
    /// the `REPORT_KEY_RELEASE` bit is already clear after the successful pop and failed switch,
    /// so stop delivering releases and mark reporting disabled. Raw mode is still on, so its
    /// cleanup obligation must stay intact. Panic-triggered input invalidation is handled
    /// separately on the next interactive entry.
    fn on_key_release_push_lost(&mut self) {
        self.key_release_reporting_enabled = false;
        crate::input::set_key_releases_delivered(false);
        #[cfg(unix)]
        crate::tty_source::forget_keyboard_replies();
    }

    /// Enables or disables SGR mouse-capture reporting, tracked by the session so
    /// [`restore`](TerminalSession::restore), `Drop` and the panic hook all unwind
    /// it — unlike the raw `input::set_mouse_capture` free function, whose
    /// enable leaks on any early return or panic. Idempotent; a no-op on a non-TTY
    /// or headless session. On enable the flag is set *before* the write, so even a
    /// failed or partial enable is still disabled on restore. An unconfirmed enable, an uncertain
    /// disable, or a caught owner-thread panic causes the next enable to send a fresh request.
    /// Success means the request was written and flushed, not that the terminal supports it.
    /// On a restored interactive session, enabling returns `NotConnected` and disabling is a no-op
    /// that returns `Ok`; neither writes anything or changes the current owner's reporting modes.
    pub fn set_mouse_capture(&mut self, enable: bool) -> io::Result<()> {
        if !self.is_tty || self.headless {
            return Ok(());
        }
        if !enable && (self.restore_attempted || !self.owns_lease) {
            return Ok(());
        }
        self.ensure_mode_owner()?;
        self.set_mouse_capture_on(enable, &mut self.output_writer())
    }

    fn set_mouse_capture_on(&mut self, enable: bool, out: &mut impl Write) -> io::Result<()> {
        if self.owns_lease && PANIC_MOUSE_CAPTURE_INVALIDATED.swap(false, Ordering::SeqCst) {
            self.mouse_capture_confirmed = false;
        }
        if enable {
            if self.mouse_capture_confirmed {
                return Ok(());
            }
            // Retain cleanup ownership even if any part of the write or flush fails.
            self.mouse_capture_enabled = true;
            REPORTING_MODES.fetch_or(REPORT_MOUSE, Ordering::SeqCst);
            execute!(out, EnableMouseCapture)?;
            self.mouse_capture_confirmed = true;
        } else {
            if !self.mouse_capture_enabled {
                return Ok(());
            }
            // A failed disable could have taken effect; do not treat the old enable as confirmed.
            self.mouse_capture_confirmed = false;
            execute!(out, DisableMouseCapture)?;
            self.mouse_capture_enabled = false;
            REPORTING_MODES.fetch_and(!REPORT_MOUSE, Ordering::SeqCst);
        }
        Ok(())
    }

    /// Whether the session's most recent mouse-enable request was written and flushed without
    /// an intervening uncertain transition. This does not establish terminal support.
    pub fn mouse_capture_enabled(&self) -> bool {
        self.mouse_capture_confirmed
            && !(self.owns_lease && PANIC_MOUSE_CAPTURE_INVALIDATED.load(Ordering::SeqCst))
    }

    /// Requests or disables focus-change reporting, tracked for cleanup like
    /// [`set_mouse_capture`](TerminalSession::set_mouse_capture). If a write or flush fails,
    /// the terminal state is unknown and the next enable retries the request. A caught owner-thread
    /// panic also invalidates the prior request. A successful write does not establish that the
    /// terminal supports focus reporting. Headless and non-TTY sessions are no-ops; enabling a
    /// restored interactive session returns `NotConnected`, and disabling it is a no-op.
    pub fn set_focus_reporting(&mut self, enable: bool) -> io::Result<()> {
        if !self.is_tty || self.headless {
            return Ok(());
        }
        if !self.owns_lease || self.restore_attempted {
            return if enable {
                Err(io::Error::new(
                    io::ErrorKind::NotConnected,
                    "terminal session is not active",
                ))
            } else {
                Ok(())
            };
        }
        self.set_focus_reporting_with_writer(enable, &mut self.output_writer())
    }

    fn set_focus_reporting_with_writer(
        &mut self,
        enable: bool,
        out: &mut impl Write,
    ) -> io::Result<()> {
        if FOCUS_REPORTING_INVALIDATED.swap(false, Ordering::SeqCst) {
            self.focus_reporting_confirmed = false;
        }
        if (enable && self.focus_reporting_confirmed) || (!enable && !self.focus_reporting_enabled)
        {
            return Ok(());
        }
        // Until the flush succeeds the terminal's state is unknown: retain ownership for cleanup,
        // but do not let a retry report success without sending another request.
        self.focus_reporting_confirmed = false;
        if enable {
            self.focus_reporting_enabled = true;
            REPORTING_MODES.fetch_or(REPORT_FOCUS, Ordering::SeqCst);
            execute!(out, EnableFocusChange)?;
            self.focus_reporting_confirmed = true;
        } else {
            execute!(out, DisableFocusChange)?;
            self.focus_reporting_enabled = false;
            REPORTING_MODES.fetch_and(!REPORT_FOCUS, Ordering::SeqCst);
        }
        Ok(())
    }

    /// Whether this session owns a focus-reporting request and must disable it during cleanup.
    /// After a failed write the terminal's actual state is unknown; `true` does not confirm delivery.
    pub fn focus_reporting_enabled(&self) -> bool {
        self.focus_reporting_enabled
    }

    /// Asks the terminal to report key releases, or stops asking (#275). **Off by default.**
    ///
    /// A terminal reports key presses and autorepeats, not releases, so a program that acts
    /// while a key is held has to infer the hold ([`crate::hold`]), and two keys cannot be held
    /// at once (autorepeat follows only the last key pressed). A terminal that speaks the kitty
    /// keyboard protocol can report releases (tested in kitty 0.32.2; foot, Ghostty and WezTerm
    /// with its kitty-keyboard option implement the protocol but are not tested). On
    /// enable this pushes the protocol's flags for the current screen and asks the terminal
    /// whether it took them; the answer arrives in input order as
    /// [`Event::KeyReleaseReporting`](crate::input::Event::KeyReleaseReporting): `Active`, after
    /// which every key that goes up is reported as an
    /// [`Event::KeyRelease`](crate::input::Event::KeyRelease), or `Unsupported`: the terminal
    /// answered only the device attributes query, or took only some of the flags (without them
    /// all, Enter, Tab, Backspace and Esc report their release as a second press). `Unsupported`
    /// is final: once any poll hands it out (a [`Context`](crate::context::Context) poll,
    /// [`input::poll_event`](crate::input::poll_event) or a
    /// [`TerminalSource`](crate::event_source::TerminalSource), whatever context reads it), no
    /// [`Event::KeyRelease`](crate::input::Event::KeyRelease) is delivered from then on, including
    /// any already queued behind the answer, and reporting is withdrawn as by disabling it, with
    /// one pop of the push, never repeated: by this session's `Context` poll that handed it out,
    /// else on this session's next `Context` poll, enable, disable or screen switch, or at
    /// `restore`, `Drop` or the panic hook. An answer counts only for the request it answers: one
    /// decoded before reporting was last enabled or disabled is dropped by whichever poll reads
    /// it, and changes nothing. A device attributes reply to somebody else's earlier
    /// query, arriving first, cannot be told apart and reads as `Unsupported` too. A terminal
    /// that answers neither query leaves the session press-only with no answer at all.
    ///
    /// While enabled the terminal sends every key as an escape sequence. LibGibson decodes most
    /// into the same [`Event::Key`](crate::input::Event::Key)s as before (`Esc`, `Enter`, `Tab`,
    /// `Backspace`, Ctrl and Alt chords, shifted symbols such as `!`), with these differences: a
    /// shifted letter is its capital without `SHIFT` (Ctrl+Shift+W is `W` with Ctrl, not `w`);
    /// Caps Lock does not change a letter (`a`, not `A`); and Ctrl+I, Ctrl+M and Ctrl+[ are Ctrl
    /// chords of `i`, `m` and `[`, not `Tab`, `Enter` and `Esc`. Modifier keys alone are reported,
    /// and not delivered. Text typed through an input method may not arrive: enable this for
    /// direct key control (a game), not for text entry.
    ///
    /// Enabling enters interactive (raw) mode first ([`enter_interactive`](Self::enter_interactive)),
    /// so the terminal's answer is never echoed. Tracked and unwound like
    /// [`set_mouse_capture`](TerminalSession::set_mouse_capture):
    /// `restore`, `Drop` and the panic hook pop the flags. Once the panic hook has popped them,
    /// even for a panic that is caught, no release or terminal answer is delivered,
    /// [`key_release_reporting_enabled`](Self::key_release_reporting_enabled) is false, and
    /// `Unsupported` is delivered once: by the next `Context` poll, or, if the terminal answers
    /// first, just before that answer by whichever poll hands it out. So even if reporting was
    /// enabled again meanwhile, it comes before the new answer, and an application tracking holds
    /// switches back to inferred holds. A `Context` poll that fails to re-enter raw mode leaves
    /// it for the next. A process killed outright (SIGKILL)
    /// leaves them pushed and the shell then receives escape sequences for Enter; kitty's reset
    /// (Ctrl+Shift+Delete) clears them. Moving between the main and alternate screen while enabled
    /// pops the flags on the screen being left and asks again on the new one, so a second answer
    /// follows. Disabling pops the flags (the one entry this session pushed, which restores the
    /// flags in force before it: legacy keys only if nothing else, such as the host of an inline
    /// session, had pushed its own) and drops anything not yet delivered: an answer, a
    /// release; an application tracking holds then calls
    /// [`HoldTracker::set_releases_reported(false)`](crate::hold::HoldTracker::set_releases_reported)
    /// itself. A release names its key as the press did for the 32 most recent keys still down,
    /// except a shifted symbol pressed just before the flags take effect and let go without an
    /// autorepeat, which is named as its press only when it is the single such press decoded
    /// before the flags reply (otherwise `!` is released as `1`;
    /// [#312](https://github.com/femboy2112/libgibson/issues/312)).
    /// Idempotent; a no-op off Unix and on a non-TTY or headless session. On a session that has
    /// been restored (it no longer holds the terminal), enabling returns `NotConnected` and
    /// disabling is a no-op that returns `Ok`; neither writes anything.
    pub fn set_key_release_reporting(&mut self, enable: bool) -> io::Result<()> {
        self.key_release_reporting_live();
        if enable
            && cfg!(unix)
            && self.is_tty
            && !self.headless
            && (!self.owns_lease || self.restore_attempted)
        {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "terminal session is not active",
            ));
        }
        if !cfg!(unix)
            || !self.is_tty
            || self.headless
            || !self.owns_lease
            || self.restore_attempted
            || enable == self.key_release_reporting_enabled
        {
            return Ok(());
        }
        if enable {
            // Raw mode first: the terminal answers at once, and a cooked terminal would echo the
            // answer onto the screen (and hold it back until a newline).
            self.enter_interactive()?;
        }
        let mut out = self.output_writer();
        if enable {
            // Flags set before the write, so even a failed or partial enable is unwound.
            self.key_release_reporting_enabled = true;
            REPORTING_MODES.fetch_or(REPORT_KEY_RELEASE, Ordering::SeqCst);
            crate::input::set_key_releases_delivered(true);
            request_key_releases(&mut out)
        } else {
            let result = if take_key_releases_pushed() {
                pop_key_releases(&mut out)
            } else {
                Ok(())
            };
            self.key_release_reporting_enabled = false;
            crate::input::set_key_releases_delivered(false);
            // An answer still on its way belongs to a request no one is waiting for.
            #[cfg(unix)]
            crate::tty_source::forget_keyboard_replies();
            result
        }
    }

    /// Whether session-owned key-release reporting is currently enabled (requested; whether the
    /// terminal confirmed it is the answer event's business). False once the panic hook has popped
    /// the flags, even if the panic was caught, and once an `Unsupported` answer has been handed
    /// out, by any poll.
    pub fn key_release_reporting_enabled(&self) -> bool {
        self.key_release_reporting_enabled
            && key_releases_pushed()
            && crate::input::key_releases_delivered()
    }

    /// Whether reporting is still on, after noticing that the panic hook popped the flags (a
    /// caught panic; the hook already stopped delivery) or that an `Unsupported` answer was handed
    /// out (delivery is off; the push is popped here): then it is off, and enabling again pushes
    /// anew (#275 re-review).
    fn key_release_reporting_live(&mut self) -> bool {
        if self.key_release_reporting_enabled && !key_releases_pushed() {
            self.key_release_reporting_enabled = false;
            crate::input::set_key_releases_delivered(false);
            // The panic-input notice independently reconciles raw mode on interactive entry.
            // That entry may already have re-enabled raw mode before Kitty is reconciled;
            // clearing its bookkeeping here would forget a live cleanup obligation.
        } else if self.key_release_reporting_enabled && !crate::input::key_releases_delivered() {
            // An `Unsupported` answer was handed out (by whichever poll): withdraw this session's
            // push, once (claimed, so restore, `Drop` and the panic hook never pop it again).
            // Best effort, like the pop in a disable: a failed write is not retried.
            if take_key_releases_pushed() {
                let _ = pop_key_releases(&mut self.output_writer());
            }
            self.key_release_reporting_enabled = false;
            #[cfg(unix)]
            crate::tty_source::forget_keyboard_replies();
        }
        self.key_release_reporting_enabled
    }

    /// Notes what the panic hook or an `Unsupported` answer ended (see
    /// [`key_release_reporting_live`](Self::key_release_reporting_live)); a `Context` poll calls
    /// this before and after polling, so the push is withdrawn right after the answer is handed
    /// out, or on the owner's next poll if another reader handed it out.
    pub(crate) fn sync_key_release_reporting(&mut self) {
        // A restored session holds nothing to sync: the terminal, and any push on it, may be
        // another session's now. (Restore already cleared what this would read; this says so
        // where the next reader looks.)
        if self.restore_attempted {
            return;
        }
        self.key_release_reporting_live();
    }

    /// Whether the panic hook ended key-release reporting and nobody has said so yet (#275); true
    /// once per end, for the lease owner only, unless the Unix source took the notice first to
    /// queue it before an answer ([`take_key_releases_ended_notice`]). The poll then delivers
    /// `Unsupported`, so a client still waiting for releases switches back to inferred holds.
    /// Raw input is reconciled independently on the next interactive entry.
    /// Re-enabling does not clear it: the client must see `Unsupported` before any later answer.
    pub(crate) fn take_key_releases_ended(&mut self) -> bool {
        if !self.owns_lease || !KEY_RELEASES_ENDED.swap(false, Ordering::SeqCst) {
            return false;
        }
        self.key_release_reporting_live();
        true
    }

    /// Puts back a notice [`take_key_releases_ended`](Self::take_key_releases_ended) took when
    /// the poll that would have delivered it failed first.
    pub(crate) fn keep_key_releases_ended(&mut self) {
        KEY_RELEASES_ENDED.store(true, Ordering::SeqCst);
    }

    /// Hides the hardware cursor.
    pub fn hide_cursor(&mut self) -> Option<&'static [u8]> {
        if !self.is_tty || self.cursor_hidden {
            return None;
        }
        self.cursor_hidden = true;
        Some(b"\x1b[?25l")
    }

    /// Shows the hardware cursor.
    pub fn show_cursor(&mut self) -> Option<&'static [u8]> {
        if !self.is_tty || !self.cursor_hidden {
            return None;
        }
        self.cursor_hidden = false;
        Some(b"\x1b[?25h")
    }

    /// Sets whether synchronized-update mode (CSI ? 2026) is used.
    pub fn set_sync_updates(&mut self, enabled: bool) {
        self.sync_updates_enabled = enabled;
    }

    pub fn sync_updates(&self) -> bool {
        self.sync_updates_enabled && self.is_tty
    }

    /// Restores all modified terminal settings back to normal.
    ///
    /// One-shot, best-effort, first-error-reporting (issue #11, B1/B2):
    ///
    /// * It attempts *every* cleanup step exactly once — show cursor, disable
    ///   bracketed paste, leave the alternate screen, reset styling/sync/wrap,
    ///   disable raw mode — even if an earlier step fails, and returns the
    ///   **first** error encountered (or `Ok(())`). A half-restored terminal is
    ///   worse than a fully-attempted, reported one.
    /// * It is a one-shot latch: the first call marks the session
    ///   `restore_attempted`, so `Drop` and any later `restore()` are clean
    ///   no-ops. Transient failures are **not** retried — the mode that actually
    ///   breaks a shell (raw mode) is restored via a termios ioctl independent of
    ///   the output stream, so retrying a broken stdout could not do better.
    /// * The lease is released to [`TerminalLease::Available`] regardless of
    ///   write success. A failed restore does not poison ownership: another
    ///   session may acquire, and if the output stream is genuinely broken its
    ///   writes fail the same way — that is the caller's signal to handle,
    ///   surfaced through the returned `Err`.
    pub fn restore(&mut self) -> io::Result<()> {
        // Nothing to undo on a headless session or without the lease (a non-terminal session
        // never takes it), and a session already restored is a no-op: this is what makes
        // Drop-after-explicit a clean close instead of a second reset blob on the wire. The
        // lease decides, not the public `is_tty` field: an owner that clears `is_tty` still
        // holds a raw terminal and the lease, and both must be given back (#330).
        if self.restore_attempted || self.headless || !self.owns_lease {
            return Ok(());
        }

        self.restore_attempted = true;
        if self.owns_lease {
            TERMINAL_LEASE.store(LEASE_RESTORING, Ordering::SeqCst);
        }

        // Best-effort completion, first-error reporting: attempt every op even
        // after one fails, but surface the first wound rather than swallow it.
        // A half-restored terminal is worse than a reported one.
        let mut first_err: Option<io::Error> = None;
        let mut record = |result: io::Result<()>| {
            if let Err(err) = result {
                if first_err.is_none() {
                    first_err = Some(err);
                }
            }
        };

        let mut out = self.output_writer();

        // Unwind opt-in reporting FIRST, reverse of enable order (key releases, focus,
        // then mouse). Each disable is emitted only when the mode was actually enabled,
        // so a session that never turned these on writes the exact same restore
        // bytes as before (the PTY/golden streams are unchanged). The key-release pop
        // must precede leaving the alternate screen: the push is on that screen's stack.
        if self.key_release_reporting_enabled {
            // The panic hook may already have popped (it claims the pop): never pop twice.
            if take_key_releases_pushed() {
                record(pop_key_releases(&mut out));
            }
            self.key_release_reporting_enabled = false;
            crate::input::set_key_releases_delivered(false);
        }
        #[cfg(unix)]
        crate::tty_source::forget_keyboard_replies();
        if self.focus_reporting_enabled {
            record(execute!(out, DisableFocusChange));
            self.focus_reporting_enabled = false;
            self.focus_reporting_confirmed = false;
        }
        if self.mouse_capture_enabled {
            record(execute!(out, DisableMouseCapture));
            self.mouse_capture_enabled = false;
            self.mouse_capture_confirmed = false;
        }

        if self.cursor_hidden {
            record(execute!(out, Show));
            self.cursor_hidden = false;
        }

        record(self.disable_bracketed_paste_on(&mut out));

        // Free any resident kitty images BEFORE leaving the alternate screen, so no picture
        // outlives the session on the user's main screen (design section 8). Draining the
        // shared registry (take) means a panic hook that already freed leaves nothing to
        // repeat, and an orderly close leaves the registry empty for the next lease.
        let resident_images = take_resident_images();
        if !resident_images.is_empty() {
            record(out.write_all(&kitty_delete_all(&resident_images)));
        }

        if self.alt_screen_active {
            record(execute!(out, LeaveAlternateScreen));
            self.alt_screen_active = false;
        }

        // Reset styling, synchronized update state, enable autowrap, show cursor
        record(out.write_all(b"\x1b[0m\x1b[?2026l\x1b[?7h\x1b[?25h"));
        record(out.flush());

        if self.raw_mode_enabled {
            // Restored on the terminal raw mode was entered on, never a replacement stdin (#345).
            #[cfg(unix)]
            record(crate::input_endpoint::leave_raw());
            #[cfg(not(unix))]
            record(disable_raw_mode());
            self.raw_mode_enabled = false;
        }
        // Retire the input source BEFORE giving the endpoint up, so no poll can fall through to
        // whatever stdin is now during the release; the second retirement below drops a source
        // a concurrent poll may have opened on the endpoint in between.
        #[cfg(unix)]
        if self.owns_lease {
            crate::input::clear_tty_source();
            crate::input_endpoint::release();
        }

        // Relinquish the latched terminal identity with the terminal itself, so a
        // later acquisition re-establishes it and separate sessions stay isolated.
        crate::input::clear_tty_source();

        // Release last, once the ops are done: clear the owner thread and hand
        // the lease back to the pool only after we've stopped touching the
        // terminal. Even if the writes above failed, raw mode was still restored
        // via termios (an ioctl, not the failed output fd) and the lease returns
        // to Available: a broken output stream is the caller's to see (via the
        // returned Err), not a reason to wedge the lease shut (issue #11, B1/B2).
        if self.owns_lease {
            REPORTING_MODES.store(0, Ordering::SeqCst);
            FOCUS_REPORTING_INVALIDATED.store(false, Ordering::SeqCst);
            KEY_RELEASES_ENDED.store(false, Ordering::SeqCst);
            PANIC_MOUSE_CAPTURE_INVALIDATED.store(false, Ordering::SeqCst);
            PANIC_INPUT_MODES_INVALIDATED.store(false, Ordering::SeqCst);
            PANIC_SCREEN_INVALIDATED.store(false, Ordering::SeqCst);
            set_owner_thread(None);
            set_owner_output(Weak::new());
            self.output_endpoint = None;
            TERMINAL_LEASE.store(LEASE_AVAILABLE, Ordering::SeqCst);
            self.owns_lease = false;
        }

        match first_err {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    /// Returns current terminal dimensions (columns, rows), substituting 80x24 when the size
    /// cannot be read. For a decision that must not pass on a failed read, see
    /// [`try_terminal_size`](Self::try_terminal_size).
    pub fn terminal_size(&self) -> (u16, u16) {
        if self.headless {
            self.headless_size
        } else if let Some(endpoint) = &self.output_endpoint {
            // The acquired output, not whichever terminal `/dev/tty` or fd 1 is now. A failed
            // read keeps the documented fallback rather than asking another terminal.
            endpoint.size().unwrap_or((80, 24))
        } else if self.is_tty {
            crossterm::terminal::size().unwrap_or((80, 24))
        } else {
            (80, 24)
        }
    }

    /// Returns the current terminal dimensions (columns, rows), or the error that stopped them
    /// being read. Unlike [`terminal_size`](Self::terminal_size) it never substitutes 80x24.
    ///
    /// - **Headless** ([`headless`](Self::headless)): `Ok` of the geometry the session was
    ///   created with or last given by `set_terminal_size`, returned as set (not validated).
    /// - **Acquired output endpoint** (a session that owns the terminal): the size of that
    ///   output (`TIOCGWINSZ` on Unix). An ioctl failure, or a zero dimension (which a terminal
    ///   reports while it is going away), is an `Err`.
    /// - **Other terminal** (`is_tty` without an owned endpoint): the size crossterm reports;
    ///   its error, or a zero dimension, is an `Err`.
    /// - **Not a terminal**: `Err` of kind [`io::ErrorKind::Unsupported`]. There is no fallback.
    ///
    /// A caller making a consent or safety decision from the size (for example "is the terminal
    /// at least N x M") MUST use this method and treat `Err` as "not satisfied":
    /// `terminal_size` substitutes 80x24 on failure, so a gate built on it passes when the read
    /// fails.
    pub fn try_terminal_size(&self) -> io::Result<(u16, u16)> {
        if self.headless {
            Ok(self.headless_size)
        } else if let Some(endpoint) = &self.output_endpoint {
            endpoint.size()
        } else if self.is_tty {
            match crossterm::terminal::size()? {
                (0, _) | (_, 0) => Err(io::Error::other("terminal reported a zero size")),
                size => Ok(size),
            }
        } else {
            Err(io::Error::new(io::ErrorKind::Unsupported, "not a terminal"))
        }
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

#[cfg(all(test, unix))]
mod try_terminal_size_tests {
    //! `try_terminal_size` must surface a failed size read instead of the 80x24 fallback.
    //! Sessions here come from `headless` (no lease, `owns_lease == false`, so `restore`/`Drop`
    //! return early and never touch the real terminal) with private fields adjusted. No
    //! process-global state is read or written.
    use super::*;

    /// A non-headless session whose captured output is `/dev/null`, so `TIOCGWINSZ` fails.
    fn session_with_failing_endpoint() -> TerminalSession {
        let file = std::fs::File::open("/dev/null").expect("open /dev/null");
        let mut s = TerminalSession::headless(80, 24);
        s.headless = false;
        s.is_tty = true;
        s.output_endpoint = Some(Arc::new(SessionEndpoint { file }));
        s
    }

    #[test]
    fn a_failed_endpoint_size_read_is_an_error() {
        assert!(session_with_failing_endpoint().try_terminal_size().is_err());
    }

    #[test]
    fn terminal_size_keeps_the_80x24_fallback_on_the_same_failure() {
        assert_eq!(session_with_failing_endpoint().terminal_size(), (80, 24));
    }

    #[test]
    fn a_non_terminal_session_is_an_error_not_80x24() {
        let mut s = TerminalSession::headless(80, 24);
        s.headless = false;
        s.is_tty = false;
        s.output_endpoint = None;
        assert!(s.try_terminal_size().is_err());
    }

    #[test]
    fn headless_size_is_returned_as_is() {
        let mut s = TerminalSession::headless(100, 40);
        assert_eq!(s.try_terminal_size().unwrap(), (100, 40));
        s.set_terminal_size(33, 7);
        assert_eq!(s.try_terminal_size().unwrap(), (33, 7));
    }
}

#[cfg(all(test, unix))]
mod key_release_switch_tests {
    //! #305: a failed screen-switch write after a successful kitty-flag pop must not strand
    //! the `REPORT_KEY_RELEASE` bit set — otherwise a later `restore`/`Drop`/retry pops a
    //! second time and removes another program's keyboard-stack entry. These drive the
    //! writer-seam [`TerminalSession::switch_screen_on`] directly (a real PTY cannot fail only
    //! the second of two back-to-back writes), asserting the global push bit and the bytes.
    use super::*;
    use std::io::{self, Write};

    // These mutate process-global key-release state (the push bit, the delivery flag, and the
    // keyboard-query record `expect_keyboard_reply`/`forget_keyboard_replies` use), so they share
    // the one cross-module lock the `tty_source` query tests also hold — never interleaving with
    // them (#305 review: P3).
    fn lock() -> std::sync::MutexGuard<'static, ()> {
        crate::tty_source::queries_lock()
    }

    fn reset_globals() {
        REPORTING_MODES.store(0, Ordering::SeqCst);
        KEY_RELEASES_ENDED.store(false, Ordering::SeqCst);
        crate::input::set_key_releases_delivered(false);
        // Clear any `outstanding` left by a re-push, so a later `tty_source` query test is not
        // perturbed (review: P3).
        crate::tty_source::forget_keyboard_replies();
    }

    /// A headless session reporting itself as key-release-live, with raw mode genuinely on,
    /// and the process-global push bit set — the state at the top of a screen switch.
    fn reporting_live_session() -> TerminalSession {
        reset_globals();
        let mut s = TerminalSession::headless(80, 24);
        s.raw_mode_enabled = true;
        s.key_release_reporting_enabled = true;
        REPORTING_MODES.fetch_or(REPORT_KEY_RELEASE, Ordering::SeqCst);
        crate::input::set_key_releases_delivered(true);
        // Precondition: reporting is live, so a switch follows it.
        assert!(key_releases_pushed());
        s
    }

    /// Fails the first write whose bytes contain `needle`; captures the rest.
    struct NeedleFail {
        buf: Vec<u8>,
        needle: u8,
        armed: bool,
    }
    impl Write for NeedleFail {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            if self.armed && b.contains(&self.needle) {
                self.armed = false;
                return Err(io::Error::other("injected write failure"));
            }
            self.buf.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn switch_write_failure_clears_push_bit_and_averts_double_pop() {
        let _g = lock();
        let mut s = reporting_live_session();
        let mut buf: Vec<u8> = Vec::new();
        // Pop succeeds; the screen-switch write fails (EnterAlternateScreen).
        let r = s.switch_screen_on(&mut buf, |_o| Err(io::Error::other("switch failed")), true);
        assert!(r.is_err());
        assert!(
            !key_releases_pushed(),
            "#305: the push bit must be cleared after a failed switch"
        );
        assert_eq!(buf, b"\x1b[<u", "exactly one pop on the wire, no re-push");
        assert!(
            !take_key_releases_pushed(),
            "#305: restore/Drop must find no push to pop a second time"
        );
        assert!(
            !s.key_release_reporting_enabled,
            "reporting marked disabled"
        );
        assert!(!crate::input::key_releases_delivered(), "delivery stopped");
        assert!(
            s.raw_mode_enabled,
            "raw mode must stay ON so restore still disables it (the #305 nag)"
        );
        assert!(
            !s.alt_screen_active,
            "switch failed: not on the alternate screen"
        );
        reset_globals();
    }

    #[test]
    fn pop_failure_keeps_the_push_live_for_restore() {
        let _g = lock();
        let mut s = reporting_live_session();
        let mut w = NeedleFail {
            buf: Vec::new(),
            needle: b'<',
            armed: true,
        };
        let mut switched = false;
        let r = s.switch_screen_on(
            &mut w,
            |o| {
                switched = true;
                o.write_all(b"SW")
            },
            true,
        );
        assert!(r.is_err());
        assert!(
            !switched,
            "the switch must not run when the pop write fails"
        );
        // This writer accepted no pop bytes, so the push is still live in this controlled case.
        // The bit stays set so restore can attempt a pop. An I/O error in general does not
        // establish whether a terminal applied a partially written or flushed command.
        assert!(
            key_releases_pushed(),
            "#305 item 1: a failed pop leaves the still-live push claimable"
        );
        assert!(
            take_key_releases_pushed(),
            "restore pops the still-live push exactly once"
        );
        assert!(w.buf.is_empty(), "the failed pop wrote nothing");
        assert!(
            s.key_release_reporting_enabled,
            "a failed pop does not change reporting state"
        );
        assert!(s.raw_mode_enabled, "raw mode preserved");
        assert!(!s.alt_screen_active);
        reset_globals();
    }

    #[test]
    fn pop_flush_failure_leaves_ownership_uncertain() {
        struct FailFlush(Vec<u8>);
        impl Write for FailFlush {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0.extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::Error::other("injected flush failure"))
            }
        }
        let _g = lock();
        let mut s = reporting_live_session();
        let mut writer = FailFlush(Vec::new());
        let mut switched = false;
        let result = s.switch_screen_on(
            &mut writer,
            |_| {
                switched = true;
                Ok(())
            },
            true,
        );
        assert!(result.is_err());
        assert_eq!(
            writer.0, b"\x1b[<u",
            "the entire pop was accepted before flush failed"
        );
        assert!(!switched);
        assert!(key_releases_pushed(), "restore will attempt another pop");
        // This writer does not model a terminal: the bytes might have reached it. A retry can
        // therefore pop a foreign entry. The test pins bookkeeping, not successful restoration.
        reset_globals();
        s.raw_mode_enabled = false;
        s.key_release_reporting_enabled = false;
    }

    #[test]
    fn happy_path_relocates_the_push_and_restores_the_bit() {
        let _g = lock();
        let mut s = reporting_live_session();
        let mut buf: Vec<u8> = Vec::new();
        let r = s.switch_screen_on(&mut buf, |o| o.write_all(b"SW"), true);
        assert!(r.is_ok());
        assert!(
            key_releases_pushed(),
            "push re-set after a confirmed re-push"
        );
        assert_eq!(
            buf, b"\x1b[<uSW\x1b[>15u\x1b[?u\x1b[c",
            "pop, then switch, then re-push — unchanged happy-path byte order"
        );
        assert!(s.alt_screen_active);
        assert!(s.key_release_reporting_enabled);
        reset_globals();
    }

    #[test]
    fn repush_failure_keeps_the_bit_set_so_restore_pops_the_possibly_live_push() {
        let _g = lock();
        let mut s = reporting_live_session();
        // Pop ok, switch writes "SW" (ok), the re-push (`\x1b[>15u…`) fails on '>'.
        let mut w = NeedleFail {
            buf: Vec::new(),
            needle: b'>',
            armed: true,
        };
        let r = s.switch_screen_on(&mut w, |o| o.write_all(b"SW"), true);
        assert!(r.is_err());
        // A torn re-push may have placed our push on the new screen's stack, so the bit is set
        // before the write and restore can attempt a pop. If no push was applied, that attempt
        // may instead pop a foreign entry; the writer does not resolve terminal ownership.
        assert!(
            key_releases_pushed(),
            "#305: the re-push claim remains set after an error"
        );
        assert!(
            take_key_releases_pushed(),
            "restore can claim the bit for one pop attempt"
        );
        assert!(s.alt_screen_active, "the switch itself succeeded");
        assert!(
            s.key_release_reporting_enabled,
            "reporting stays on defensively, like a failed initial enable"
        );
        reset_globals();
    }

    #[test]
    fn repush_failure_does_not_leak_an_outstanding_keyboard_request() {
        // #312 review F3: `request_key_releases` records its request before the write. A failed
        // write must take that record back, or the unanswered request keeps the screen-switch
        // window open for ever and every later legacy press is tagged. (Fails before the repair:
        // the count stays 1 after the failed re-push.)
        let _g = lock();
        let mut s = reporting_live_session();
        let mut w = NeedleFail {
            buf: Vec::new(),
            needle: b'>',
            armed: true,
        };
        let r = s.switch_screen_on(&mut w, |o| o.write_all(b"SW"), true);
        assert!(r.is_err());
        assert_eq!(
            crate::tty_source::outstanding_keyboard_requests(),
            0,
            "a request whose write failed is not outstanding"
        );
        reset_globals();
    }

    #[test]
    fn a_failed_request_flush_does_not_leak_an_outstanding_keyboard_request() {
        // #312 review F3, the initial-enable path and a flush failure: the whole request was
        // accepted by the writer but the flush failed. Fails before the repair (count stays 1).
        struct FailFlush(Vec<u8>);
        impl Write for FailFlush {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0.extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::Error::other("injected flush failure"))
            }
        }
        let _g = lock();
        reset_globals();
        let mut w = FailFlush(Vec::new());
        assert!(request_key_releases(&mut w).is_err());
        assert_eq!(w.0, b"\x1b[>15u\x1b[?u\x1b[c");
        assert_eq!(crate::tty_source::outstanding_keyboard_requests(), 0);
        reset_globals();
    }

    #[test]
    fn a_written_request_stays_outstanding_until_answered() {
        // CONTROL (passes before and after the repair): a request whose write succeeded is
        // outstanding, so the screen-switch window opens for it.
        let _g = lock();
        reset_globals();
        let mut buf: Vec<u8> = Vec::new();
        request_key_releases(&mut buf).unwrap();
        assert_eq!(crate::tty_source::outstanding_keyboard_requests(), 1);
        reset_globals();
    }

    #[test]
    fn failed_switch_leaves_raw_mode_on_for_restore() {
        let _g = lock();
        let mut s = reporting_live_session();
        let mut buf: Vec<u8> = Vec::new();
        let _ = s.switch_screen_on(&mut buf, |_o| Err(io::Error::other("switch failed")), true);
        // #305 nag: the loss marked reporting disabled, so the next reconciliation must NOT
        // enter the `enabled && !pushed` branch that assumes the panic hook already dropped
        // raw mode. The hook did not run here; raw mode is still on and restore must disable it.
        let _ = s.key_release_reporting_live();
        assert!(
            s.raw_mode_enabled,
            "#305 nag: a failed switch must not route into the branch that drops raw mode"
        );
        reset_globals();
    }
}

#[cfg(all(test, unix))]
mod mouse_capture_fault_tests {
    use super::*;

    const ON: &[u8] = b"\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1015h\x1b[?1006h";
    const OFF: &[u8] = b"\x1b[?1006l\x1b[?1015l\x1b[?1003l\x1b[?1002l\x1b[?1000l";

    struct RestoreMouseBit(bool);
    impl Drop for RestoreMouseBit {
        fn drop(&mut self) {
            if self.0 {
                REPORTING_MODES.fetch_or(REPORT_MOUSE, Ordering::SeqCst);
            } else {
                REPORTING_MODES.fetch_and(!REPORT_MOUSE, Ordering::SeqCst);
            }
        }
    }

    struct FailPartial(Vec<u8>);
    impl Write for FailPartial {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if !self.0.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "injected partial write",
                ));
            }
            let n = bytes.len().min(4);
            self.0.extend_from_slice(&bytes[..n]);
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct FailFlush(Vec<u8>);
    impl Write for FailFlush {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "injected flush failure",
            ))
        }
    }

    fn check_failed_enable(partial: bool) {
        let _serial = crate::tty_source::queries_lock();
        let _restore = RestoreMouseBit(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_MOUSE != 0);
        let mut s = TerminalSession::headless(80, 24);
        REPORTING_MODES.fetch_and(!REPORT_MOUSE, Ordering::SeqCst);
        if partial {
            let mut out = FailPartial(Vec::new());
            assert!(s.set_mouse_capture_on(true, &mut out).is_err());
            assert!(!out.0.is_empty() && out.0.len() < ON.len());
        } else {
            let mut out = FailFlush(Vec::new());
            assert!(s.set_mouse_capture_on(true, &mut out).is_err());
            assert_eq!(out.0, ON);
        }
        assert!(s.mouse_capture_enabled, "cleanup remains owed");
        assert_ne!(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_MOUSE, 0);
        let mut retry = Vec::new();
        s.set_mouse_capture_on(true, &mut retry).unwrap();
        assert_eq!(retry, ON, "retry must reissue the entire enable");
        let mut duplicate = Vec::new();
        s.set_mouse_capture_on(true, &mut duplicate).unwrap();
        assert!(duplicate.is_empty());
        let mut cleanup = Vec::new();
        s.set_mouse_capture_on(false, &mut cleanup).unwrap();
        assert_eq!(cleanup, OFF);
    }

    #[test]
    fn failed_enable_partial_write_retries_and_retains_cleanup() {
        check_failed_enable(true);
    }

    #[test]
    fn failed_enable_flush_retries_and_retains_cleanup() {
        check_failed_enable(false);
    }

    #[test]
    fn failed_disable_flush_makes_enable_retry_and_preserves_cleanup() {
        let _serial = crate::tty_source::queries_lock();
        let _restore = RestoreMouseBit(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_MOUSE != 0);
        let mut s = TerminalSession::headless(80, 24);
        s.set_mouse_capture_on(true, &mut Vec::new()).unwrap();
        let mut fail = FailFlush(Vec::new());
        assert!(s.set_mouse_capture_on(false, &mut fail).is_err());
        assert_eq!(fail.0, OFF);
        assert!(s.mouse_capture_enabled, "failed disable retains cleanup");
        assert_ne!(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_MOUSE, 0);
        let mut retry = Vec::new();
        s.set_mouse_capture_on(true, &mut retry).unwrap();
        assert_eq!(retry, ON, "failed disable made the prior enable uncertain");
        let mut cleanup = Vec::new();
        s.set_mouse_capture_on(false, &mut cleanup).unwrap();
        assert_eq!(cleanup, OFF);
    }

    #[test]
    fn failed_enable_can_be_cleaned_up_without_an_enable_retry() {
        let _serial = crate::tty_source::queries_lock();
        let _restore = RestoreMouseBit(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_MOUSE != 0);
        for partial in [true, false] {
            let mut s = TerminalSession::headless(80, 24);
            if partial {
                assert!(s
                    .set_mouse_capture_on(true, &mut FailPartial(Vec::new()))
                    .is_err());
            } else {
                assert!(s
                    .set_mouse_capture_on(true, &mut FailFlush(Vec::new()))
                    .is_err());
            }
            let mut cleanup = Vec::new();
            s.set_mouse_capture_on(false, &mut cleanup).unwrap();
            assert_eq!(cleanup, OFF);
            assert_eq!(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_MOUSE, 0);
        }
    }

    #[test]
    fn failed_disable_retries_disable_and_keeps_cleanup_until_success() {
        let _serial = crate::tty_source::queries_lock();
        let _restore = RestoreMouseBit(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_MOUSE != 0);
        let mut s = TerminalSession::headless(80, 24);
        s.set_mouse_capture_on(true, &mut Vec::new()).unwrap();
        assert!(s
            .set_mouse_capture_on(false, &mut FailFlush(Vec::new()))
            .is_err());
        assert!(
            !s.mouse_capture_enabled(),
            "failed disable is not confirmed"
        );
        assert_ne!(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_MOUSE, 0);
        let mut cleanup = Vec::new();
        s.set_mouse_capture_on(false, &mut cleanup).unwrap();
        assert_eq!(cleanup, OFF);
        assert_eq!(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_MOUSE, 0);
    }

    #[test]
    fn restore_clears_mouse_panic_notice_before_next_lease() {
        const CHILD: &str = "GIBSON_MOUSE_NOTICE_CHILD";
        if std::env::var_os(CHILD).is_some() {
            // Isolated process: exercise the real restore path without disturbing the test runner's
            // process-global lease or terminal. Its stdout is redirected by the parent below.
            let mut owner = TerminalSession::headless(80, 24);
            owner.headless = false;
            owner.owns_lease = true;
            owner.output_endpoint = Some(SessionEndpoint::capture_stdout().unwrap());
            TERMINAL_LEASE.store(LEASE_OWNED, Ordering::SeqCst);
            set_owner_thread(Some(std::thread::current().id()));
            PANIC_MOUSE_CAPTURE_INVALIDATED.store(true, Ordering::SeqCst);
            owner.restore().unwrap();
            assert!(!PANIC_MOUSE_CAPTURE_INVALIDATED.load(Ordering::SeqCst));
            assert_eq!(TerminalSession::lease_state(), TerminalLease::Available);
            let mut next = TerminalSession::headless(80, 24);
            next.owns_lease = true;
            next.mouse_capture_confirmed = true;
            assert!(
                next.mouse_capture_enabled(),
                "old notice affected the next owner"
            );
            next.owns_lease = false;
            return;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "session::mouse_capture_fault_tests::restore_clears_mouse_panic_notice_before_next_lease",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[cfg(all(test, unix))]
mod panic_input_fault_tests {
    use super::*;

    struct NoticeGuard(bool);
    impl Drop for NoticeGuard {
        fn drop(&mut self) {
            PANIC_INPUT_MODES_INVALIDATED.store(self.0, Ordering::SeqCst);
        }
    }

    struct FailFlush(Vec<u8>);
    impl Write for FailFlush {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "injected flush failure",
            ))
        }
    }

    struct PartialThenFail(Vec<u8>);
    impl Write for PartialThenFail {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.0.is_empty() {
                let n = bytes.len().min(3);
                self.0.extend_from_slice(&bytes[..n]);
                Ok(n)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "injected partial write",
                ))
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn partial_paste_enable_write_retains_cleanup_and_retries() {
        let mut session = TerminalSession::headless(80, 24);
        let mut fail = PartialThenFail(Vec::new());
        assert!(session.enable_bracketed_paste_on(&mut fail).is_err());
        assert_eq!(fail.0, b"\x1b[?");
        assert!(session.bracketed_paste_enabled);
        let mut retry = Vec::new();
        session.enable_bracketed_paste_on(&mut retry).unwrap();
        assert_eq!(retry, b"\x1b[?2004h");
        let mut cleanup = Vec::new();
        session.disable_bracketed_paste_on(&mut cleanup).unwrap();
        assert_eq!(cleanup, b"\x1b[?2004l");
    }

    #[test]
    fn panic_invalidation_keeps_uncertain_paste_cleanup_when_raw_reentry_fails() {
        let _serial = crate::tty_source::queries_lock();
        let _notice = NoticeGuard(PANIC_INPUT_MODES_INVALIDATED.load(Ordering::SeqCst));
        let mut session = TerminalSession::headless(80, 24);
        session.owns_lease = true; // only exercise the reconciliation; no real terminal lease
        session.raw_mode_enabled = true;
        session.bracketed_paste_enabled = true;
        // Model a panic-hook disable that may have failed. No new raw/paste request succeeds.
        PANIC_INPUT_MODES_INVALIDATED.store(true, Ordering::SeqCst);
        session.reconcile_panic_input_modes();
        assert!(!session.raw_mode_enabled);
        assert!(
            session.bracketed_paste_enabled,
            "cleanup ownership cannot be forgotten"
        );
        let mut cleanup = Vec::new();
        session.disable_bracketed_paste_on(&mut cleanup).unwrap();
        assert_eq!(cleanup, b"\x1b[?2004l");
    }

    #[test]
    fn failed_paste_enable_flush_retains_cleanup_and_retries() {
        let mut session = TerminalSession::headless(80, 24);
        let mut fail = FailFlush(Vec::new());
        assert!(session.enable_bracketed_paste_on(&mut fail).is_err());
        assert_eq!(fail.0, b"\x1b[?2004h");
        assert!(
            session.bracketed_paste_enabled,
            "the full enable might have arrived"
        );
        let mut retry = Vec::new();
        session.enable_bracketed_paste_on(&mut retry).unwrap();
        assert_eq!(retry, b"\x1b[?2004h", "retry must request paste again");
        let mut duplicate = Vec::new();
        session.enable_bracketed_paste_on(&mut duplicate).unwrap();
        assert!(duplicate.is_empty());
        let mut cleanup = Vec::new();
        session.disable_bracketed_paste_on(&mut cleanup).unwrap();
        assert_eq!(cleanup, b"\x1b[?2004l");
    }
}

#[cfg(all(test, unix))]
mod focus_retry_tests {
    use super::*;

    // Restore only this bit even if an assertion panics. All tests in this module share the
    // query lock with the keyboard transition tests that reset REPORTING_MODES.
    struct FocusBitGuard(u8);
    impl Drop for FocusBitGuard {
        fn drop(&mut self) {
            REPORTING_MODES.fetch_and(!REPORT_FOCUS, Ordering::SeqCst);
            REPORTING_MODES.fetch_or(self.0 & REPORT_FOCUS, Ordering::SeqCst);
        }
    }

    struct FailWrite;
    impl Write for FailWrite {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "injected write failure",
            ))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct FailFlush(Vec<u8>);

    impl Write for FailFlush {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "injected flush failure",
            ))
        }
    }

    #[test]
    fn failed_focus_enable_must_retry_and_retain_cleanup_ownership() {
        let _serial = crate::tty_source::queries_lock();
        let initial = REPORTING_MODES.load(Ordering::SeqCst);
        let _restore_focus_bit = FocusBitGuard(initial);
        assert_eq!(
            initial & REPORT_FOCUS,
            0,
            "focus ownership leaked into test"
        );
        let mut session = TerminalSession::headless(80, 24);

        // A write can fail before sending a complete sequence; cleanup still owns the mode.
        assert!(session
            .set_focus_reporting_with_writer(true, &mut FailWrite)
            .is_err());
        assert!(session.focus_reporting_enabled());
        assert_ne!(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_FOCUS, 0);
        let mut cleanup = Vec::new();
        session
            .set_focus_reporting_with_writer(false, &mut cleanup)
            .unwrap();
        assert_eq!(cleanup, b"\x1b[?1004l");
        assert_eq!(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_FOCUS, 0);

        let mut failing = FailFlush(Vec::new());
        assert!(session
            .set_focus_reporting_with_writer(true, &mut failing)
            .is_err());
        assert_eq!(failing.0, b"\x1b[?1004h");
        assert!(
            session.focus_reporting_enabled(),
            "failed write still needs cleanup"
        );
        assert_ne!(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_FOCUS, 0);

        let mut retry = Vec::new();
        session
            .set_focus_reporting_with_writer(true, &mut retry)
            .unwrap();
        assert_eq!(
            retry, b"\x1b[?1004h",
            "retry must actually request reporting"
        );

        let mut duplicate = Vec::new();
        session
            .set_focus_reporting_with_writer(true, &mut duplicate)
            .unwrap();
        assert!(duplicate.is_empty(), "confirmed enable remains idempotent");

        // A failed disable may have reached the terminal; another enable must be sent.
        let mut failing_disable = FailFlush(Vec::new());
        assert!(session
            .set_focus_reporting_with_writer(false, &mut failing_disable)
            .is_err());
        assert_eq!(failing_disable.0, b"\x1b[?1004l");
        assert!(session.focus_reporting_enabled());
        assert_ne!(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_FOCUS, 0);
        let mut reenable = Vec::new();
        session
            .set_focus_reporting_with_writer(true, &mut reenable)
            .unwrap();
        assert_eq!(reenable, b"\x1b[?1004h");

        let mut disable = Vec::new();
        session
            .set_focus_reporting_with_writer(false, &mut disable)
            .unwrap();
        assert_eq!(disable, b"\x1b[?1004l");
        assert!(!session.focus_reporting_enabled());
        assert_eq!(REPORTING_MODES.load(Ordering::SeqCst) & REPORT_FOCUS, 0);
        let mut duplicate_disable = Vec::new();
        session
            .set_focus_reporting_with_writer(false, &mut duplicate_disable)
            .unwrap();
        assert!(duplicate_disable.is_empty());
    }
}

#[cfg(all(test, unix))]
mod kitty_teardown_tests {
    //! W4 (design section 8): resident kitty images are freed on teardown. The process-global
    //! resident-id registry is fed on a successful graphics commit and drained (take) by
    //! `restore` / the panic hook, so no picture outlives the session on the user's main screen.
    use super::*;
    use crate::capability::Capability;
    use crate::node::{NodeKind, PixelSource};
    use crate::raster::RgbaRaster;
    use crate::Node;

    /// The registry is one process-global; serialize the tests that read/clear it so parallel
    /// execution can't interleave two drains.
    fn lock() -> std::sync::MutexGuard<'static, ()> {
        static L: Mutex<()> = Mutex::new(());
        L.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn drain_registry() {
        let _ = take_resident_images();
    }

    fn empty_box() -> Node {
        Node::new(NodeKind::Box {
            border: None,
            border_style: Default::default(),
            background: None,
        })
    }

    fn pixel_node() -> Node {
        let (w, h) = (64u16, 48u16);
        let px = vec![[10u8, 200, 30, 255]; usize::from(w) * usize::from(h)];
        let raster = Arc::new(RgbaRaster::from_pixels(w, h, px).expect("valid raster"));
        let mut n = empty_box();
        n.pixel_source = Some(PixelSource {
            raster,
            cols: 40,
            rows: 12,
            fallback: vec![empty_box()],
            key: None,
            fit: crate::node::FitIntent::Contain,
            show_through: false,
            stage_bake: None,
        });
        n
    }

    #[test]
    fn registry_note_take_is_dedup_and_drains() {
        let _g = lock();
        drain_registry();
        note_resident_images(&[7, 3, 7]); // with a duplicate
        note_resident_images(&[3, 9]); // overlapping a prior note
        let mut ids = take_resident_images();
        ids.sort_unstable();
        assert_eq!(
            ids,
            vec![3, 7, 9],
            "the registry is the deduped union of every note"
        );
        assert!(
            take_resident_images().is_empty(),
            "take drains it: a second drain frees nothing"
        );
    }

    #[test]
    fn reconcile_retracts_our_evicted_ids_but_never_a_foreign_one() {
        let _g = lock();
        drain_registry();
        // A different producer (not us) has an image resident: it is in the process-global
        // registry but was never in any slice this session registered.
        note_resident_images(&[0xF0_0000]);
        // We register {10, 20}, then commit a frame where 10 was evicted (and freed) and 30
        // appeared. Our reconcile must retract 10, keep 20, add 30 — and leave the foreign id.
        reconcile_resident_images(&BTreeSet::new(), &[10, 20]);
        let prev: BTreeSet<u32> = [10, 20].into_iter().collect();
        reconcile_resident_images(&prev, &[20, 30]);
        let mut ids = take_resident_images();
        ids.sort_unstable();
        assert_eq!(
            ids,
            vec![20, 30, 0xF0_0000],
            "retracted our evicted 10; kept 20, added 30; never touched the foreign id"
        );
    }

    #[test]
    fn an_empty_note_never_touches_the_registry() {
        let _g = lock();
        drain_registry();
        note_resident_images(&[]);
        assert!(
            take_resident_images().is_empty(),
            "a session that drew no pixels leaves the registry empty"
        );
    }

    #[test]
    fn commit_graphics_feeds_the_registry() {
        let _g = lock();
        drain_registry();
        let mut s = TerminalSession::headless(80, 24);
        let mut caps = s.capabilities(); // true-color
        caps.kitty_graphics = Capability::Supported;
        s.set_capabilities(caps);

        let mut node = pixel_node();
        let report = s.adapt_graphics(&mut node, false);
        assert!(
            report.any_pixels(),
            "a Supported true-color headless session (empty env) routes to pixels"
        );
        assert!(
            !s.take_graphics().is_empty(),
            "the pixel frame queued graphics bytes"
        );
        s.commit_graphics();

        let ids = take_resident_images();
        assert_eq!(ids.len(), 1, "exactly the one placed image is now resident");
        drain_registry();
    }

    #[test]
    fn restore_frees_resident_images_before_leaving_alt_screen() {
        // restore mutates the process-global lease, so run it in an isolated child whose graphics
        // output is captured to a temp file we read back (mirrors the mouse-notice test).
        const CHILD: &str = "GIBSON_KITTY_TEARDOWN_CHILD";
        const OUT: &str = "GIBSON_KITTY_TEARDOWN_OUT";
        if std::env::var_os(CHILD).is_some() {
            let path = std::env::var_os(OUT).expect("child needs the output path");
            let file = std::fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .expect("open capture file");
            let mut owner = TerminalSession::headless(80, 24);
            owner.headless = false;
            owner.is_tty = true;
            owner.owns_lease = true;
            owner.alt_screen_active = true;
            owner.output_endpoint = Some(Arc::new(SessionEndpoint { file }));
            TERMINAL_LEASE.store(LEASE_OWNED, Ordering::SeqCst);
            set_owner_thread(Some(std::thread::current().id()));
            note_resident_images(&[42]);
            owner.restore().unwrap();
            assert!(
                take_resident_images().is_empty(),
                "restore drained the registry so nothing double-frees"
            );
            return;
        }

        let path =
            std::env::temp_dir().join(format!("gibson-kitty-teardown-{}.bin", std::process::id()));
        std::fs::write(&path, b"").unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "session::kitty_teardown_tests::restore_frees_resident_images_before_leaving_alt_screen",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env(OUT, &path)
            .output()
            .unwrap();
        let wire = std::fs::read(&path).unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let del = kitty_delete_all(&[42]);
        let leave = b"\x1b[?1049l"; // LeaveAlternateScreen
        let dpos = wire
            .windows(del.len())
            .position(|w| w == del)
            .expect("restore must free resident image 42");
        let lpos = wire
            .windows(leave.len())
            .position(|w| w == leave)
            .expect("restore must leave the alternate screen");
        assert!(
            dpos < lpos,
            "the image free must precede leaving the alternate screen (section 8)"
        );
    }
}
