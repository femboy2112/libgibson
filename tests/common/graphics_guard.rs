//! Shared guard for the PTY demo/torture suites: a Unicode-RGB terminal must never have pixel
//! graphics rendered or transmitted into it. The one admitted exception is the active capability
//! probe's non-destructive `a=q` detection query (kitty active-probe slice, design §4: sets no
//! mode, pushes no stack, transmits no image), which the engine emits at interactive entry on a
//! truecolor terminal that does not advertise graphics via env.

/// True iff every Kitty graphics APC (`\x1b_G…`) in `raw` is the capability-probe detection
/// query — control data whose sole action field is the explicit `a=q`. Allowlist, not blocklist:
/// everything else trips — transmission (`a=t` / `a=T`), placement (`a=p`), delete (`a=d`), and
/// the implicit-transmit form with **no** `a=` key at all (the Kitty protocol defaults a missing
/// action to transmit). So the guard still forbids every real pixel leak, not merely the actions
/// it happens to enumerate.
pub fn only_kitty_query(raw: &str) -> bool {
    raw.match_indices("\x1b_G").all(|(start, _)| {
        let control = raw[start + "\x1b_G".len()..]
            .split([';', '\x1b'])
            .next()
            .unwrap_or("");
        let actions: Vec<&str> = control.split(',').filter(|f| f.starts_with("a=")).collect();
        actions == ["a=q"]
    })
}
