use crate::{KeyEvent, KeyOutcome};

const LEADING: &str = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ";
const TRAILING: &str = " ㄱㄲㄳㄴㄵㄶㄷㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅄㅅㅆㅇㅈㅊㅋㅌㅍㅎ";
const TWO_SET: [char; 26] = [
    'ㅁ', 'ㅠ', 'ㅊ', 'ㅇ', 'ㄷ', 'ㄹ', 'ㅎ', 'ㅗ', 'ㅑ', 'ㅓ', 'ㅏ', 'ㅣ', 'ㅡ', 'ㅜ', 'ㅐ', 'ㅔ',
    'ㅂ', 'ㄱ', 'ㄴ', 'ㅅ', 'ㅕ', 'ㅍ', 'ㅈ', 'ㅌ', 'ㅛ', 'ㅋ',
];
const COMPOUND_FINALS: [(char, char, char); 11] = [
    ('ㄱ', 'ㅅ', 'ㄳ'),
    ('ㄴ', 'ㅈ', 'ㄵ'),
    ('ㄴ', 'ㅎ', 'ㄶ'),
    ('ㄹ', 'ㄱ', 'ㄺ'),
    ('ㄹ', 'ㅁ', 'ㄻ'),
    ('ㄹ', 'ㅂ', 'ㄼ'),
    ('ㄹ', 'ㅅ', 'ㄽ'),
    ('ㄹ', 'ㅌ', 'ㄾ'),
    ('ㄹ', 'ㅍ', 'ㄿ'),
    ('ㄹ', 'ㅎ', 'ㅀ'),
    ('ㅂ', 'ㅅ', 'ㅄ'),
];

#[derive(Clone, Copy)]
enum Block {
    Jamo(char),
    Open {
        initial: char,
        vowel: char,
    },
    Closed {
        initial: char,
        vowel: char,
        tail: char,
    },
}

impl Block {
    fn character(self) -> char {
        let (initial, vowel, tail) = match self {
            Self::Jamo(jamo) => return jamo,
            Self::Open { initial, vowel } => (initial, vowel, ' '),
            Self::Closed {
                initial,
                vowel,
                tail,
            } => (initial, vowel, tail),
        };
        let leading = LEADING.chars().position(|ch| ch == initial).unwrap();
        let trailing = TRAILING.chars().position(|ch| ch == tail).unwrap();
        let medial = vowel as u32 - 'ㅏ' as u32;
        char::from_u32(0xAC00 + (leading as u32 * 21 + medial) * 28 + trailing as u32)
            .expect("valid modern Hangul syllable")
    }
}

#[derive(Default)]
pub(crate) struct HangulComposition {
    // Each entry is one editing step of the current syllable, including compound vowels and tails.
    history: Vec<Block>,
    preedit: String,
}

impl HangulComposition {
    pub(crate) fn accepts_letter(key: char) -> bool {
        key.is_ascii_alphabetic()
    }

    pub(crate) fn preedit(&self) -> &str {
        &self.preedit
    }

    pub(crate) fn clear(&mut self) {
        self.history.clear();
        self.preedit.clear();
    }

    pub(crate) fn commit(&mut self, delimiter: Option<char>) -> KeyOutcome {
        if self.history.is_empty() {
            return KeyOutcome::Unhandled;
        }
        let mut text = std::mem::take(&mut self.preedit);
        self.history.clear();
        text.extend(delimiter);
        KeyOutcome::Commit(text)
    }

    pub(crate) fn process_key(&mut self, key: KeyEvent) -> KeyOutcome {
        match key {
            KeyEvent::Char(ch) if Self::accepts_letter(ch) => self.compose(two_set(ch)),
            KeyEvent::Char(ch) if ch.is_ascii_graphic() || ch == ' ' => self.commit(Some(ch)),
            KeyEvent::KeypadDigit(digit @ 0..=9) => self.commit(Some(char::from(b'0' + digit))),
            KeyEvent::Space => self.commit(Some(' ')),
            KeyEvent::Enter => self.commit(None),
            KeyEvent::Backspace if self.history.pop().is_some() => {
                self.update_preedit();
                KeyOutcome::Handled
            }
            KeyEvent::Escape if !self.history.is_empty() => {
                self.clear();
                KeyOutcome::Handled
            }
            _ => KeyOutcome::Unhandled,
        }
    }

    fn compose(&mut self, next: char) -> KeyOutcome {
        use Block::{Closed, Jamo, Open};
        let Some(current) = self.history.last().copied() else {
            return self.push(Jamo(next));
        };
        if is_vowel(next) {
            return match current {
                Jamo(initial) if LEADING.contains(initial) => self.push(Open {
                    initial,
                    vowel: next,
                }),
                Jamo(jamo) if !is_vowel(jamo) => {
                    let (first, second) = split_final(jamo);
                    self.start_syllable(Jamo(first.expect("compound consonant")), second, next)
                }
                Jamo(vowel) => match combine_vowels(vowel, next) {
                    Some(vowel) => self.push(Jamo(vowel)),
                    None => self.advance(current, next),
                },
                Open { initial, vowel } => match combine_vowels(vowel, next) {
                    Some(vowel) => self.push(Open { initial, vowel }),
                    None => self.advance(current, next),
                },
                Closed {
                    initial,
                    vowel,
                    tail,
                } => {
                    let (first, second) = split_final(tail);
                    let completed = match first {
                        Some(tail) => Closed {
                            initial,
                            vowel,
                            tail,
                        },
                        None => Open { initial, vowel },
                    };
                    self.start_syllable(completed, second, next)
                }
            };
        }
        match current {
            Jamo(first) => match combine_finals(first, next) {
                Some(compound) => self.push(Jamo(compound)),
                None => self.advance(current, next),
            },
            Open { initial, vowel } if TRAILING.contains(next) => self.push(Closed {
                initial,
                vowel,
                tail: next,
            }),
            Closed {
                initial,
                vowel,
                tail,
            } => match combine_finals(tail, next) {
                Some(tail) => self.push(Closed {
                    initial,
                    vowel,
                    tail,
                }),
                None => self.advance(current, next),
            },
            _ => self.advance(current, next),
        }
    }

    fn advance(&mut self, completed: Block, next: char) -> KeyOutcome {
        self.history.clear();
        self.push(Block::Jamo(next));
        KeyOutcome::Commit(completed.character().into())
    }

    fn start_syllable(&mut self, completed: Block, initial: char, vowel: char) -> KeyOutcome {
        self.history.clear();
        self.history.push(Block::Jamo(initial));
        self.push(Block::Open { initial, vowel });
        KeyOutcome::Commit(completed.character().into())
    }

    fn push(&mut self, block: Block) -> KeyOutcome {
        self.history.push(block);
        self.update_preedit();
        KeyOutcome::Handled
    }

    fn update_preedit(&mut self) {
        self.preedit.clear();
        self.preedit
            .extend(self.history.last().map(|block| block.character()));
    }
}

fn two_set(key: char) -> char {
    match key {
        'Q' => 'ㅃ',
        'W' => 'ㅉ',
        'E' => 'ㄸ',
        'R' => 'ㄲ',
        'T' => 'ㅆ',
        'O' => 'ㅒ',
        'P' => 'ㅖ',
        _ => TWO_SET[usize::from(key.to_ascii_lowercase() as u8 - b'a')],
    }
}

fn is_vowel(jamo: char) -> bool {
    ('ㅏ'..='ㅣ').contains(&jamo)
}

fn combine_vowels(first: char, second: char) -> Option<char> {
    Some(match (first, second) {
        ('ㅗ', 'ㅏ') => 'ㅘ',
        ('ㅗ', 'ㅐ') => 'ㅙ',
        ('ㅗ', 'ㅣ') => 'ㅚ',
        ('ㅜ', 'ㅓ') => 'ㅝ',
        ('ㅜ', 'ㅔ') => 'ㅞ',
        ('ㅜ', 'ㅣ') => 'ㅟ',
        ('ㅡ', 'ㅣ') => 'ㅢ',
        _ => return None,
    })
}

fn combine_finals(first: char, second: char) -> Option<char> {
    COMPOUND_FINALS
        .iter()
        .find_map(|&(left, right, combined)| (left == first && right == second).then_some(combined))
}

fn split_final(tail: char) -> (Option<char>, char) {
    COMPOUND_FINALS
        .iter()
        .find_map(|&(first, second, combined)| (combined == tail).then_some((Some(first), second)))
        .unwrap_or((None, tail))
}
