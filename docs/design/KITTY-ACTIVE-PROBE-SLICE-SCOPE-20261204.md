# KITTY active-probe slice — scope / design (for review)

Status: **DRAFT for GOD review. No build authorized. No furnace. No outward op.**
Date: 2026-12-04
Branch context: follows the KITTY ON slice (commit `85063ddd` on `feat/kitty-graphics-live`).

## 1. Why this slice exists

The KITTY ON slice turns pixels **on by default** for terminals that advertise
themselves through the environment (kitty / Ghostty / WezTerm, via
`detect_from_env`). That covers the common case with zero I/O risk.

It does **not** cover a kitty-graphics-capable terminal that does *not* export a
recognizable env signal. For those, `kitty_graphics` stays `Unknown`, and the
route gate treats `Unknown` as `NotOptedIn` → cells. Pixels never turn on.

A complete, pure probe pipeline already exists in `src/capability/probe.rs`
(`probe_request_bytes`, `parse_kitty_graphics_reply`, `parse_xtsmgraphics`,
`parse_da1_attributes`, `ProbeEvidence`, `decide`, `TerminalCapabilities::with_probe`)
— but **nothing drives it live.** It is dead outside its unit tests. This slice
wires it live: write the query at setup, read the reply, decide, apply.

## 2. Principle (non-negotiable — same shape as the env path)

- **Capability ON, safety in the route.** The probe only ever *extends*
  detection: it resolves `Unknown` → `Supported`/`Unsupported`. It does **not**
  introduce a new opt-in flag, env var, or Cargo feature. No Norton Commander.
- A `Supported` verdict still passes through `pixel_route`, which demotes to
  cells under tmux/screen, over ssh, and below true-color. The probe cannot make
  pixels fire where the route says they shouldn't.
- A terminal that never answers → stays `Unknown` → cells. Silent, safe, no hang.

## 3. Where it lives

One synchronous, one-shot probe at interactive setup — `enter_interactive`
(`src/session.rs`), **after** raw mode is enabled and the lease's input terminal
is acquired, **before** the session returns to the caller's event loop. Gated:

- only when `is_tty && !headless && owns_lease`, and
- only when `capabilities.kitty_graphics == Unknown` after the env pass
  (skip the probe entirely when env already said `Supported` — the fast path
  stays untouched and costs nothing).

## 4. The I/O mechanism (the real work, and the real risk)

`probe_request_bytes()` writes, in order: the kitty graphics query APC, two
XTSMGRAPHICS reads, then **DA1 (`ESC [ c`) last as a sentinel**. It is
documented non-destructive (sets no mode, pushes no stack).

Key finding from `src/tty_source.rs`: crossterm's decoder already understands
**DA1** (`device_attributes_reply`) and **kitty-keyboard flags**
(`flags_reply`) as `InternalEvent`s — but it has **no event for the kitty
*graphics* APC reply** (`ESC _ G i=..;OK ESC \`). So the graphics reply cannot
be recovered by reusing the normal decoded-event path; it needs **raw bytes**.

Design: a one-shot **raw read-with-deadline** on the lease's input fd, collecting
the reply burst until the DA1 sentinel is seen or the deadline passes, then hand
the raw buffer to the existing `probe.rs` parsers → `decide(evidence, env)` →
`capabilities = capabilities.with_probe(&verdict)`.

Risks to solve at build time (called out now so review can weigh them):

- **Deadline / no-hang.** A bounded `libc::poll(2)` loop (mirror
  `tty_source::poll_timeout_ms`) with a short budget (~100–200 ms, exact value an
  open question). Timeout → leave `Unknown` → cells. Never blocks the app.
- **Must not eat user input.** The probe must run before the event reader
  consumes the fd. DA1-last bounds the reply; any bytes read *after* the sentinel
  are startup keystrokes and must be **forwarded into the input layer**
  (`tty_source`'s queue), not dropped. (Alternative: accept the narrow
  startup-race edge and drop pre-sentinel stray input — not recommended.)
- **Ordering vs `tty_source::reset()`.** `enter_interactive` already resets the
  source after acquisition; the probe slots between acquisition and the first
  app poll. Exact interleaving to be pinned in the build.
- **Multiplexer / ssh.** Under tmux the DA1 answer comes from the multiplexer;
  `decide()` already applies the multiplexer/ssh policy, and `pixel_route`
  demotes regardless. No new handling needed — just verify.

## 5. What the gate can prove headless vs what needs a live TTY

GOD requirement #1 — the line, drawn explicitly:

**Headless-provable (the automated gate can prove all of this):**
- The pure pipeline is already unit-tested (`decide`, all parsers).
- The *new* wiring: feed a **scripted reply byte-string** (a canned kitty-OK +
  XTSMGRAPHICS + DA1) through the raw-capture-and-parse path and assert the
  verdict and the resulting `capabilities.kitty_graphics`. A PTY-backed harness
  (same family as the existing renderer PTY tests) scripts the "terminal" side.
- Timeout path: no reply within the deadline → `Unknown` preserved.
- No-eat-input: bytes after the DA1 sentinel are delivered as normal input.
- The gate (skip-when-env-Supported) and the demotion invariants.

**Live-TTY-only (cannot be proven headless):**
- That a *real*, non-advertising, kitty-capable terminal actually answers the
  query APC as expected, and that LibGibson then detects + enables pixels and
  draws a real picture end-to-end on that terminal.
- A scripted PTY reply proves the *parsing/wiring*; it cannot prove a real
  terminal's actual on-wire behavior. That is a genuinely different claim.

## 6. Live-TTY proof = named Leah touchpoint

GOD requirement #2. The end-to-end proof is **not self-certifiable**. Per Leah's
testing pattern (real-terminal launch + screenshots, local only, she authorizes),
this slice has a named checkpoint:

> **Checkpoint LIVE-PROBE-PROOF:** on a real kitty-capable terminal that does not
> self-advertise via env, launch, confirm the probe flips `kitty_graphics` to
> `Supported`, and capture a screenshot of real pixels rendering (and a
> screenshot on a non-kitty terminal showing clean cell fallback, no stray APC).

GOD routes this to Leah when we reach it. The automated gate does **not** claim
this; it stops at the headless line in §5.

## 7. Test plan (summary)

- Unit (headless): scripted-reply → verdict for Supported / Unsupported / Unknown;
  timeout → Unknown; post-sentinel bytes forwarded; env-Supported skips the probe.
- PTY integration: the raw-capture-and-parse path end to end against a scripted
  terminal side; no-eat-input under a typed-key-before-DA1 script.
- Regression: `enter_interactive` unchanged for non-tty/headless; no new bytes on
  the wire when the probe is skipped (env already Supported) or when not a tty.
- Live (Leah): Checkpoint LIVE-PROBE-PROOF above.

## 8. Open questions for review

1. Deadline budget (100 ms? 200 ms?) — trades startup latency vs slow terminals.
2. Forward-post-sentinel-input (recommended) vs accept the startup-race edge.
3. Probe synchronously in `enter_interactive` (recommended, simplest) vs lazily.
4. Does the crate already have a PTY harness these tests can reuse, or does this
   slice need one? (Investigate before build.)

## 9. Explicitly NOT in this slice

- No change to the env ON path (shipped, green).
- No new flag / env var / Cargo feature of any kind.
- No push / PR / pin move / Minerva flow (GOD-driven, Leah-gated, separate).
