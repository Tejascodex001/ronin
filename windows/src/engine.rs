//! What goes between the panel and the core. The core runs on its own threads; the panel only sends orders and draws what it hears.
use std::sync::mpsc::Sender;

#[derive(Debug, Clone)]
pub enum Order {
    /// A request, typed or said.
    Ask(String),
    /// Your answer to the question with this number.
    Reply { id: u64, yes: bool },
    Stop,
    /// Forget the talk and start afresh.
    New,
    /// The settings were changed and saved.
    Reload,
    /// Try out the brain with this name; `Event::Tried` comes back.
    Try(String),
    Quit,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// He begins with this request.
    Begun(String),
    /// What he does right now, one short line.
    Step(String),
    /// The answer so far, whole each time. Markdown.
    Words(String),
    /// The finished answer. `ok` is false when it is only a trouble to tell.
    Answer { text: String, by: String, ok: bool },
    /// Must be shown whole and answered by you. `serious`: No is the button that Enter presses.
    Question { id: u64, title: String, detail: String, serious: bool },
    /// The question is over without an answer (stopped).
    Over(u64),
    /// He is done with everything.
    Idle,
    Tried { brain: String, ok: bool, text: String },
}
/// Sends to the core and wakes the panel up when something comes back.
pub struct Link {
    pub orders: Sender<Order>,
    pub events: std::sync::mpsc::Receiver<Event>,
}
