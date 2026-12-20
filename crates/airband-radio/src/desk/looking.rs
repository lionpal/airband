//! What a page open on his screen reads from the desk besides the chat: the talk before a question he opened, and
//! how each computer was last reached. Each is part of [`Desk::view`] only while its page is open, so a page
//! never asks the desk on its own and never shows something older than the rest of the screen.
use super::*;

#[uniffi::export]
impl Desk {
    /// The page of a question's context opened (its message id) or closed (nothing): while it is open,
    /// [`DeskView::context`] says what was said between him and the agent before it.
    pub fn context_open(&self, message: Option<String>) {
        self.shared.state.lock().unwrap().context = message;
        self.shared.host.changed();
    }
    /// He scrolled back in the chat to read (the id of the newest line it has), or came back to its end
    /// (nothing). While he reads back, the lines that come are added after the ones on his screen and none
    /// leaves the top, so what he reads stays where it is.
    pub fn reading_back(&self, from: Option<String>) {
        let was = std::mem::replace(&mut self.shared.state.lock().unwrap().reading_from, from.clone());
        // back at the end, the chat is its newest lines again
        if was.is_some() && from.is_none() {
            self.shared.host.changed();
        }
    }
    /// The connection page opened or closed: while it is open, [`DeskView::reach`] says how each computer was last
    /// reached.
    pub fn connection_open(&self, open: bool) {
        self.shared.state.lock().unwrap().connection = open;
        self.shared.host.changed();
    }
}

impl Desk {
    /// The open pages' part of the view: each read in turn, with the state's lock let go between.
    pub(super) fn looking(&self, view: &mut DeskView) {
        let (context, connection) = {
            let state = self.shared.state.lock().unwrap();
            (state.context.clone(), state.connection)
        };
        view.context = context.map(|message| self.thread(message));
        view.reach = connection.then(|| self.reach());
    }
}
