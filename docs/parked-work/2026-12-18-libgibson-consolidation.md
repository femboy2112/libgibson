# LibGibson parked-work index — 2026-12-18

Final consolidation round before the working sessions are cleared. Records local-only
branches that held unused / experimental work, so it can be picked up later. No work was
merged to `main`, no tags were moved or created, nothing was force-pushed, no secrets were
committed. Release state at time of writing: **v1.0.0 "cron SIG0 0"** is the latest release
(tag `v1.0.0` + `bindings/go/v1.0.0` → `3e39b6a`), `origin/main` = `21d84b2`.

## A. Pushed this round (new origin branches — hygiene-clean)

Each existed only locally; pushed non-force under its own name. "+N" = commits ahead of `main`.

| branch | head | date | what it is | why parked |
|---|---|---|---|---|
| feat/v0.5-cinematic-f1-resonance-orbit | 98d7740 | 2026-10-09 | v0.5 "F1 Resonance→Orbit" cinematic example slice | v0.5 line frozen |
| panorama-grammar | 779cb3e | 2026-10-20 | panorama experience-grammar experiment | wip, pre-prune preserve |
| research/c137-kernel-hearing-falsifiers | 18d5ee9 | 2026-10-11 | C137 hearing / source-projection falsifier tests | music research, frozen |
| research/v0.6-wire-consumer-adequacy-2026-10-29 | 9f1e796 | 2026-11-06 | WIRE_CONSUMER_ADEQUACY research note | wip preserve |
| research/xxix-cursor-controls | d27bb0b | 2026-11-10 | cursor recovery through a bound writer | xxix terminal-contract research |
| research/xxix-effects-acid-controls | 536cf92 | 2026-11-10 | effects/cinematic tests on one bound target | xxix research |
| research/xxix-output-compat | 43bfa6d | 2026-11-10 | structured output through bound targets | xxix research |
| research/xxix-vt-migration | 2e22d92 | 2026-11-10 | whole-renderer VT oracles on bound target | xxix research |
| verify/c137-fusion-gates | c2c9c2a | 2026-11-06 | C137 fusion_gates R1–R9 harness draft | music research, frozen |
| worktree-agent-a33494c76d5f23cbb | db22f75 | 2026-10-20 | blades experience-grammar experiment | wip, pre-prune preserve |
| worktree-agent-affa7213811351061 | bdb280e | 2026-10-06 | weather_satellite cinematic example (authoring-kit only) | experimental example |
| worktree-orbital | ca7ac95 | 2026-10-20 | orbital experience-grammar experiment | wip, pre-prune preserve |

## B. NOT pushed — preserved as owner-local git bundles (personal paths in notes)

These 5 C137-kernel branches carry absolute personal worktree paths inside
`research/c137_kernel/*.md|*.txt|*.json` (research notes, receipts, measurement dumps).
Because this repo is public, they were preserved as verified thin git bundles in an
owner-local archive (directory `libgibson-parked-bundles/`, path recorded in the owner's
session report + libgibson memory) instead of being pushed. To publish later: scrub the
paths from those files (or drop the receipts), then push the scrubbed branch.

| branch | head | what it is |
|---|---|---|
| feat/c137-kernel-audition | 9495e93 | C137 conversation controls + audition receipts |
| research/c137-kernel-authority | 2e6c56f | source-authority falsifiers + kernel dependency seam |
| research/c137-kernel-bass-audit | c39ab70 | causal-conversation PCM measurement + custody |
| research/c137-kernel-hostile | 43d71d1 | C137 commit / source-admission boundary falsifiers |
| research/c137-keyboard-capacity | 06a70fe | C137 keyboard-capacity test draft |

## C. Co-tenant unpushed branches — FLAGGED, not touched

These belong to the Codex co-tenant session (never pushed/rebased/altered by this session).
They were local-only at consolidation time and should be preserved by the Codex session or
the owner before clearing:

| branch | head | +vs main |
|---|---|---|
| codex/persona-kitty-consumer | bd646de | +1 (checked out in an owner-local co-tenant worktree) |
| codex/rc17-composed-backdrop-red | 7aff3ee | +122 |

## D. Already on origin (no action needed)

The experimental 3D / figure line is already backed up on origin, e.g.
`integration/kitty-figure-compat-20261205` (+109), `feat/m5b-vis3d`,
`feat/m5b-figure-mechanics`, `feat/raster3d-textured-quad`, `feat/m5c-{assets,deform,integrate,perform,plan,preview}`,
and the load-bearing Minerva RC17 pin `support/minerva-rc17-fmt-20261210` (`bd88664`,
also tag `pin/minerva-rc17-bd88664`).
