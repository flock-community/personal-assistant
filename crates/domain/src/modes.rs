//! The Modes (ADR 0042, ADR 0043): how the assistant answers a Message from the user. Each Mode carries the Stance
//! the System Framing holds while a Session is in it. The user manages the Modes in the client: they edit any Mode,
//! add their own, retire one they no longer use, and choose the Mode a new Session and a Voice note start in.

use std::collections::HashSet;
use std::fmt;

use crate::model::Session;

/// Names a Mode. A built-in Mode is named by its code, such as `PLAN`; a Mode the user added by an id the client
/// minted. Messages store it, so a Mode is never deleted, only retired.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModeId(pub String);

impl ModeId {
    /// A Message sent without a Mode carries this until the Session service gives it the Session's default.
    pub fn unspecified() -> Self {
        Self(String::new())
    }
}

impl fmt::Display for ModeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<Mode> for ModeId {
    fn from(mode: Mode) -> Self {
        mode.id()
    }
}

/// The Modes the assistant comes with. The user can change each of them and reset it to these defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    #[default]
    Sparring,
    Braindump,
    Answer,
    Plan,
    Decide,
    Reflect,
}

impl Mode {
    pub const ALL: [Mode; 6] =
        [Mode::Sparring, Mode::Braindump, Mode::Answer, Mode::Plan, Mode::Decide, Mode::Reflect];

    /// The name on the wire and in the store.
    pub fn code(self) -> &'static str {
        match self {
            Mode::Sparring => "SPARRING",
            Mode::Braindump => "BRAINDUMP",
            Mode::Answer => "ANSWER",
            Mode::Plan => "PLAN",
            Mode::Decide => "DECIDE",
            Mode::Reflect => "REFLECT",
        }
    }

    pub fn id(self) -> ModeId {
        ModeId(self.code().to_string())
    }

    pub fn from_code(code: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|mode| mode.code() == code)
    }

    /// The Mode as the assistant comes with it.
    pub fn definition(self) -> ModeDefinition {
        let (name, symbol, description, command) = match self {
            Mode::Sparring => ("Sparring", "›", "Questions and pushes back", "spar"),
            Mode::Braindump => ("Braindump", "≡", "Lists your thoughts back, adds nothing", "dump"),
            Mode::Answer => ("Answer", "?", "Answers directly, no pushback", "answer"),
            Mode::Plan => ("Plan", "→", "Turns a goal into steps", "plan"),
            Mode::Decide => ("Decide", "⇆", "Weighs options, you pick one", "decide"),
            Mode::Reflect => ("Reflect", "~", "Listens and mirrors back", "reflect"),
        };
        ModeDefinition {
            id: self.id(),
            name: name.into(),
            symbol: symbol.into(),
            description: description.into(),
            command: command.into(),
            prompt: self.default_prompt().into(),
            retired: !self.in_menu_at_first(),
        }
    }

    /// Sparring and Braindump, where a new Session and a Voice note start; the user switches the others on.
    pub fn in_menu_at_first(self) -> bool {
        matches!(self, Mode::Sparring | Mode::Braindump)
    }

    /// The Stance the assistant comes with for this Mode.
    pub fn default_prompt(self) -> &'static str {
        match self {
            Mode::Sparring => SPARRING_PROMPT,
            Mode::Braindump => BRAINDUMP_PROMPT,
            Mode::Answer => ANSWER_PROMPT,
            Mode::Plan => PLAN_PROMPT,
            Mode::Decide => DECIDE_PROMPT,
            Mode::Reflect => REFLECT_PROMPT,
        }
        .trim_end()
    }
}

const SPARRING_PROMPT: &str = include_str!("../framing/sparring-instructions.md");
const BRAINDUMP_PROMPT: &str = include_str!("../framing/braindump-instructions.md");
const ANSWER_PROMPT: &str = include_str!("../framing/answer-instructions.md");
const PLAN_PROMPT: &str = include_str!("../framing/plan-instructions.md");
const DECIDE_PROMPT: &str = include_str!("../framing/decide-instructions.md");
const REFLECT_PROMPT: &str = include_str!("../framing/reflect-instructions.md");

/// One Mode as the user set it up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeDefinition {
    pub id: ModeId,
    pub name: String,
    /// Replaces the prompt symbol in the composer.
    pub symbol: String,
    /// What the assistant does in it, for the menu.
    pub description: String,
    /// The slash command that switches to it, without the slash.
    pub command: String,
    /// The Stance the System Framing holds while a Session is in this Mode.
    pub prompt: String,
    /// Retired: out of the menu, kept so the Messages sent in it keep their Mode.
    pub retired: bool,
}

impl ModeDefinition {
    pub fn built_in(&self) -> Option<Mode> {
        Mode::from_code(&self.id.0)
    }
}

/// Every Mode in menu order, and the Modes a new Session and a Voice note start in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeCatalog {
    pub modes: Vec<ModeDefinition>,
    pub session_default: ModeId,
    pub voice_note_default: ModeId,
}

impl Default for ModeCatalog {
    fn default() -> Self {
        Self {
            modes: Mode::ALL.into_iter().map(Mode::definition).collect(),
            session_default: Mode::Sparring.id(),
            voice_note_default: Mode::Braindump.id(),
        }
    }
}

/// A Mode change refused, naming the field, such as `modes[2].command`. Nothing is saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidMode {
    pub field: String,
}

pub const MAX_MODES: usize = 24;
pub const MAX_NAME_CHARS: usize = 24;
pub const MAX_SYMBOL_CHARS: usize = 2;
pub const MAX_DESCRIPTION_CHARS: usize = 80;
pub const MAX_COMMAND_CHARS: usize = 20;
pub const MAX_PROMPT_CHARS: usize = 2000;
const MAX_ID_CHARS: usize = 64;

/// Composer commands that are not a Mode's.
pub const RESERVED_COMMANDS: [&str; 1] = ["erase"];

impl ModeCatalog {
    /// A stored catalog with any built-in Mode it lacks added at the end, so a Mode a later version adds appears.
    pub fn with_built_ins(mut self) -> Self {
        for mode in Mode::ALL {
            if self.find(&mode.id()).is_none() {
                self.modes.push(mode.definition());
            }
        }
        self
    }

    pub fn find(&self, id: &ModeId) -> Option<&ModeDefinition> {
        self.modes.iter().find(|mode| &mode.id == id)
    }

    /// The Mode a Session in `id` is answered in: that Mode, unless it is retired or unknown, then the default for a
    /// new Session.
    pub fn in_use(&self, id: &ModeId) -> &ModeDefinition {
        self.find(id).filter(|mode| !mode.retired).unwrap_or_else(|| self.session_default())
    }

    pub fn session_default(&self) -> &ModeDefinition {
        self.find(&self.session_default)
            .or_else(|| self.modes.iter().find(|mode| !mode.retired))
            .expect("a catalog keeps at least one Mode in use")
    }

    /// The Mode a Message the user sent in `id` is stored in: `id` when the catalog has it, retired or not, else the
    /// default for a new Session. A capture sent from a device with an older catalog is never refused for its Mode.
    pub fn received(&self, id: &ModeId) -> ModeId {
        if self.find(id).is_some() { id.clone() } else { self.session_default().id.clone() }
    }

    /// The Mode a Session is in now: that of its last Message from the user, else the default for a new Session.
    pub fn of_session(&self, session: &Session) -> &ModeDefinition {
        session
            .user_messages()
            .last()
            .map_or_else(|| self.session_default(), |message| self.in_use(&message.mode))
    }

    /// Checks a catalog the user saves over `previous`: every Mode in `previous` is still there, the built-ins too,
    /// and each field is in range. The Stance's fit under the framing cap is checked by the caller.
    pub fn validate(&self, previous: &ModeCatalog) -> Result<(), InvalidMode> {
        let refuse = |field: String| Err(InvalidMode { field });
        if self.modes.is_empty() || self.modes.len() > MAX_MODES {
            return refuse("modes".into());
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        let mut commands = HashSet::new();
        for (index, mode) in self.modes.iter().enumerate() {
            let field = |name: &str| format!("modes[{index}].{name}");
            if !valid_id(&mode.id) || !ids.insert(mode.id.clone()) {
                return refuse(field("id"));
            }
            if !one_line(&mode.name, 1, MAX_NAME_CHARS) || !names.insert(mode.name.trim().to_lowercase()) {
                return refuse(field("name"));
            }
            let symbol = mode.symbol.trim();
            if symbol.is_empty()
                || symbol.chars().count() > MAX_SYMBOL_CHARS
                || symbol.chars().any(|c| c.is_whitespace() || c.is_control())
            {
                return refuse(field("symbol"));
            }
            if !one_line(&mode.description, 0, MAX_DESCRIPTION_CHARS) {
                return refuse(field("description"));
            }
            let command = mode.command.as_str();
            let command_ok = (1..=MAX_COMMAND_CHARS).contains(&command.len())
                && command.chars().all(|c| c.is_ascii_lowercase())
                && !RESERVED_COMMANDS.contains(&command);
            if !command_ok || (!mode.retired && !commands.insert(command)) {
                return refuse(field("command"));
            }
            let prompt = mode.prompt.trim();
            if prompt.is_empty()
                || prompt.chars().count() > MAX_PROMPT_CHARS
                || prompt.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            {
                return refuse(field("prompt"));
            }
        }
        if let Some(gone) = previous.modes.iter().position(|mode| !ids.contains(&mode.id)) {
            return refuse(format!("modes[{gone}].id"));
        }
        if Mode::ALL.iter().any(|mode| !ids.contains(&mode.id())) {
            return refuse("modes".into());
        }
        let usable = |id: &ModeId| self.find(id).is_some_and(|mode| !mode.retired);
        if !usable(&self.session_default) {
            return refuse("sessionDefault".into());
        }
        if !usable(&self.voice_note_default) {
            return refuse("voiceNoteDefault".into());
        }
        Ok(())
    }

    /// The catalog as it is stored: each text trimmed, so what the menu shows is what the Stance says.
    pub fn trimmed(mut self) -> Self {
        for mode in &mut self.modes {
            mode.name = mode.name.trim().to_string();
            mode.symbol = mode.symbol.trim().to_string();
            mode.description = mode.description.trim().to_string();
            mode.prompt = mode.prompt.trim().to_string();
        }
        self
    }
}

fn valid_id(id: &ModeId) -> bool {
    let id = id.0.as_str();
    Mode::from_code(id).is_some()
        || ((1..=MAX_ID_CHARS).contains(&id.len())
            && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
}

fn one_line(text: &str, min: usize, max: usize) -> bool {
    let chars = text.trim().chars().count();
    (min..=max).contains(&chars) && !text.chars().any(char::is_control)
}
