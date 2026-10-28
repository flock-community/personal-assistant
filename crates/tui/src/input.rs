/// The prompt line: an editable buffer with shell-style ↑/↓ history.
#[derive(Debug, Default)]
pub struct Prompt {
    text: String,
    /// In chars, not bytes.
    cursor: usize,
    history: Vec<String>,
    pos: Option<usize>,
    draft: String,
}

impl Prompt {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    fn byte(&self, chars: usize) -> usize {
        self.text.char_indices().nth(chars).map_or(self.text.len(), |(i, _)| i)
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn set(&mut self, text: &str) {
        self.text = text.to_string();
        self.cursor = self.len();
    }

    /// Takes the whole text, multi-line pastes included.
    pub fn insert(&mut self, s: &str) {
        let at = self.byte(self.cursor);
        self.text.insert_str(at, s);
        self.cursor += s.chars().count();
    }

    pub fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            let at = self.byte(self.cursor);
            self.text.remove(at);
        }
    }

    pub fn delete(&mut self) {
        if self.cursor < self.len() {
            let at = self.byte(self.cursor);
            self.text.remove(at);
        }
    }

    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.len());
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.len();
    }

    pub fn kill_to_start(&mut self) {
        let at = self.byte(self.cursor);
        self.text.drain(..at);
        self.cursor = 0;
    }

    pub fn kill_to_end(&mut self) {
        let at = self.byte(self.cursor);
        self.text.truncate(at);
    }

    pub fn kill_word(&mut self) {
        let chars: Vec<char> = self.text.chars().collect();
        let mut start = self.cursor;
        while start > 0 && chars[start - 1].is_whitespace() {
            start -= 1;
        }
        while start > 0 && !chars[start - 1].is_whitespace() {
            start -= 1;
        }
        let (from, to) = (self.byte(start), self.byte(self.cursor));
        self.text.drain(from..to);
        self.cursor = start;
    }

    /// Empties the line and returns it trimmed, remembering it for recall.
    pub fn submit(&mut self) -> String {
        let text = std::mem::take(&mut self.text).trim().to_string();
        self.cursor = 0;
        if !text.is_empty() && self.history.last() != Some(&text) {
            self.history.push(text.clone());
        }
        self.pos = None;
        text
    }

    /// −1 walks back through history, +1 forward; past the newest the draft returns.
    pub fn recall(&mut self, delta: isize) {
        if self.history.is_empty() {
            return;
        }
        let pos = match self.pos {
            None if delta > 0 => return,
            None => {
                self.draft = self.text.clone();
                self.history.len() as isize - 1
            }
            Some(p) => p as isize + delta,
        };
        if pos >= self.history.len() as isize {
            self.pos = None;
            let draft = std::mem::take(&mut self.draft);
            self.set(&draft);
        } else {
            let pos = pos.max(0) as usize;
            self.pos = Some(pos);
            let entry = self.history[pos].clone();
            self.set(&entry);
        }
    }

    /// The ghost completion for a slash command, like Textual's `SuggestFromList`.
    pub fn suggestion<'a>(&self, commands: &[&'a str]) -> Option<&'a str> {
        if !self.text.starts_with('/') {
            return None;
        }
        let typed = self.text.to_lowercase();
        commands.iter().copied().find(|c| c.len() > typed.len() && c.to_lowercase().starts_with(&typed))
    }

    pub fn accept_suggestion(&mut self, commands: &[&str]) -> bool {
        match self.suggestion(commands) {
            Some(s) => {
                self.set(s);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(s: &str) -> Prompt {
        let mut p = Prompt::default();
        p.insert(s);
        p
    }

    #[test]
    fn editing_respects_multibyte_cursor() {
        let mut p = typed("café");
        p.left();
        p.insert("x");
        assert_eq!(p.text(), "cafxé");
        p.end();
        p.backspace();
        p.home();
        p.delete();
        assert_eq!(p.text(), "afx");
    }

    #[test]
    fn kills_like_readline() {
        let mut p = typed("find the note");
        p.kill_word();
        assert_eq!(p.text(), "find the ");
        p.left();
        p.left();
        p.kill_to_end();
        assert_eq!(p.text(), "find th");
        p.kill_to_start();
        assert_eq!((p.text(), p.cursor()), ("", 0));
    }

    #[test]
    fn history_walks_back_and_returns_the_draft() {
        let mut p = Prompt::default();
        for line in ["one", "two", "two", "  three "] {
            p.insert(line);
            p.submit();
        }
        p.insert("half");
        p.recall(-1);
        assert_eq!(p.text(), "three");
        p.recall(-1);
        p.recall(-1);
        p.recall(-1);
        assert_eq!(p.text(), "one", "consecutive duplicates are stored once, and the oldest is sticky");
        p.recall(1);
        assert_eq!(p.text(), "two");
        p.recall(1);
        p.recall(1);
        assert_eq!((p.text(), p.cursor()), ("half", 4));
    }

    #[test]
    fn down_without_recall_does_nothing() {
        let mut p = typed("x");
        p.submit();
        p.insert("draft");
        p.recall(1);
        assert_eq!(p.text(), "draft");
    }

    #[test]
    fn slash_commands_complete_on_tab() {
        let cmds = ["/help", "/new", "/notebook", "/quit"];
        let mut p = typed("/NOT");
        assert_eq!(p.suggestion(&cmds), Some("/notebook"));
        assert!(p.accept_suggestion(&cmds));
        assert_eq!(p.text(), "/notebook");
        assert_eq!(p.suggestion(&cmds), None, "complete already");
        assert_eq!(typed("no").suggestion(&cmds), None);
    }
}
