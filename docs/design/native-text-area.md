# Experimental multiline text area

`TextAreaState` owns a grapheme-indexed draft and its visual row position. It
reuses the prototype from [#444](https://github.com/femboy2112/libgibson/pull/444).
An application builds `ui::text_area(&draft)` and accepts a replacement state
through `.on_area_edit(Action::DraftEdited)`. `TextInputState` and `text_input`
keep their single-line behavior.

```rust
use gibson::ui::{button, column, text_area, Element};
use gibson::TextAreaState;

#[derive(Clone)]
enum Action {
    DraftEdited(TextAreaState),
    Submit,
}

fn editor(draft: &TextAreaState) -> Element<Action> {
    column().children([
        text_area(draft)
            .key("draft")
            .width(56)
            .rows(4)
            .on_area_edit(Action::DraftEdited),
        button("Submit").key("submit").on_press(Action::Submit),
    ])
}
```

Plain Enter and Shift+Enter insert a newline. Paste and platform text commits
retain normalized line breaks and pass through the shared control-sequence
filter. Arrow and Page keys move within visual rows. Tab traverses focus.
Unclaimed chords, including Ctrl+Enter and Alt+Enter, can be handled by a typed
`on_event`; a portable terminal view needs the separate Submit control because
some terminals report Ctrl+Enter as Enter. Escape is available to the app or
the active modal. The runtime emits edit events only for a changed state and
consumes editing keys even at the edge of the draft. Native pointer input
focuses the text area. A pointer or keyboard event that targets the area does
not activate its `on_press` binding.

The column hint sets the shared editor wrap width. The terminal paints those
rows in cells. The native layout projects the same visible rows and caret byte
position, and the optional software backend shapes and paints both. The caller
can update the column hint for a narrower projection while preserving its
draft. Native clipping still applies when the assigned rectangle is smaller
than the shaped rows. The native backend rejects an event from an invalidated
frame before editing. The renderer receives draft state through the scene and
the application owns submission, cancellation and the next draft.

This slice covers keyboard editing, normalized paste and pointer focus. It
leaves pointer caret placement, text selection, system clipboard, IME preedit
and proportional width-driven wrapping for subsequent qualification. It adds
no C ABI or dependency surface.
