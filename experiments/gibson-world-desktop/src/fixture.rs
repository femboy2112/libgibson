use gibson::raster::RgbaRaster;
use gibson::ui::prelude::*;
use gibson::TextInputState;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    Conversation,
    Inspection,
    Settings,
}

#[derive(Clone, Debug)]
pub enum Message {
    Navigate(Destination),
    Draft(TextInputState),
    Send,
    Review,
    Decline,
    Dismiss,
    ToggleContrast,
    Quit,
}

pub struct Fixture {
    destination: Destination,
    draft: TextInputState,
    last_turn: Option<String>,
    review_open: bool,
    declined: bool,
    high_contrast: bool,
    image: Arc<RgbaRaster>,
}

impl Fixture {
    pub fn new() -> Self {
        Self {
            destination: Destination::Conversation,
            draft: TextInputState::new(),
            last_turn: None,
            review_open: false,
            declined: false,
            high_contrast: false,
            image: Arc::new(test_image()),
        }
    }

    pub fn apply(&mut self, message: Message) -> Control {
        match message {
            Message::Navigate(destination) => self.destination = destination,
            Message::Draft(draft) if draft.text.len() <= 1024 => self.draft = draft,
            Message::Draft(_) => {}
            Message::Send if !self.draft.text.trim().is_empty() => {
                self.last_turn = Some(std::mem::take(&mut self.draft).text);
            }
            Message::Send => {}
            Message::Review if !self.declined => self.review_open = true,
            Message::Review => {}
            Message::Decline if self.review_open => {
                self.declined = true;
                self.review_open = false;
            }
            Message::Decline => {}
            Message::Dismiss => self.review_open = false,
            Message::ToggleContrast => self.high_contrast = !self.high_contrast,
            Message::Quit => return Control::Quit,
        }
        Control::Continue
    }

    pub fn receipt(&self) -> String {
        format!(
            "fixture destination={:?} draft_bytes={} sent_bytes={} declined={} contrast={}",
            self.destination,
            self.draft.text.len(),
            self.last_turn.as_ref().map_or(0, String::len),
            self.declined,
            self.high_contrast,
        )
    }

    pub fn tree(&self, wide: bool) -> Element<Message> {
        let navigation = row().key("navigation").gap(1).children([
            self.nav("conversation", "Chat", Destination::Conversation),
            self.nav("inspection", "Inspect", Destination::Inspection),
            self.nav("settings", "Settings", Destination::Settings),
            button("Exit").key("exit").on_press(Message::Quit),
        ]);
        let mut body = column().key("body").gap(1).grow(1.0);
        body = match self.destination {
            Destination::Conversation => body.children([
                heading("Conversation").key("title"),
                text(
                    self.last_turn
                        .as_deref()
                        .unwrap_or("What would you like to explore?"),
                )
                .key("primary"),
                text(if self.last_turn.is_some() {
                    "Fixture received your message."
                } else {
                    "Try a message, inspect the decision, or change contrast."
                })
                .key("secondary"),
                text_input(&self.draft)
                    .key("draft")
                    .placeholder("Write a message…")
                    .on_edit(Message::Draft)
                    .on_press(Message::Send),
                button("Send").key("send").on_press(Message::Send),
            ]),
            Destination::Inspection => body.children([
                heading("Inspection").key("title"),
                text("Sample request · Add a reading marker").key("primary"),
                text(if self.declined {
                    "Decision recorded: declined."
                } else {
                    "Awaiting a decision."
                })
                .key("secondary"),
                button("Review")
                    .key("review")
                    .disabled(self.declined)
                    .on_press(Message::Review),
            ]),
            Destination::Settings => body.children([
                heading("Settings").key("title"),
                text("Display contrast").key("primary"),
                text(if self.high_contrast {
                    "High contrast"
                } else {
                    "Standard contrast"
                })
                .key("secondary"),
                button("Toggle contrast")
                    .key("contrast")
                    .on_press(Message::ToggleContrast),
            ]),
        };
        let art = pixel_image(self.image.clone(), (24, 10)).key("art");
        let content = if wide {
            row().key("content").gap(2).grow(1.0).child(body).child(art)
        } else {
            column().key("content").grow(1.0).child(body)
        };
        let mut root = screen().padding(1).gap(1).children([
            heading("Gibson World").key("brand"),
            navigation,
            content,
            status("Synthetic session · No host operations").key("status"),
        ]);
        if self.review_open {
            root = root.overlay(
                modal("Review reading marker")
                    .key("decision")
                    .on_dismiss(Message::Dismiss)
                    .child(text("Add a marker to the sample transcript?").key("decision-text"))
                    .child(row().gap(1).children([
                        button("Decline").key("decline").on_press(Message::Decline),
                        button("Back").key("dismiss").on_press(Message::Dismiss),
                    ])),
            );
        }
        root
    }

    fn nav(&self, key: &str, label: &str, destination: Destination) -> Element<Message> {
        button(label)
            .key(key)
            .selected(self.destination == destination)
            .on_press(Message::Navigate(destination))
    }
}

fn test_image() -> RgbaRaster {
    let mut image = RgbaRaster::new(257, 241);
    for y in 0..241 {
        for x in 0..257 {
            let dx = x - 128;
            let dy = y - 120;
            let distance = (f64::from(dx * dx + dy * dy)).sqrt();
            let ring = (distance - 82.0).abs();
            let alpha = ((5.0 - ring) * 51.0).clamp(0.0, 255.0) as u8;
            if alpha != 0 {
                let color = if (x + y) % 2 == 0 {
                    [195, 159, 255]
                } else {
                    [100, 69, 192]
                };
                image.set(x, y, [color[0], color[1], color[2], alpha]);
            }
            if y == 120 && (44..213).contains(&x) {
                image.set(x, y, [248, 204, 126, 255]);
            }
            if x == 128 && (32..210).contains(&y) {
                image.set(x, y, [176, 193, 230, 255]);
            }
            if (x * 59 + y * 137) % 1733 == 0 {
                image.set(x, y, [184, 182, 232, 180]);
            }
        }
    }
    image
}

impl gibson_world_desktop::DesktopWorld for Fixture {
    type Action = Message;

    fn title(&self) -> &str {
        "Gibson World · Native fixture"
    }

    fn tree(&self, wide: bool) -> Element<Message> {
        self.tree(wide)
    }

    fn apply(&mut self, message: Message) -> Control {
        self.apply(message)
    }

    fn high_contrast(&self) -> bool {
        self.high_contrast
    }
}
