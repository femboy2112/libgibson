# Wire-consumer adequacy — Phase 7 verdict memo (#142 / #144)

**Question (issue #142/#144):** does the *shipped* `gibson::wire` + Python interface make a
genuinely independent external scientific instrument practical, or is a minimal primitive
missing first?

**Status:** analysis only. No consumer built yet, no wire code changed. Every load-bearing
claim below is cited to `src/` at a line I read directly (not relayed), against `main`
`2ffdd92` in worktree `.v06-wire-consumer`.

---

## TL;DR verdict

**Adequate — for a single-source consumer, which is the common case.** A presenter that
decodes one producer's field stream, renders it, and returns ordered edits can be built
*today* from the public surface with no new library API, and the three stores it composes
(`FieldInbox`, `SnapshotBridge<WireCommand>`, `CommandLedger`) are **structurally
non-interfering**: frames and commands live in separate objects, so neither can silently
corrupt the other. That non-interference is a feature, not an accident, and it is the main
reason the answer is "yes."

**The gaps are all at the margins** — multi-source, out-of-order delivery, or a buggy/hostile
producer — and they are *boundary-honesty* gaps (the library trusts a contract it does not
re-check), **not silent-corruption gaps** in the single-source core. None of them makes a
well-behaved instrument wrong.

**One minimal primitive is genuinely justified** (an actual demonstrated defect, not an
elegant idea): a thin presenter-side **command-channel façade** that couples the bridge and
the ledger so they cannot desync, because *the shipped canary already contains the desync
footgun*. Everything else is a documentation line or an explicitly-scoped boundary. Adding
public API is the maintainer's call; this memo recommends, it does not implement.

---

## The five nags, resolved with evidence

### Nag 1 — no shipped code has ever put a decoded field's rendered surface on screen
**Verified.** `FieldView::render` → `FieldFrame.surface` is built in exactly three places:
`src/field_view.rs` unit tests, `tests/field_view_observation.rs`, and
`examples/instrument_workbench/workbench.rs:781` (`render_field`). The workbench **discards**
that surface for display and paints a hand-rolled ASCII ramp instead
(`heatmap_lines`, workbench.rs:1120); the canary (`smartchem_canary.rs:162`) builds the frame
only for its receipt and throws the surface away. A grep for `Node::raster(...)` across all
examples finds dozens of call sites — every one rasters a *canvas*, *plot*, or *intro*
surface; **none** rasters a `FieldFrame.surface`. `scope_editor` rasters a `plot::plot`
surface, not a field.

**Verdict:** not a defect — a *coverage hole*. The `FieldFrame.surface → Node::raster →
Context` path is sound by construction (it is an ordinary `Surface`) but **unexercised**. A
real field consumer would be its first exercise; that first run is the risk to retire, and it
belongs in the build phase as a headless render assertion.
**Severity:** low (correctness), high (it is the single most valuable thing to actually build).

### Nag 2 — the command ledger has no source binding (the sharpest finding)
**Verified.** `CommandLedger::apply_ack(&mut self, ack: WireAck)` (wire.rs:1372) resolves a
command by matching `ack.command_id` against its live map **and nothing else** — there is no
source parameter, and `WireAck` (wire.rs:207) carries only `{command_id, status}`. The
decoded ack *frame* has a header `source` (wire.rs:249), but the presenter discards it when it
calls `ledger.apply_ack(ack)` (exactly as the canary does, smartchem_canary.rs:99).
`command_id` is **presenter-global**, minted monotonically per presenter session and enforced
strictly increasing by `note_issued` (wire.rs:1323-1331) — it is *not* per-source.

**Consequence:** for a **single-source** consumer this is correct and complete — there is only
one producer, so an ack for command *N* can only be producer *N*'s answer. For a
**multi-source** consumer it is a hazard: the presenter sends command 5 to producer A;
producer B returns an ack for `command_id=5`; the ledger binds it and resolves command 5 as if
A answered, because it cannot tell which source sent the ack. The app must guard this itself
(check `frame.source` against the source the command was addressed to before calling
`apply_ack`), and **no library type couples "which source was this command for" with "which
source returned this ack."**

**Verdict:** adequate for single-source; a real composition gap for multi-source.
**Severity:** medium — only bites a multi-producer instrument, but there it is a silent
mis-binding. This is the strongest half of the case for the façade primitive (below).

### Nag 2b — bridge and ledger can desync, and the shipped canary shows how
**Verified.** `SnapshotBridge<WireCommand>` and `CommandLedger` are two independent objects
with no coupling. The canary keeps them "in lockstep" by hand and **discards the ledger's
Result**: `if outbound.issue(cmd).is_accepted() { let _ = ledger.note_issued(id); if
outbound.next_command().is_some() { let _ = ledger.note_delivered(id); } }`
(smartchem_canary.rs:132-138). The bridge's pending cap defaults to **1024**
(`Capacity::DEFAULT_MAX_PENDING_COMMANDS`, snapshot.rs:105); the ledger's outstanding cap
defaults to **256** (`LedgerCapacity`, via wire.rs). So the bridge can accept a command the
ledger then refuses (`OutstandingCapReached`, or `NonMonotonicId` on an app id-reuse bug) —
and with `let _ =` swallowing that refusal, the command is **queued and delivered but
untracked**: when its ack returns, `apply_ack` answers `UnknownCommand` and the edit's fate is
unaccounted for, violating the very L4/L7 conservation the ledger exists to guarantee.

**Verdict:** a **demonstrated defect in a shipped consumer** — exactly the "require a consumer
or a demonstrated defect" bar the architectural constitution sets for adding surface.
**Severity:** medium, and it is the load-bearing justification for the primitive.

### Nag 3 — retire is chronologically ungated
**Verified.** `FieldInbox::retire(&mut self, source: u64) -> bool` (wire.rs:1013) takes **no
cursor** — it unconditionally removes the source. And `admit` for an unknown source (the
post-retire state) inserts with **any** cursor (the `else` branch, wire.rs:990-993; the
monotonicity check at wire.rs:973 only runs for a source already present). So on a reordered
transport: (a) a stale or replayed RETIRE kills a live source, and (b) a stale pre-retire FIELD
arriving *after* the retire is treated as a brand-new source and resurrects it with any cursor.

**Verdict:** this is "retire means forget," and it is **correct for the shipped transport** —
the documented boundary (WIRE_PROTOCOL.md:159-164) is an *in-order, in-process* byte stream,
where a RETIRE never arrives before the frames it follows. It is a hazard only for an
out-of-order transport (UDP, reordering relay), which the protocol does not claim to support.
**Severity:** low — within the stated boundary it cannot happen. Fix is a one-line doc note
("RETIRE and admit assume per-source ordering"), or a `retire_at(source, cursor)` if an
out-of-order transport is ever targeted. Documentation, not code, today.

### Nag 4 — "re-offer a refused command" needs a fresh id, and nothing says so
**Verified.** `note_issued` refuses any `command_id <= last_issued` and leaves `last_issued`
unchanged on refusal (wire.rs:1323-1331). The protocol says a refused command "is explicit
backpressure the producer re-offers" (WIRE_PROTOCOL.md:164). Re-offering with the **same** id
therefore hits `NonMonotonicId`; a re-offer must mint a **fresh, higher** id. That is the
correct and only working pattern, but it is **undocumented and untested**.

**Verdict:** a documentation + test gap, not a code bug. The right behavior already works.
**Severity:** low.

### Nag 5 — equal-cursor duplicate with a different payload is silently dropped
**Verified.** `admit` stores iff `cursor > *stored_cursor`; anything not strictly greater is
`Stale` (wire.rs:973-984). So a producer that reuses a cursor for two *different* fields has
the second counted as stale and dropped. For a well-behaved producer (strictly monotonic
cursor — the contract) this never happens.
**Verdict:** correct latest-wins policy; a buggy producer loses data as *counted* staleness,
never silent corruption. **Severity:** low. Worth one hostile test to pin the behavior.

---

## The "first minimal missing primitive" (recommendation, not a decision)

If the maintainer wants to close Nag 2 and Nag 2b at the library level rather than in every
consumer, the smallest honest primitive is a **presenter-side command-channel façade** — a
thin type that *owns* a `SnapshotBridge<WireCommand>` + a `CommandLedger` together and exposes:

- `issue_tracked(command) -> Result<Admission, …>` — one call that does `bridge.issue` and
  `ledger.note_issued` atomically, so they **cannot** desync (closes Nag 2b; the demonstrated
  canary footgun disappears).
- `deliver_next() -> Option<WireCommand>` — `bridge.next_command` + `ledger.note_delivered`
  together.
- `resolve(source, ack)` — `apply_ack` **with** the frame's source, rejecting an ack whose
  source is not the one the command was addressed to (closes Nag 2 for multi-source).

This is ~1 small type, no new wire format, no behavior change to existing code (it composes
existing public methods), and it is justified by a demonstrated defect in a shipped example —
it clears the architectural bar ("a consumer, demonstrated defect, or measurable
simplification"). **It should not be built without maintainer authorization**, because it adds
public API to a pre-release crate. The honest alternative is to keep composition the app's job
and document the two hazards loudly in `WIRE_PROTOCOL.md`.

**My recommendation:** build the single-source consumer first (it needs none of this and
proves the path), let it *demonstrate* the composition in app code, then decide on the façade
with that evidence in hand. Don't add the primitive speculatively.

---

## Hostile-coverage map (for whenever the battery is built)

Already well-tested (do **not** re-test): bad magic / version / oversized length / buffer
overflow (fatal-poisoning); unknown msg type / field-too-large / length-vs-dimension mismatch /
degenerate geometry (cell_w=0, cell_h=NaN) / bad flags / bad mask byte / bad ack status
(recoverable-skip); non-finite bit-exact round-trip; mask round-trip; epoch-restart-beats-stale;
source-cap refusal without eviction; command queue saturation; the full ledger ack lifecycle
(unknown / before-delivery / non-terminal / double-delivery / post-resolution duplicate /
id-reuse-across-resolution); the retention envelope (5000-frame sustained + a negative control).

Genuinely **missing** (the real battery, ~9): equal-cursor duplicate with a differing payload
at `FieldInbox` (Nag 5); all-NaN field under `RangePolicy::Auto` (the `resolved_range=None`
branch, field_view.rs:397 — untested); mask-vs-NaN precedence on the same cell + an all-masked
field; RETIRE with a non-empty payload (`LengthMismatch`, wire.rs) + a lying-small
`payload_len` (the `payload_len_override` test helper exists but is unused); stale/replayed
RETIRE and post-retire straggler (Nag 3); the bridge-vs-ledger count mismatch (Nag 2b);
cross-source ack binding (Nag 2); re-offer-needs-fresh-id (Nag 4); a wire-level slow consumer
asserting an accepted edit still shows up in a later field despite frame coalescing.

Plus one **cross-language conformance** gap: the repo-only `bindings/python/wire.py` decoder is
laxer than Rust — it accepts `cols=0` and non-finite geometry (`origin=inf`, `cell=NaN`) that
Rust rejects as `BadExtent`. Not shipped in the wheel (`py-modules = ["gibson"]`), so tightening
it to match the documented protocol + Rust is a safe conformance fix, not a default change.

---

## The shortest practical consumer path (the positive deliverable)

For a single-source field consumer, end to end, public API only:

1. `FrameDecoder::new()`, then `push(bytes)` and loop `next_message()`.
2. `WireBody::Field(f)` → `inbox.admit(msg.source, msg.cursor, f)`; `Retire` → `inbox.retire`;
   `Ack` → `ledger.apply_ack`. Bail on `e.is_fatal()`.
3. `inbox.latest(src)` → `FieldView::new(f.extent, &f.data, f.mask.as_deref())`.
4. `view.render(&WorldView::new(rect).with_pixels_per_cell(1,1), rect, Colormap::…,
   RangePolicy::Auto)` → `FieldFrame { surface, report }`. Probe with `view.probe_cell(view,
   col, row)` for the pointer path or `view.probe(world)` for a cursor.
5. `Node::raster(frame.surface)` above a HUD, `ctx.set_root(node)`, `ctx.run_once(…)`.

Return channel (edits): mint a fresh monotonic `command_id`, `bridge.issue(WireCommand{…})`,
on `Accepted` call `ledger.note_issued(id)` **and check the Result**, then on
`bridge.next_command()` call `ledger.note_delivered(id)`. On an ack frame,
`ledger.apply_ack(ack)` — guarding `frame.source` if more than one producer exists.

---

## Decision points for the maintainer

1. **Scope of the build phase** — single-source consumer + the ~9 missing hostile tests + the
   render-on-screen proof? (My recommendation.)
2. **The façade primitive** — authorize building the thin command-channel type (closes Nag 2 +
   2b at the library level), or keep composition app-side and just document the two hazards?
3. **`wire.py` tightening** — fix the repo-only Python decoder to reject invalid geometry
   (red-first conformance), or only document the Rust/Python divergence?
