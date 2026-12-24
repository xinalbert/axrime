#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEvent {
    Char(char),
    KeypadDigit(u8),
    SelectCandidate(usize),
    Backspace,
    Escape,
    Space,
    Enter,
    Up,
    Down,
    PageUp,
    PageDown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyOutcome {
    /// The front end can pass the key through to the application.
    Unhandled,
    Handled,
    /// The engine consumed the key and produced text for the application.
    /// The same key may also have started a new preedit.
    Commit(String),
}
