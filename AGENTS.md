# AGENTS.md — LibGibson working agreement for automated agents

This repository is worked by multiple automated sessions sharing one small-RAM machine.
These rules keep the workshop clean and the disk from filling. They are binding on all
Claude sessions; a co-tenant with its own published convention follows that instead.

## 1. One canonical checkout

- There is a single full working checkout of this repository (on `main` or the active working
  branch). Everything else must be a *temporary worktree* or a clearly-named, preserved
  special-purpose directory (receipts, release outputs, archives, local experiments).
- Do not clone a second full copy to "have a clean tree." Add a worktree instead (§3).

## 2. One build cache (never per-worktree `target/`)

- Always build with a single shared **`CARGO_TARGET_DIR`** exported — one cache directory for
  the whole repo, kept *outside* any worktree (e.g. `~/.cache/libgibson-target`, on a fast local
  filesystem, not a removable drive). Put it in every build command and every subagent brief so
  cargo never defaults to `<worktree>/target`.
- Rationale: many full checkouts each defaulting to their own multi-GB `target/` once cost tens of
  GB of buckshot. A single shared cache is safe because builds are serialized through the one heavy
  build slot (§5), so there is no cargo target-lock contention.
- A stray `target/`, `target-gates/`, `target-mutant/`, or similar inside any checkout is a
  **regenerable build artifact**: safe to delete once no build is running (verify the heavy build
  lock is FREE and no `cargo`/`rustc` process owns it first).

## 3. Temporary-worktree policy (create, use, REAP)

- Create: `git worktree add <path> <ref>`; export the shared `CARGO_TARGET_DIR` before building.
- **Reap on merge/finish, the same session.** When a worktree's branch merges (to `main` or an
  integration branch) or its work is fully pushed and no longer active:
  `git worktree remove <path>` (then `git worktree prune`). Do not accumulate dead worktrees.
- Before removing a worktree, confirm it is **clean + recoverable**: no dirty/untracked *unique*
  work, and its HEAD commit is reachable from a pushed ref (branch on `origin`) or already in `main`.
- **Archive first.** If a worktree holds unique/unpushed commits or untracked evidence (rendered
  frames, measurement manifests, receipts), push the branch and/or copy the artifacts to a
  verified-recoverable location *before* reaping. Never discard unique work to free a worktree.

## 4. PRESERVE carve-outs (never reap, wipe, or retire)

- Dirty or unpushed worktrees; any worktree with untracked unique evidence.
- Co-tenant / HOT work (another session's branches and worktrees, e.g. `codex/*`) — never revert,
  rebase, force-push, delete, or "clean up" another session's work.
- **The active consumer pin and its branch.** A downstream consumer pins a specific libgibson
  commit; the branch whose tip is that commit is load-bearing and must never be retired or moved.
  See §6.
- Immutable release tags (all `v*` and `bindings/go/*`); release output bundles; qualification
  evidence / receipts; the `cargo` git & registry caches and ccache (build accelerators, costly to
  refetch); local-only experiments marked never-push.

## 5. Compilation goes through the single build slot ("Furnace")

- No `cargo`/`rustc`/`rustdoc`/`cc`/`clang`/`make`/model-load/render/measurement process runs
  outside the shared build wrapper — not even a one-file "quick rustc".
- Builds use the ONE shared build slot (serialized). Coordinate any compiler/renderer/measurement
  lease with the integration owner before taking it; never run two scored physical models at once.
- Do not rebuild things merely to prove they exist. Prefer git/fs inspection over a build.

## 6. Preservation invariants (release & consumer integrity)

- Never move, replace, or recreate a published/immutable release tag; never alter its prose.
- Never change or retire anything that moves a downstream consumer's pinned commit. The pin owner
  (the integration owner) is the sole authority for a consumer pin change.
- Remote-branch deletion and PR state changes are **owner-authorized**: inventory superseded
  branches into a reviewed manifest (confirm each is contained in `main` at deletion time; never
  bulk-delete by age or name), and let the owner authorize retirement. Nothing is deleted on a
  branch's age alone.
- Pre-push hygiene: grep added lines for absolute personal paths (the machine's home and
  shared-scratch roots) before any push, so local filesystem layout never lands in the repo.
