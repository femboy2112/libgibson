# Experimental native viewport position

`viewport(x, y)` still clips and offsets by cell hints. A desktop view can
opt into a clamped vertical offset in logical pixels with
`.native_scroll(NativeViewportPosition::Offset(offset))`. `Tail` follows the
current content extent. `Anchor { key, offset, fallback }` keeps a named or
scoped content block at a signed distance from the top of the viewport.
The native layout measures the content before applying the offset and clamps
the viewport to its measured extent. If the keyed block is no longer in the
layout, it uses the clamped `fallback` offset.

Key the direct blocks in the viewport's single content container to keep
position when preceding blocks reflow, appear or move. The signed offset is
relative to the block's top. A negative value preserves space before the
block. The terminal still uses the original cell coordinates. The native
horizontal coordinate continues to use columns.

The software renderer constructs activation and scroll regions from the same
display list and native scene. Clipping, overlay coverage, disabled controls,
modal scope and scene identity determine what can receive an event. A wheel
event proposes movement in the frontmost viewport under the pointer and keeps
keyboard focus. PageUp and PageDown propose movement when the explicit focus
stop is the viewport itself. An existing `on_event` binding can give the
viewport a focus stop. An editor keeps its own Page keys while it has focus.

`DesktopWorld::scroll_action` maps a proposed `NativeViewportScroll` to the
application's regular typed presentation action. Use its `position` field to
adopt the proposed anchor or absolute offset, and `offset` and `max_offset` to
display reading position. The application decides when to enter or resume
`Tail`. The window has no scroll state that could override the application on
the next frame. The proposal carries no domain command or authority.

This implementation anchors content blocks. It does not locate a grapheme
inside a rewrapped paragraph or preserve fractional wheel motion. App skins
can display position from the resolved viewport range. Clipboard, pointer
selection, accessibility services and multi-window integration are separate
work.
