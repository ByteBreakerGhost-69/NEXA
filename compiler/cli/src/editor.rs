//! The input box: text, cursor, history, and the list of suggestions. It turns key
//! presses into actions and describes what to draw, but does not draw.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    /// Replaces the input from `Suggestions::from` on.
    pub text: String,
    pub description: String,
    /// Enter runs the input at once; otherwise more has to be typed.
    pub complete: bool,
}

#[derive(Default)]
pub struct Suggestions {
    /// Character index where the suggested text starts.
    pub from: usize,
    pub items: Vec<Suggestion>,
}

#[derive(Debug, PartialEq)]
pub enum Action {
    /// The box must be drawn again.
    Draw,
    Submit(String),
    /// Tab in code: complete the name before the cursor.
    CompleteName,
    ClearScreen,
    Shortcuts,
    /// Ctrl+C in an empty box. The second in a row leaves.
    Interrupt,
    Exit,
    Nothing,
}

#[derive(Default)]
pub struct Editor {
    text: Vec<char>,
    cursor: usize,
    history: Vec<String>,
    /// Position while browsing the history; equal to its length otherwise.
    browsing: usize,
    /// What was typed before browsing.
    draft: String,
    pub suggestions: Suggestions,
    pub selected: usize,
}

impl Editor {
    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Replaces the characters from `from` to the cursor.
    pub fn replace_before_cursor(&mut self, from: usize, new: &str) {
        self.text.splice(from..self.cursor, new.chars());
        self.cursor = from + new.chars().count();
    }

    fn set(&mut self, text: &str) {
        self.text = text.chars().collect();
        self.cursor = self.text.len();
    }

    fn clear(&mut self) {
        self.set("");
        self.browsing = self.history.len();
        self.draft.clear();
        self.suggestions = Suggestions::default();
    }

    fn insert(&mut self, c: char) {
        self.text.insert(self.cursor, c);
        self.cursor += 1;
    }

    pub fn paste(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let shown = |c: &char| *c == '\n' || *c == '\t' || !c.is_control();
        text.chars().filter(shown).for_each(|c| self.insert(c));
    }

    pub fn new_line(&mut self) {
        self.insert('\n');
    }

    fn submit(&mut self) -> Action {
        let text = self.text();
        if text.trim().is_empty() {
            return Action::Nothing;
        }
        if self.history.last() != Some(&text) {
            self.history.push(text.clone());
        }
        self.clear();
        Action::Submit(text)
    }

    /// Takes the selected suggestion. Returns whether the input is then complete.
    fn accept(&mut self) -> bool {
        let from = self.suggestions.from;
        let chosen = self.suggestions.items[self.selected].clone();
        self.cursor = self.text.len();
        self.replace_before_cursor(from, &chosen.text);
        chosen.complete
    }

    fn line_start(&self) -> usize {
        let before = self.text[..self.cursor].iter();
        before
            .rev()
            .position(|c| *c == '\n')
            .map_or(0, |n| self.cursor - n)
    }

    fn line_end(&self) -> usize {
        let after = self.text[self.cursor..].iter();
        let length = after.clone().position(|c| *c == '\n');
        self.cursor + length.unwrap_or(after.len())
    }

    fn word_left(&self) -> usize {
        let word = |c: &char| c.is_alphanumeric() || *c == '_';
        let mut at = self.cursor;
        while at > 0 && !word(&self.text[at - 1]) {
            at -= 1;
        }
        while at > 0 && word(&self.text[at - 1]) {
            at -= 1;
        }
        at
    }

    fn word_right(&self) -> usize {
        let word = |c: &char| c.is_alphanumeric() || *c == '_';
        let rest = &self.text[self.cursor..];
        let gap = rest.iter().position(word).unwrap_or(rest.len());
        let length = rest[gap..].iter().position(|c| !word(c));
        self.cursor + gap + length.unwrap_or(rest.len() - gap)
    }

    fn up(&mut self) {
        if !self.suggestions.items.is_empty() {
            let count = self.suggestions.items.len();
            self.selected = (self.selected + count - 1) % count;
            return;
        }
        let start = self.line_start();
        if start > 0 {
            let column = self.cursor - start;
            self.cursor = start - 1;
            self.cursor = (self.line_start() + column).min(self.cursor);
        } else if self.browsing > 0 {
            if self.browsing == self.history.len() {
                self.draft = self.text();
            }
            self.browsing -= 1;
            self.set(&self.history[self.browsing].clone());
        }
    }

    fn down(&mut self) {
        if !self.suggestions.items.is_empty() {
            self.selected = (self.selected + 1) % self.suggestions.items.len();
            return;
        }
        let end = self.line_end();
        if end < self.text.len() {
            let column = self.cursor - self.line_start();
            self.cursor = end + 1;
            self.cursor = (self.cursor + column).min(self.line_end());
        } else if self.browsing < self.history.len() {
            self.browsing += 1;
            let text = match self.history.get(self.browsing) {
                Some(text) => text.clone(),
                None => self.draft.clone(),
            };
            self.set(&text);
        }
    }

    pub fn key(&mut self, key: KeyEvent, incomplete: fn(&str) -> bool) -> Action {
        let has = |m| key.modifiers.contains(m);
        // AltGr arrives as Ctrl+Alt and only selects another character.
        let alt_gr = has(KeyModifiers::CONTROL) && has(KeyModifiers::ALT);
        if has(KeyModifiers::CONTROL) && !alt_gr {
            return self.control(key.code);
        }
        match key.code {
            KeyCode::Char('?') if self.is_empty() => return Action::Shortcuts,
            KeyCode::Char(c) => self.insert(c),
            KeyCode::Enter if has(KeyModifiers::SHIFT) || has(KeyModifiers::ALT) => self.new_line(),
            KeyCode::Enter => return self.enter(incomplete),
            KeyCode::Tab if !self.suggestions.items.is_empty() => drop(self.accept()),
            KeyCode::Tab => return Action::CompleteName,
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.text.remove(self.cursor);
            }
            KeyCode::Delete if self.cursor < self.text.len() => drop(self.text.remove(self.cursor)),
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.text.len()),
            KeyCode::Home => self.cursor = self.line_start(),
            KeyCode::End => self.cursor = self.line_end(),
            KeyCode::Up => self.up(),
            KeyCode::Down => self.down(),
            KeyCode::Esc => self.clear(),
            _ => return Action::Nothing,
        }
        Action::Draw
    }

    fn control(&mut self, code: KeyCode) -> Action {
        match code {
            KeyCode::Char('c') if self.is_empty() => return Action::Interrupt,
            KeyCode::Char('c') => self.clear(),
            KeyCode::Char('d') if self.is_empty() => return Action::Exit,
            KeyCode::Char('l') => return Action::ClearScreen,
            KeyCode::Char('a') => self.cursor = self.line_start(),
            KeyCode::Char('e') => self.cursor = self.line_end(),
            KeyCode::Char('j') | KeyCode::Enter => self.new_line(),
            KeyCode::Char('u') => {
                let start = self.line_start();
                self.replace_before_cursor(start, "");
            }
            KeyCode::Char('w') | KeyCode::Backspace => {
                let start = self.word_left();
                self.replace_before_cursor(start, "");
            }
            KeyCode::Left => self.cursor = self.word_left(),
            KeyCode::Right => self.cursor = self.word_right(),
            _ => return Action::Nothing,
        }
        Action::Draw
    }

    fn enter(&mut self, incomplete: fn(&str) -> bool) -> Action {
        if !self.suggestions.items.is_empty() {
            return match self.accept() {
                true => self.submit(),
                false => Action::Draw,
            };
        }
        // A backslash at the end asks for a new line.
        if self.cursor == self.text.len() && self.text.last() == Some(&'\\') {
            self.text.pop();
            self.cursor -= 1;
            self.new_line();
            return Action::Draw;
        }
        let text = self.text();
        if !text.starts_with('/') && incomplete(&text) {
            self.new_line();
            return Action::Draw;
        }
        self.submit()
    }
}

/// Columns a character takes in a terminal. Covers combining marks and the wide
/// East Asian and emoji blocks; rare scripts may be off by one.
pub fn width(c: char) -> usize {
    match c as u32 {
        0x300..=0x36f | 0x200b..=0x200f | 0x20d0..=0x20ff | 0xfe00..=0xfe0f => 0,
        0x1100..=0x115f
        | 0x2e80..=0xa4cf
        | 0xac00..=0xd7a3
        | 0xf900..=0xfaff
        | 0xfe30..=0xfe6f
        | 0xff00..=0xff60
        | 0xffe0..=0xffe6
        | 0x1f300..=0x1faff
        | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

/// Breaks text into rows of at most `columns`, and finds the cursor among them.
pub fn wrap(text: &str, cursor: usize, columns: usize) -> (Vec<String>, (usize, usize)) {
    let (mut rows, mut used) = (vec![String::new()], 0);
    let mut place = (0, 0);
    for (i, c) in text.chars().enumerate() {
        let shown = if c == '\t' { ' ' } else { c };
        if c != '\n' && used + width(shown) > columns {
            rows.push(String::new());
            used = 0;
        }
        if i == cursor {
            place = (rows.len() - 1, used);
        }
        if c == '\n' {
            rows.push(String::new());
            used = 0;
            continue;
        }
        rows.last_mut().expect("never empty").push(shown);
        used += width(shown);
    }
    if cursor >= text.chars().count() {
        if used >= columns {
            rows.push(String::new());
            used = 0;
        }
        place = (rows.len() - 1, used);
    }
    (rows, place)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::is_incomplete;

    fn press(editor: &mut Editor, code: KeyCode, modifiers: KeyModifiers) -> Action {
        editor.key(KeyEvent::new(code, modifiers), is_incomplete)
    }

    fn plain(editor: &mut Editor, code: KeyCode) -> Action {
        press(editor, code, KeyModifiers::NONE)
    }

    fn control(editor: &mut Editor, c: char) -> Action {
        press(editor, KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    fn type_in(editor: &mut Editor, text: &str) {
        for c in text.chars() {
            assert_eq!(plain(editor, KeyCode::Char(c)), Action::Draw);
        }
    }

    fn submit(editor: &mut Editor, text: &str) {
        type_in(editor, text);
        assert_eq!(plain(editor, KeyCode::Enter), Action::Submit(text.into()));
    }

    #[test]
    fn text_can_be_edited_anywhere() {
        let e = &mut Editor::default();
        type_in(e, "ac");
        plain(e, KeyCode::Left);
        type_in(e, "é");
        assert_eq!((e.text(), e.cursor()), ("aéc".into(), 2));
        plain(e, KeyCode::Backspace);
        plain(e, KeyCode::Home);
        plain(e, KeyCode::Delete);
        assert_eq!(e.text(), "c");
        plain(e, KeyCode::Backspace);
        plain(e, KeyCode::Left);
        assert_eq!((e.text(), e.cursor()), ("c".into(), 0));
        plain(e, KeyCode::End);
        type_in(e, " = foo(bar)");
        control(e, 'w');
        assert_eq!(e.text(), "c = foo(");
        press(e, KeyCode::Left, KeyModifiers::CONTROL);
        assert_eq!(e.cursor(), 4);
        press(e, KeyCode::Right, KeyModifiers::CONTROL);
        assert_eq!(e.cursor(), 7);
        control(e, 'u');
        assert_eq!(e.text(), "(");
    }

    #[test]
    fn alt_gr_types_characters() {
        let e = &mut Editor::default();
        let both = KeyModifiers::CONTROL | KeyModifiers::ALT;
        assert_eq!(press(e, KeyCode::Char('{'), both), Action::Draw);
        assert_eq!(e.text(), "{");
    }

    #[test]
    fn enter_submits_complete_input_only() {
        let e = &mut Editor::default();
        assert_eq!(plain(e, KeyCode::Enter), Action::Nothing);
        type_in(e, "fn f() -> I64 {");
        assert_eq!(plain(e, KeyCode::Enter), Action::Draw);
        type_in(e, "1 }");
        let text = "fn f() -> I64 {\n1 }";
        assert_eq!(plain(e, KeyCode::Enter), Action::Submit(text.into()));
        assert!(e.is_empty());
        type_in(e, "1 +\\");
        plain(e, KeyCode::Enter);
        type_in(e, "2");
        press(e, KeyCode::Enter, KeyModifiers::SHIFT);
        control(e, 'j');
        assert_eq!(e.text(), "1 +\n2\n\n");
    }

    #[test]
    fn history_keeps_the_draft() {
        let e = &mut Editor::default();
        submit(e, "one");
        submit(e, "two");
        submit(e, "two");
        type_in(e, "dra");
        for expected in ["two", "one", "one"] {
            plain(e, KeyCode::Up);
            assert_eq!(e.text(), expected);
        }
        for expected in ["two", "dra", "dra"] {
            plain(e, KeyCode::Down);
            assert_eq!(e.text(), expected);
        }
    }

    #[test]
    fn arrows_move_between_lines_before_the_history() {
        let e = &mut Editor::default();
        submit(e, "old");
        e.paste("long line\r\nab\r\n\u{1b}xyz");
        assert_eq!(e.text(), "long line\nab\nxyz");
        plain(e, KeyCode::Up);
        assert_eq!(e.cursor(), 12);
        plain(e, KeyCode::Up);
        assert_eq!(e.cursor(), 2);
        plain(e, KeyCode::Down);
        plain(e, KeyCode::Down);
        assert_eq!(e.cursor(), 15);
        for _ in 0..3 {
            plain(e, KeyCode::Up);
        }
        assert_eq!(e.text(), "old");
    }

    #[test]
    fn suggestions_can_be_chosen() {
        let item = |text: &str, complete| Suggestion {
            text: text.into(),
            description: String::new(),
            complete,
        };
        let open = |e: &mut Editor| {
            type_in(e, "/");
            e.suggestions.items = vec![item("/run ", false), item("/exit", true)];
            e.selected = 0;
        };
        let e = &mut Editor::default();
        open(e);
        assert_eq!(plain(e, KeyCode::Enter), Action::Draw);
        assert_eq!(e.text(), "/run ");
        plain(e, KeyCode::Esc);
        open(e);
        plain(e, KeyCode::Up);
        assert_eq!(e.selected, 1);
        assert_eq!(plain(e, KeyCode::Enter), Action::Submit("/exit".into()));
        open(e);
        plain(e, KeyCode::Down);
        plain(e, KeyCode::Tab);
        assert_eq!(e.text(), "/exit");
    }

    #[test]
    fn leaving_and_stopping() {
        let e = &mut Editor::default();
        assert_eq!(control(e, 'd'), Action::Exit);
        assert_eq!(control(e, 'c'), Action::Interrupt);
        assert_eq!(plain(e, KeyCode::Char('?')), Action::Shortcuts);
        type_in(e, "a");
        assert_eq!(control(e, 'd'), Action::Nothing);
        assert_eq!(control(e, 'c'), Action::Draw);
        assert!(e.is_empty());
    }

    #[test]
    fn long_text_is_wrapped_with_its_cursor() {
        assert_eq!(wrap("", 0, 4), (vec!["".into()], (0, 0)));
        assert_eq!(
            wrap("abcdef", 4, 4),
            (vec!["abcd".into(), "ef".into()], (1, 0))
        );
        assert_eq!(wrap("abcd", 4, 4), (vec!["abcd".into(), "".into()], (1, 0)));
        assert_eq!(wrap("a\nb", 1, 4), (vec!["a".into(), "b".into()], (0, 1)));
        assert_eq!(
            wrap("变量变", 2, 4),
            (vec!["变量".into(), "变".into()], (1, 0))
        );
    }
}
