//! Terminal capability probe: pure parsers and the pure decision table (v0.9.0 design).
//!
//! The design is in `docs/design/v0.9-capability-probe.md`; the tests are in
//! `tests/capability_probe.rs`.
//! Nothing in this module writes to a terminal or reads from one: the request is a byte string,
//! the replies are byte strings, and the verdict is a pure function of both plus the environment.

use super::Capability;
use super::TerminalCapabilities;

/// A parsed kitty graphics reply: `ESC _ G <keys> ; <message> ESC \`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct KittyReply {
    /// The `i=` key echoed by the terminal, if present.
    pub id: Option<u32>,
    /// The message was exactly `OK`.
    pub ok: bool,
    /// The text after the first `;`, for example `OK` or `ENOENT:no such image`.
    pub message: String,
}

/// The `Ps` status of an XTSMGRAPHICS reply (xterm ctlseqs: 0 success, 1 error in `Pi`,
/// 2 error in `Pa`, 3 failure).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum XtsmStatus {
    Success,
    ErrorInItem,
    ErrorInAction,
    Failure,
    /// Any other status number; never treated as success.
    Other(u16),
}

/// A parsed XTSMGRAPHICS reply: `CSI ? Pi ; Ps ; Pv... S`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct XtsmReply {
    /// `Pi`: 1 = colour registers, 2 = sixel geometry, 3 = ReGIS geometry.
    pub item: u16,
    pub status: XtsmStatus,
    /// `Pv...`: one number for item 1, width then height for item 2.
    pub values: Vec<u32>,
}

impl XtsmReply {
    /// `Ps` was 0.
    pub fn is_success(&self) -> bool {
        matches!(self.status, XtsmStatus::Success)
    }
}

/// The replies that arrived within the probe's response window, as parsed values. Each field is
/// `None` when that reply did not arrive. `da1` is no longer solicited by the probe (see
/// [`probe_request_bytes`]); [`scan_probe_replies`] never fills it, so it stays `None` from the
/// scanner and only [`decide`]'s pure callers may set it directly. The kitty `a=q` reply is the
/// positive signal; a terminal that never answers resolves at the driver's deadline.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProbeEvidence {
    pub da1: Option<Vec<u16>>,
    pub kitty: Option<KittyReply>,
    pub xtsm_geometry: Option<XtsmReply>,
    pub xtsm_colors: Option<XtsmReply>,
    pub forced: UserForced,
}

/// The application's explicit overrides (`USER_FORCED`). `Some(b)` replaces the verdict and
/// beats the multiplexer and ssh policy; `None` leaves the probe in charge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct UserForced {
    pub kitty_graphics: Option<bool>,
    pub sixel: Option<bool>,
}

/// Why a verdict is what it is. Each verdict carries exactly one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProbeReason {
    /// No evidence was applied.
    NoEvidence,
    /// The terminal answered the query affirmatively.
    Replied,
    /// The terminal answered the query with an error.
    ErrorReply,
    /// DA1 arrived and the terminal had not answered the query before it.
    NoReplyBeforeDa1,
    /// The DA1 sentinel never arrived before the deadline.
    TimedOut,
    /// DA1 attribute 4 is the only evidence for sixel.
    Da1Only,
    /// XTSMGRAPHICS and DA1 disagree, or the geometry is not positive.
    Conflict,
    /// XTSMGRAPHICS answered with a non-success status.
    XtsmError,
    /// Under tmux or screen the replies come from the multiplexer.
    Multiplexer,
    /// Under ssh the pixel path is off unless forced.
    Remote,
    /// The application forced the value.
    UserForced,
    /// A passive environment signal named the terminal.
    PassiveEnv,
}

/// A tri-state capability and the reason for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct CapabilityVerdict {
    pub state: Capability,
    pub reason: ProbeReason,
}

/// The block-glyph tier the terminal draws itself, lowest to highest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum GlyphTier {
    /// Half blocks, Braille and what every font has. Also the answer for an unrecognised terminal.
    Basic,
    /// 2x3 sextants (U+1FB00..U+1FB3B) drawn by the terminal itself.
    Sextant,
    /// 2x4 octants (U+1CD00..U+1CDE5) drawn by the terminal itself.
    Octant,
}

/// The result of [`decide`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProbeVerdict {
    pub sixel: CapabilityVerdict,
    pub kitty_graphics: CapabilityVerdict,
    pub glyph_tier: GlyphTier,
    pub glyph_reason: ProbeReason,
}

/// Parses one decimal parameter: non-empty, ASCII digits only, and it must fit `T`.
fn parse_num<T: std::str::FromStr>(part: &[u8]) -> Option<T> {
    if part.is_empty() || !part.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(part).ok()?.parse().ok()
}

/// Parses a complete DA1 reply `ESC [ ? Ps ; Ps ... c` into its attribute numbers.
///
/// A trailing empty parameter (`ESC [ ? 62 ; c`) is ignored; an empty one in the middle, a
/// non-digit, a number above `u16::MAX`, no attributes at all, or anything that is not a `?`
/// primary reply (a `>` secondary reply, say) is `None`.
pub fn parse_da1_attributes(bytes: &[u8]) -> Option<Vec<u16>> {
    let body = bytes.strip_prefix(b"\x1b[?")?.strip_suffix(b"c")?;
    let mut parts: Vec<&[u8]> = body.split(|b| *b == b';').collect();
    if parts.last().is_some_and(|p| p.is_empty()) {
        parts.pop();
    }
    if parts.is_empty() {
        return None;
    }
    parts.into_iter().map(parse_num::<u16>).collect()
}

/// Parses a complete XTSMGRAPHICS reply `ESC [ ? Pi ; Ps ; Pv... S`.
/// An error status may omit the value fields.
pub fn parse_xtsmgraphics(bytes: &[u8]) -> Option<XtsmReply> {
    let body = bytes.strip_prefix(b"\x1b[?")?.strip_suffix(b"S")?;
    let parts: Vec<&[u8]> = body.split(|b| *b == b';').collect();
    if parts.len() < 2 {
        return None;
    }
    let item: u16 = parse_num(parts[0])?;
    let ps: u16 = parse_num(parts[1])?;
    if ps == 0 && parts.len() == 2 {
        return None;
    }
    let status = match ps {
        0 => XtsmStatus::Success,
        1 => XtsmStatus::ErrorInItem,
        2 => XtsmStatus::ErrorInAction,
        3 => XtsmStatus::Failure,
        n => XtsmStatus::Other(n),
    };
    let values = parts[2..]
        .iter()
        .map(|p| parse_num::<u32>(p))
        .collect::<Option<Vec<u32>>>()?;
    Some(XtsmReply {
        item,
        status,
        values,
    })
}

/// Parses a complete kitty graphics reply `ESC _ G <keys> ; <message> ESC \`. The string
/// terminator is required.
pub fn parse_kitty_graphics_reply(bytes: &[u8]) -> Option<KittyReply> {
    let body = bytes.strip_prefix(b"\x1b_G")?.strip_suffix(b"\x1b\\")?;
    let semi = body.iter().position(|b| *b == b';')?;
    let (keys, rest) = body.split_at(semi);
    let message = String::from_utf8(rest[1..].to_vec()).ok()?;
    let mut id = None;
    for key in keys.split(|b| *b == b',') {
        if let Some(value) = key.strip_prefix(b"i=") {
            id = parse_num::<u32>(value);
        }
    }
    Some(KittyReply {
        id,
        ok: message == "OK",
        message,
    })
}

/// The bytes the probe writes, in order: the kitty graphics query, then the XTSMGRAPHICS reads.
/// Non-destructive: no mode is set and no stack is pushed.
///
/// No DA1 (`ESC [ c`) sentinel is appended, deliberately: key-release reporting (and any other
/// capability handshake) also terminates in DA1, and a shared DA1 made the probe's reply-fold
/// consume a *foreign* DA1 reply when the two overlapped (it widened a reply-ordering dependency
/// the old blocking read never had). The kitty `a=q` reply is the sole positive signal — it is
/// kitty-specific, so a non-kitty terminal never produces a false `ESC _ G i=31;OK`; a terminal
/// that does not answer `a=q` is resolved by the fold's deadline, not by a sentinel. The fold must
/// therefore keep its full response window (a slow/SSH kitty may answer `a=q` late).
pub fn probe_request_bytes() -> &'static [u8] {
    b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[?2;1;0S\x1b[?1;1;0S"
}

/// The result of scanning a raw reply burst (see [`scan_probe_replies`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProbeScan {
    /// The graphics replies parsed out of the burst (kitty APC / XTSMGRAPHICS). The driver
    /// finalises on a positive kitty `a=q` reply or on its deadline, not on any sentinel here.
    pub evidence: ProbeEvidence,
    /// Terminal input to forward to the input layer, never drop: every byte that is not part of
    /// one of the two recognised graphics replies (XTSMGRAPHICS / kitty graphics APC), in order. A
    /// keystroke typed during the probe — including a key whose escape sequence is itself a
    /// complete CSI, like an arrow key — lands here, as does a DA1 reply (the probe no longer owns
    /// DA1, so a DA1 belongs to another handshake and must be forwarded) and any other query's
    /// stray control reply; crossterm's decoder drops stray control replies silently, so
    /// forwarding is always safe and nothing the user typed is eaten.
    pub input: Vec<u8>,
    /// Bytes of an incomplete reply framing sitting at the very tail: the driver reads more, or at
    /// its deadline forwards these as input too (so a keystroke whose escape sequence was only
    /// half-read is not eaten).
    pub incomplete_tail: Vec<u8>,
}

/// The end index (exclusive) of one escape sequence beginning at `raw[start]` (`raw[start]` is
/// `ESC`), or `None` if the sequence is not complete in `raw`. Recognises the two framings the
/// probe can receive:
///
/// * CSI `ESC [ ... <final>` — ends at the first final byte in `0x40..=0x7e` (DA1's `c`,
///   XTSMGRAPHICS's `S`);
/// * APC `ESC _ ... ESC \` — ends at the `ST` (`ESC \`).
///
/// Any other `ESC`-introduced byte is not a reply framing: the caller skips the lone `ESC`.
fn sequence_end(raw: &[u8], start: usize) -> Option<usize> {
    match raw.get(start + 1)? {
        b'[' => {
            // CSI: parameter and intermediate bytes, then a final byte.
            let mut i = start + 2;
            while i < raw.len() {
                if (0x40..=0x7e).contains(&raw[i]) {
                    return Some(i + 1);
                }
                i += 1;
            }
            None
        }
        b'_' => {
            // APC: scan for the ST (`ESC \`).
            let mut i = start + 2;
            while i + 1 < raw.len() {
                if raw[i] == 0x1b && raw[i + 1] == b'\\' {
                    return Some(i + 2);
                }
                i += 1;
            }
            None
        }
        _ => None,
    }
}

/// Splits a raw reply burst into [`ProbeEvidence`] (the graphics replies) and input to forward.
///
/// Pure: no I/O. The live driver reads the terminal into a buffer and calls this after every
/// read, then decides whether to finalise — on a positive kitty `a=q` reply, or on its deadline.
/// There is no sentinel: the probe no longer solicits DA1, so a DA1 reply in the burst belongs to
/// another handshake and is forwarded as input, never consumed. The XTSMGRAPHICS replies are filed
/// by their item number (2 = geometry, 1 = colour registers), so their on-wire order does not
/// matter. Bytes that are not one of the two graphics reply framings (a DA1 reply, stray output,
/// or a keystroke typed mid-burst) are forwarded rather than consumed. A reply framing that is not
/// yet complete in `raw` stops the scan with its bytes held in `incomplete_tail`, so the caller
/// keeps reading (and flushes them as input at its deadline).
pub fn scan_probe_replies(raw: &[u8]) -> ProbeScan {
    let mut scan = ProbeScan::default();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] != 0x1b {
            scan.input.push(raw[i]);
            i += 1;
            continue;
        }
        let Some(end) = sequence_end(raw, i) else {
            // `ESC [` / `ESC _` with the framing not yet complete: hold the tail for more bytes.
            // Any other lone `ESC` is not a reply framing (the Esc key, say): forward it.
            if matches!(raw.get(i + 1), Some(b'[') | Some(b'_')) {
                scan.incomplete_tail.extend_from_slice(&raw[i..]);
                return scan;
            }
            scan.input.push(raw[i]);
            i += 1;
            continue;
        };
        let seq = &raw[i..end];
        if let Some(xtsm) = parse_xtsmgraphics(seq) {
            match xtsm.item {
                2 => scan.evidence.xtsm_geometry = Some(xtsm),
                1 => scan.evidence.xtsm_colors = Some(xtsm),
                _ => {}
            }
        } else if let Some(kitty) = parse_kitty_graphics_reply(seq) {
            scan.evidence.kitty = Some(kitty);
        } else {
            // A complete sequence that is not one of our two graphics replies: a DA1 reply (the
            // probe no longer solicits DA1, so any DA1 here belongs to another handshake — e.g.
            // key-release reporting — and must reach it), a keystroke whose escape sequence is
            // itself a complete CSI (an arrow or function key), or another query's stray control
            // reply. Forward it — crossterm delivers real keys and silently drops stray control
            // replies — so neither a foreign DA1 nor a key typed during the probe is ever eaten.
            scan.input.extend_from_slice(seq);
        }
        i = end;
    }
    scan
}

fn verdict(state: Capability, reason: ProbeReason) -> CapabilityVerdict {
    CapabilityVerdict { state, reason }
}

fn forced_verdict(forced: bool) -> CapabilityVerdict {
    let state = if forced {
        Capability::Supported
    } else {
        Capability::Unsupported
    };
    verdict(state, ProbeReason::UserForced)
}

/// Why the pixel path is off regardless of evidence (multiplexer first, then ssh), if it is.
fn pixel_policy(multiplexer: bool, remote: bool) -> Option<CapabilityVerdict> {
    if multiplexer {
        Some(verdict(Capability::Unsupported, ProbeReason::Multiplexer))
    } else if remote {
        Some(verdict(Capability::Unsupported, ProbeReason::Remote))
    } else {
        None
    }
}

fn decide_kitty(evidence: &ProbeEvidence) -> CapabilityVerdict {
    match (&evidence.kitty, &evidence.da1) {
        (Some(reply), _) if reply.ok => verdict(Capability::Supported, ProbeReason::Replied),
        (Some(_), _) => verdict(Capability::Unsupported, ProbeReason::ErrorReply),
        (None, Some(_)) => verdict(Capability::Unsupported, ProbeReason::NoReplyBeforeDa1),
        (None, None) => verdict(Capability::Unknown, ProbeReason::TimedOut),
    }
}

fn decide_sixel(evidence: &ProbeEvidence) -> CapabilityVerdict {
    let Some(da1) = &evidence.da1 else {
        return verdict(Capability::Unknown, ProbeReason::TimedOut);
    };
    let has_sixel = da1.contains(&4);
    match &evidence.xtsm_geometry {
        Some(g) if g.is_success() => {
            let positive = g.values.len() >= 2 && g.values[0] > 0 && g.values[1] > 0;
            if has_sixel && positive {
                verdict(Capability::Supported, ProbeReason::Replied)
            } else {
                verdict(Capability::Unknown, ProbeReason::Conflict)
            }
        }
        Some(_) => verdict(Capability::Unsupported, ProbeReason::XtsmError),
        None if has_sixel => verdict(Capability::Unknown, ProbeReason::Da1Only),
        None => verdict(Capability::Unsupported, ProbeReason::NoReplyBeforeDa1),
    }
}

/// The decision table: evidence and environment in, verdict out. Pure; no I/O.
pub fn decide(evidence: &ProbeEvidence, env: impl Fn(&str) -> Option<String>) -> ProbeVerdict {
    let is_set = |name: &str| env(name).is_some_and(|v| !v.is_empty());
    let multiplexer = is_set("TMUX") || is_set("STY");
    let remote = is_set("SSH_CONNECTION") || is_set("SSH_TTY");
    let policy = pixel_policy(multiplexer, remote);

    let kitty_graphics = match (evidence.forced.kitty_graphics, policy) {
        (Some(forced), _) => forced_verdict(forced),
        (None, Some(off)) => off,
        (None, None) => decide_kitty(evidence),
    };
    let sixel = match (evidence.forced.sixel, policy) {
        (Some(forced), _) => forced_verdict(forced),
        (None, Some(off)) => off,
        (None, None) => decide_sixel(evidence),
    };

    let (glyph_tier, glyph_reason) = if multiplexer {
        (GlyphTier::Basic, ProbeReason::Multiplexer)
    } else if is_set("KITTY_WINDOW_ID") || env("TERM").as_deref() == Some("xterm-kitty") {
        (GlyphTier::Octant, ProbeReason::PassiveEnv)
    } else {
        match env("VTE_VERSION").and_then(|v| v.parse::<u32>().ok()) {
            Some(v) if v >= 7700 => (GlyphTier::Octant, ProbeReason::PassiveEnv),
            Some(v) if v >= 7600 => (GlyphTier::Sextant, ProbeReason::PassiveEnv),
            _ => (GlyphTier::Basic, ProbeReason::NoEvidence),
        }
    };

    ProbeVerdict {
        sixel,
        kitty_graphics,
        glyph_tier,
        glyph_reason,
    }
}

impl TerminalCapabilities {
    /// Applies a verdict: `Supported` and `Unsupported` replace the field, `Unknown` keeps what
    /// was there.
    pub fn with_probe(mut self, verdict: &ProbeVerdict) -> Self {
        if verdict.sixel.state != Capability::Unknown {
            self.sixel = verdict.sixel.state;
        }
        if verdict.kitty_graphics.state != Capability::Unknown {
            self.kitty_graphics = verdict.kitty_graphics.state;
        }
        self
    }
}
