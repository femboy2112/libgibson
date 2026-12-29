# Native text area qualification

Implementation `f46c26f4fb8a1f5a9630d11139c1dd24e43a5bed` was tested on
supplier `7396971dbe20b9532a9cec92c837a99d64136053` (#489). The patch
recovers the scoped editor state, routing and terminal controls from #444
through `508bbc3f98fd9ac380a1d1eb8778177bde23e8b9` without merging its research
branch. The newer base marks `Interaction` non-exhaustive. The [design](../design/native-text-area.md)
defines the application-owned draft and explicit submission contract.

The local serialized gate used Linux x86_64, Rust `1.98.1 (48a229cea 2026-09-01)`,
two build jobs, a shared external target directory and no incremental
compilation. The first all-targets check identified missing type annotations on
the shared glyph callback. The tested revision adds the callback annotations.

```sh
manifest=experiments/gibson-world-desktop/Cargo.toml
cargo fmt --all --check
cargo fmt --manifest-path "$manifest" --check
cargo check --locked --offline --manifest-path "$manifest" --features x11 --all-targets
cargo test --locked --offline --test text_area --test native_text_area
cargo clippy --locked --offline --manifest-path "$manifest" --features x11 --all-targets -- -D warnings
cargo tree --locked --offline --no-default-features --manifest-path "$manifest" -e normal
```

| Gate | Result | Scope |
| --- | --- | --- |
| Formatting, X11 optional all-targets check and Clippy | PASS | No warnings in the checked feature |
| Terminal and shared editor tests | PASS | 31 tests, including single-line Enter/paste guards, CJK and combining edits, visible caret, hostile paste, no implicit submission and the expected-panic wide-continuation control |
| Native semantic, layout and routing tests | PASS | Two tests cover grapheme caret projection, pointer focus without press, draft-only Enter, exact Ctrl+Enter routing through `on_event`, explicit Submit after Tab and stale-frame edit refusal |
| Default desktop dependency graph | PASS | No cosmic-text, winit, softbuffer, Wayland or x11rb on the default feature graph |
| Headless dependency and ABI diffs | PASS | Root manifests, lockfile, header, FFI source and bindings unchanged from #489 |
| Native focused editor in a real desktop journey | UNVERIFIED | Consumer window test with actual typed text and the existing explicit action route |
| Selection, clipboard, IME preedit, pointer caret and viewport-driven wrap | HOLD | Independent platform, layout and accessibility tests needed |

Test runner SHA-256s were
`6d1d7928c1142ccd5f4630115359b364a909218e705481d59b3eac9f351b4a2a`
for `text_area` and
`7c704794ad73adebee70bd95195af1b5ab0ede1f70b837735ec36e04544b33e8`
for `native_text_area`. No new release or ABI claim follows from these tests.
Rollback returns the optional consumer to #489. Retain an explicit Submit
action and test the real window before qualifying a consumer pin.
