//! The interactive session on the screen: welcome text, input box, and answers.

use std::collections::VecDeque;
use std::io::{Stdout, Write, stdout};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crossterm::cursor::{Hide, MoveTo, MoveToColumn, MoveUp, Show};
use crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEventKind, KeyModifiers,
};
use crossterm::style::{Attribute, Color, Print, ResetColor, SetAttribute, SetForegroundColor};
use crossterm::terminal::{self, Clear, ClearType};
use crossterm::{execute, queue};
use nexa::{GRAMMAR_VERSION, Options, PARSER_VERSION, check, format, parse, printable, render};

use crate::editor::{Action, Editor, Suggestion, Suggestions, wrap};
use crate::session::{Answer, Reply, SHOWN_ELEMENTS, Session, is_incomplete};

struct CommandInfo {
    name: &'static str,
    /// What follows the name, or nothing.
    argument: &'static str,
    description: &'static str,
}

const fn command(
    name: &'static str,
    argument: &'static str,
    description: &'static str,
) -> CommandInfo {
    CommandInfo {
        name,
        argument,
        description,
    }
}

const COMMANDS: &[CommandInfo] = &[
    command("/help", "", "Show commands and examples"),
    command("/run", "FILE", "Run a program"),
    command("/check", "FILE", "Look for errors without running"),
    command("/fmt", "FILE", "Rewrite a file in the standard style"),
    command(
        "/load",
        "FILE",
        "Add the functions of a file to this session",
    ),
    command("/list", "", "Show everything defined in this session"),
    command("/type", "EXPRESSION", "Show a type without running"),
    command("/save", "FILE", "Write this session to a new program"),
    command("/clear", "", "Forget all definitions and clear the screen"),
    command("/exit", "", "Leave"),
];

const SHORTCUTS: &str = "\
Enter              run the input
Shift+Enter, \\     new line (also Ctrl+J); open brackets do this on their own
Tab                complete a name, command, or file
Up, Down           earlier inputs
Esc                clear the input, or stop a running program
Ctrl+L             clear the screen
Ctrl+C twice       leave (or Ctrl+D)";

const EXAMPLES: &str = "\
1000.0 * 1.05                              an expression
let rate = 0.05                            a variable; define it again to change it
fn grow(x: F64, r: F64) -> F64 { x * (1.0 + r) }   a function
grow(1000.0, rate)                         a call";

const MENU_ROWS: usize = 10;

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Plain,
    Dim,
    Accent,
    Strong,
    Error,
}
use Tone::{Accent, Dim, Error, Plain, Strong};

type Line = Vec<(Tone, String)>;

fn line(tone: Tone, text: impl Into<String>) -> Line {
    vec![(tone, text.into())]
}

/// Draws below what is already on the screen, so the scrollback stays usable.
struct Screen {
    out: Stdout,
    color: bool,
    /// Rows between the top of the input box and the cursor, while it is drawn.
    above: Option<usize>,
}

/// Restores the terminal, whatever ends the session.
struct RawMode;

impl RawMode {
    fn start() -> std::io::Result<Self> {
        terminal::enable_raw_mode()?;
        // Older Windows consoles do not know this; `Keys::is_pasting` covers them.
        let _ = execute!(stdout(), EnableBracketedPaste);
        Ok(RawMode)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = execute!(stdout(), DisableBracketedPaste);
        let _ = execute!(stdout(), ResetColor, Show);
        let _ = terminal::disable_raw_mode();
    }
}

impl Screen {
    /// One column stays free, so that a full row never wraps by itself.
    fn size() -> (usize, usize) {
        let (columns, rows) = terminal::size().unwrap_or((80, 24));
        (usize::from(columns).max(21) - 1, usize::from(rows).max(8))
    }

    fn put(&mut self, line: &Line) -> std::io::Result<()> {
        for (tone, text) in line {
            if self.color {
                match tone {
                    Plain => {}
                    Dim => queue!(self.out, SetForegroundColor(Color::DarkGrey))?,
                    Accent => queue!(self.out, SetForegroundColor(Color::Cyan))?,
                    Strong => queue!(self.out, SetAttribute(Attribute::Bold))?,
                    Error => queue!(self.out, SetForegroundColor(Color::Red))?,
                }
            }
            queue!(self.out, Print(text))?;
            if self.color && *tone != Plain {
                queue!(self.out, SetAttribute(Attribute::Reset), ResetColor)?;
            }
        }
        Ok(())
    }

    /// Prints finished lines, which then stay on the screen.
    fn say(&mut self, lines: &[Line]) -> std::io::Result<()> {
        self.erase()?;
        for line in lines {
            self.put(line)?;
            queue!(self.out, Print("\r\n"))?;
        }
        self.out.flush()
    }

    fn erase(&mut self) -> std::io::Result<()> {
        if let Some(above) = self.above.take() {
            if above > 0 {
                queue!(self.out, MoveUp(above as u16))?;
            }
            queue!(self.out, MoveToColumn(0), Clear(ClearType::FromCursorDown))?;
        }
        Ok(())
    }

    /// Draws temporary lines and puts the cursor into one of them.
    fn draw(&mut self, lines: &[Line], cursor: (usize, usize)) -> std::io::Result<()> {
        queue!(self.out, Hide)?;
        self.erase()?;
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                queue!(self.out, Print("\r\n"))?;
            }
            self.put(line)?;
        }
        let below = lines.len() - 1 - cursor.0;
        if below > 0 {
            queue!(self.out, MoveUp(below as u16))?;
        }
        queue!(self.out, MoveToColumn(cursor.1 as u16), Show)?;
        self.above = Some(cursor.0);
        self.out.flush()
    }

    fn clear(&mut self) -> std::io::Result<()> {
        self.above = None;
        execute!(self.out, Clear(ClearType::All), MoveTo(0, 0))
    }
}

/// Key presses, with some put back for later.
#[derive(Default)]
struct Keys {
    waiting: VecDeque<Event>,
}

impl Keys {
    fn next(&mut self) -> std::io::Result<Event> {
        match self.waiting.pop_front() {
            Some(event) => Ok(event),
            None => event::read(),
        }
    }

    /// Whether more input follows at once, as when text is pasted. Windows sends
    /// pasted text as ordinary keys, and a pasted line end must not submit.
    fn is_pasting(&mut self) -> std::io::Result<bool> {
        while event::poll(Duration::from_millis(2))? {
            let event = event::read()?;
            let pressed = matches!(&event, Event::Key(k) if k.kind != KeyEventKind::Release);
            self.waiting.push_back(event);
            if pressed {
                return Ok(true);
            }
        }
        let pressed = |e: &Event| matches!(e, Event::Key(k) if k.kind != KeyEventKind::Release);
        Ok(self.waiting.iter().any(pressed))
    }
}

/// Runs the session and returns the exit code.
pub fn run() -> std::io::Result<u8> {
    let _raw = RawMode::start()?;
    let mut ui = Ui {
        screen: Screen {
            out: stdout(),
            color: std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty()),
            above: None,
        },
        keys: Keys::default(),
        session: Session::default(),
        editor: Editor::default(),
        hint: None,
    };
    ui.screen.say(&welcome())?;
    ui.interact()?;
    Ok(0)
}

struct Ui {
    screen: Screen,
    keys: Keys,
    session: Session,
    editor: Editor,
    /// Replaces the usual line below the box once.
    hint: Option<&'static str>,
}

fn welcome() -> Vec<Line> {
    let folder = std::env::current_dir().unwrap_or_default();
    let folder = printable(&folder.to_string_lossy());
    let title = format!("NEXA {PARSER_VERSION}");
    let rows = [
        (
            Strong,
            title.clone(),
            format!("  grammar {GRAMMAR_VERSION}"),
        ),
        (Plain, String::new(), String::new()),
        (
            Plain,
            "Type an expression, or / for commands.".into(),
            String::new(),
        ),
        (Dim, folder, String::new()),
    ];
    let limit = Screen::size().0.saturating_sub(6).max(10);
    let length = |r: &(Tone, String, String)| r.1.chars().count() + r.2.chars().count();
    let inner = rows
        .iter()
        .map(length)
        .max()
        .unwrap_or(0)
        .clamp(44.min(limit), limit);
    let edge = "─".repeat(inner + 4);
    let mut lines = vec![line(Accent, format!("╭{edge}╮"))];
    for (tone, text, more) in rows {
        let text: String = text.chars().take(inner).collect();
        let room = inner - text.chars().count();
        let more: String = more.chars().take(room).collect();
        let gap = " ".repeat(room - more.chars().count());
        lines.push(vec![
            (Accent, "│  ".into()),
            (tone, text),
            (Dim, more),
            (Accent, format!("{gap}  │")),
        ]);
    }
    lines.push(line(Accent, format!("╰{edge}╯")));
    lines.push(Line::new());
    lines
}

impl Ui {
    fn interact(&mut self) -> std::io::Result<()> {
        let mut interrupted = false;
        loop {
            self.draw_box()?;
            // Releasing a key, for example, changes nothing and keeps the hint.
            let mut action = Action::Nothing;
            while action == Action::Nothing {
                action = self.next_action()?;
            }
            let again = std::mem::take(&mut interrupted);
            match action {
                Action::Draw | Action::Nothing => {}
                Action::Submit(text) => {
                    if !self.submit(&text)? {
                        return Ok(());
                    }
                }
                Action::CompleteName => self.complete_name(),
                Action::Shortcuts => self.screen.say(&block(SHORTCUTS))?,
                Action::ClearScreen => {
                    self.screen.clear()?;
                    self.screen.say(&welcome())?;
                }
                Action::Interrupt if again => break,
                Action::Interrupt => {
                    interrupted = true;
                    self.hint = Some("Press Ctrl+C again to leave");
                }
                Action::Exit => break,
            }
        }
        self.screen.say(&[])
    }

    fn next_action(&mut self) -> std::io::Result<Action> {
        let key = match self.keys.next()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => key,
            Event::Paste(text) => {
                self.editor.paste(&text);
                return Ok(self.changed(Action::Draw));
            }
            Event::Resize(..) => return Ok(Action::Draw),
            _ => return Ok(Action::Nothing),
        };
        if key.code == KeyCode::Enter && key.modifiers.is_empty() && self.keys.is_pasting()? {
            self.editor.new_line();
            return Ok(self.changed(Action::Draw));
        }
        let action = self.editor.key(key, is_incomplete);
        Ok(match key.code {
            // Moving through the menu must not rebuild it.
            KeyCode::Up | KeyCode::Down if !self.editor.suggestions.items.is_empty() => action,
            _ => self.changed(action),
        })
    }

    fn changed(&mut self, action: Action) -> Action {
        self.editor.suggestions = suggest(&self.editor.text());
        self.editor.selected = 0;
        action
    }

    fn draw_box(&mut self) -> std::io::Result<()> {
        let (columns, rows) = Screen::size();
        let hint = self.hint.take();
        let (lines, cursor) = input_box(&self.editor, columns, rows, hint);
        self.screen.draw(&lines, cursor)
    }

    /// Completes the name before the cursor as far as it is unambiguous.
    fn complete_name(&mut self) {
        let before: Vec<char> = self
            .editor
            .text()
            .chars()
            .take(self.editor.cursor())
            .collect();
        let word = |c: &char| c.is_alphanumeric() || *c == '_';
        let from = before.iter().rposition(|c| !word(c)).map_or(0, |i| i + 1);
        let typed: String = before[from..].iter().collect();
        if typed.is_empty() {
            return;
        }
        const WORDS: &[&str] = &[
            "return",
            "false",
            "Bool",
            "I64",
            "F64",
            "String",
            "Unit",
            "else",
            "true",
            "for",
            "let",
            "not",
            "and",
            "var",
            "Array",
            "length",
            "push",
            "repeat",
            "sum",
            "to_f64",
            "record",
            "enum",
            "match",
            "Some",
            "None",
            "Ok",
            "Err",
            "Option",
            "Result",
            "present",
            "count_missing",
            "fill_missing",
            "value_or",
            "unit",
            "currency",
            "Quantity",
            "Currency",
            "Probability",
            "Date",
            "ExchangeRate",
            "convert",
            "Matrix",
            "column",
            "row_count",
            "column_count",
            "multiply",
            "abs",
            "sqrt",
            "exp",
            "log",
            "power",
            "floor",
            "ceiling",
            "round",
            "to_i64",
            "is_nan",
            "transpose",
            "least_squares",
            "inverse",
        ];
        let names = self.session.names().chain(WORDS.iter().copied());
        let fitting: Vec<_> = names.filter(|n| n.starts_with(&typed)).collect();
        if let Some(common) = common_prefix(&fitting) {
            self.editor.replace_before_cursor(from, &common);
        }
    }

    /// Handles one input. Returns whether the session goes on.
    fn submit(&mut self, text: &str) -> std::io::Result<bool> {
        let mut echo = Vec::new();
        for (i, row) in text.lines().enumerate() {
            let mark = if i == 0 { "> " } else { "  " };
            echo.push(vec![(Accent, mark.to_string()), (Dim, printable(row))]);
        }
        self.screen.say(&echo)?;
        let Some(command) = text.trim().strip_prefix('/') else {
            let answer = self.work(|session, cancel| session.evaluate(text, cancel))?;
            return self.answer(answer);
        };
        let (name, argument) = match command.split_once(char::is_whitespace) {
            Some((name, argument)) => (name, argument.trim()),
            None => (command, ""),
        };
        let known = COMMANDS.iter().find(|c| c.name[1..] == *name);
        let Some(known) = known else {
            let message = format!(
                "error: unknown command /{}\nType / to see all commands.",
                printable(name)
            );
            return self.answer(Err(message));
        };
        if argument.is_empty() != known.argument.is_empty() {
            let usage = format!("{} {}", known.name, known.argument);
            return self.answer(Err(format!("error: use {}", usage.trim())));
        }
        match name {
            "exit" => return Ok(false),
            "clear" => {
                self.session = Session::default();
                self.screen.clear()?;
                self.screen.say(&welcome())?;
                return Ok(true);
            }
            "help" => {
                self.screen.say(&help())?;
                return Ok(true);
            }
            "list" if self.session.is_empty() => {
                return self.answer(Ok(vec![Reply::Note("nothing is defined yet".into())]));
            }
            "list" => {
                let text = self.session.listing();
                self.screen.say(&block(&text))?;
                return Ok(true);
            }
            _ => {}
        }
        let answer = match name {
            "type" => self
                .session
                .type_of(argument)
                .map(|t| vec![Reply::Note(t.to_string())]),
            "save" => save(&self.session, argument),
            _ => match std::fs::read(argument) {
                Err(e) => Err(format!("error: cannot read {}: {e}", printable(argument))),
                Ok(source) => {
                    self.work(|session, cancel| on_file(name, session, argument, &source, cancel))?
                }
            },
        };
        self.answer(answer)
    }

    fn answer(&mut self, answer: Answer) -> std::io::Result<bool> {
        let mut lines = Vec::new();
        match answer {
            Ok(replies) => {
                for reply in replies {
                    lines.push(match reply {
                        Reply::Value(value, of) => vec![
                            (Dim, "  └ ".into()),
                            (Strong, value),
                            (Dim, format!("  {of}")),
                        ],
                        Reply::Note(note) => vec![(Dim, "  └ ".into()), (Plain, printable(&note))],
                    });
                }
            }
            Err(text) => {
                for (i, row) in text.lines().enumerate() {
                    let marks = row
                        .trim_start()
                        .trim_start_matches(['|', ' '])
                        .starts_with('^');
                    let tone = if i == 0 || marks { Error } else { Plain };
                    let lead = if i == 0 { "  └ " } else { "    " };
                    lines.push(vec![(Dim, lead.into()), (tone, row.to_string())]);
                }
            }
        }
        lines.push(Line::new());
        self.screen.say(&lines)?;
        Ok(true)
    }

    /// Works on another thread, so that Esc and Ctrl+C can stop a long run.
    fn work(
        &mut self,
        task: impl FnOnce(&mut Session, &AtomicBool) -> Answer + Send,
    ) -> std::io::Result<Answer> {
        let cancel = AtomicBool::new(false);
        let start = Instant::now();
        let (session, screen, keys) = (&mut self.session, &mut self.screen, &mut self.keys);
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| task(session, &cancel));
            let mut watch = || -> std::io::Result<()> {
                while !worker.is_finished() {
                    let quick = start.elapsed() < Duration::from_millis(250);
                    let wait = Duration::from_millis(if quick { 2 } else { 100 });
                    if !quick {
                        let text =
                            format!("* Running... {}s  (Esc to stop)", start.elapsed().as_secs());
                        screen.draw(&[line(Accent, text)], (0, 0))?;
                    }
                    if !event::poll(wait)? {
                        continue;
                    }
                    let event = event::read()?;
                    let stop = matches!(&event, Event::Key(k) if k.kind != KeyEventKind::Release
                        && (k.code == KeyCode::Esc || k.code == KeyCode::Char('c')
                            && k.modifiers.contains(KeyModifiers::CONTROL)));
                    match stop {
                        true => cancel.store(true, Ordering::Relaxed),
                        false => keys.waiting.push_back(event),
                    }
                }
                Ok(())
            };
            let watched = watch();
            if watched.is_err() {
                cancel.store(true, Ordering::Relaxed);
            }
            let answer = worker.join().unwrap_or_else(|_| {
                Err("error: the session failed; this is a defect in NEXA\n".into())
            });
            watched.map(|()| answer)
        })
    }
}

fn block(text: &str) -> Vec<Line> {
    let rows = text.lines().map(|l| line(Plain, format!("  {l}")));
    rows.chain([Line::new()]).collect()
}

fn help() -> Vec<Line> {
    let mut lines = vec![line(Strong, "  Commands")];
    for c in COMMANDS {
        let name = format!("{} {}", c.name, c.argument);
        lines.push(vec![
            (Accent, format!("  {name:<19}")),
            (Plain, c.description.into()),
        ]);
    }
    lines.extend([Line::new(), line(Strong, "  Keys")]);
    lines.extend(block(SHORTCUTS));
    lines.push(line(Strong, "  Examples"));
    lines.extend(block(EXAMPLES));
    lines
}

fn on_file(
    command: &str,
    session: &mut Session,
    file: &str,
    source: &[u8],
    cancel: &AtomicBool,
) -> Answer {
    let options = Options {
        cancel: Some(cancel),
        ..Options::default()
    };
    let note = |text: String| vec![Reply::Note(text)];
    let result = match command {
        "load" => return session.load(file, source),
        "run" => nexa::execute_typed(source, &options).map(|(value, of)| {
            let shown = value.show(&of, SHOWN_ELEMENTS);
            vec![Reply::Value(shown, of.to_string())]
        }),
        "check" => parse(source, &options)
            .and_then(|module| check(&module))
            .map(|_| note("no errors".into())),
        _ => match format(source, &options) {
            Ok(text) if text.as_bytes() == source => {
                Ok(note("already in the standard style".into()))
            }
            Ok(text) => {
                let written = crate::replace(Path::new(file), &text);
                return written
                    .map(|()| note(format!("formatted {file}")))
                    .map_err(|e| format!("error: cannot write {}: {e}", printable(file)));
            }
            Err(d) => Err(d),
        },
    };
    result.map_err(|d| render(&d, file, source))
}

fn save(session: &Session, file: &str) -> Answer {
    let mut path = std::path::PathBuf::from(file);
    if path.extension().is_none() {
        path.set_extension("nx");
    }
    let text = session.program()?;
    let shown = printable(&path.to_string_lossy());
    // Never replaces a file.
    let created = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut f| f.write_all(text.as_bytes()));
    match created {
        Ok(()) => {
            let mut replies = vec![Reply::Note(format!("saved as {shown}"))];
            if session.loses_variables() {
                let why = "the variables were not saved, because the session has its own main";
                replies.push(Reply::Note(why.into()));
            }
            Ok(replies)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(format!(
            "error: {shown} already exists; choose another name"
        )),
        Err(e) => Err(format!("error: cannot write {shown}: {e}")),
    }
}

fn common_prefix(names: &[&str]) -> Option<String> {
    let first = names.first()?;
    let shared = |i: usize, c: char| names.iter().all(|n| n.chars().nth(i) == Some(c));
    let common = first
        .chars()
        .enumerate()
        .take_while(|(i, c)| shared(*i, *c));
    Some(common.map(|(_, c)| c).collect())
}

/// Commands for `/...`, and files for a command that takes one.
fn suggest(text: &str) -> Suggestions {
    if !text.starts_with('/') || text.contains('\n') {
        return Suggestions::default();
    }
    let Some((name, argument)) = text.split_once(' ') else {
        let fitting = COMMANDS.iter().filter(|c| c.name.starts_with(text));
        let items = fitting.map(|c| Suggestion {
            text: match c.argument {
                "" => c.name.to_string(),
                _ => format!("{} ", c.name),
            },
            description: c.description.to_string(),
            complete: c.argument.is_empty(),
        });
        return Suggestions {
            from: 0,
            items: items.collect(),
        };
    };
    let known = COMMANDS.iter().find(|c| c.name == name);
    if known.is_none_or(|c| c.argument != "FILE" || name == "/save") {
        return Suggestions::default();
    }
    Suggestions {
        from: name.chars().count() + 1,
        items: files(argument),
    }
}

/// NEXA files and folders that start with what was typed.
fn files(typed: &str) -> Vec<Suggestion> {
    let split = typed
        .rfind(['/', std::path::MAIN_SEPARATOR])
        .map_or(0, |i| i + 1);
    let (folder, start) = typed.split_at(split);
    let place = if folder.is_empty() { "." } else { folder };
    let Ok(entries) = std::fs::read_dir(place) else {
        return Vec::new();
    };
    let start = start.to_lowercase();
    let mut found = Vec::new();
    for entry in entries.flatten() {
        // Names that cannot be shown safely cannot be suggested.
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let hidden = name.starts_with('.') || printable(&name) != name;
        if hidden || !name.to_lowercase().starts_with(&start) {
            continue;
        }
        let is_folder = entry.path().is_dir();
        if is_folder {
            found.push((true, format!("{folder}{name}/")));
        } else if name.ends_with(".nx") {
            found.push((false, format!("{folder}{name}")));
        }
    }
    found.sort();
    let items = found.into_iter().map(|(is_folder, text)| Suggestion {
        text,
        description: if is_folder { "folder" } else { "" }.to_string(),
        complete: !is_folder,
    });
    items.collect()
}

/// The rows of the input box, and the row and column of the cursor.
fn input_box(
    editor: &Editor,
    columns: usize,
    rows: usize,
    hint: Option<&str>,
) -> (Vec<Line>, (usize, usize)) {
    let (text, (row, column)) = wrap(&editor.text(), editor.cursor(), columns - 2);
    let items = &editor.suggestions.items;
    let menu = items.len().min(MENU_ROWS).min(rows / 2);
    // Leave one row of the screen for what is above the box.
    let visible = text.len().min(rows.saturating_sub(4 + menu.max(1)).max(1));
    let first = (row + 1).saturating_sub(visible);

    let rule = || line(Dim, "─".repeat(columns));
    let mut lines = vec![rule()];
    for (i, part) in text.iter().enumerate().skip(first).take(visible) {
        let mark = match i {
            0 => "> ",
            _ if i == first => "^ ",
            _ => "  ",
        };
        lines.push(vec![(Accent, mark.into()), (Plain, printable(part))]);
    }
    lines.push(rule());

    let cut = |text: String| text.chars().take(columns).collect::<String>();
    if menu == 0 {
        let usual = "  ? for shortcuts   / for commands";
        let hint = hint.map(|h| format!("  {h}"));
        lines.push(line(Dim, cut(hint.unwrap_or_else(|| usual.into()))));
    }
    let top = (editor.selected + 1).saturating_sub(menu);
    let longest = items.iter().map(|s| s.text.chars().count()).max();
    let longest = longest.unwrap_or(0).min(columns / 2);
    for (i, item) in items.iter().enumerate().skip(top).take(menu) {
        let chosen = i == editor.selected;
        let mark = if chosen { "> " } else { "  " };
        let text = cut(format!(
            "{mark}{:<longest$}  {}",
            item.text, item.description
        ));
        lines.push(line(if chosen { Accent } else { Dim }, text));
    }
    (lines, (1 + row - first, 2 + column))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEvent;

    fn texts(lines: &[Line]) -> Vec<String> {
        let text = |l: &Line| l.iter().map(|(_, t)| t.as_str()).collect();
        lines.iter().map(text).collect()
    }

    fn editor(text: &str) -> Editor {
        let mut editor = Editor::default();
        editor.paste(text);
        editor.suggestions = suggest(text);
        editor
    }

    #[test]
    fn the_box_shows_text_and_hint() {
        let (lines, cursor) = input_box(&editor("1 + 2"), 20, 24, None);
        let rule = "─".repeat(20);
        assert_eq!(
            texts(&lines),
            [&*rule, "> 1 + 2", &rule, "  ? for shortcuts   "]
        );
        assert_eq!(cursor, (1, 7));
    }

    #[test]
    fn the_box_never_exceeds_the_screen() {
        for text in [
            "",
            "/",
            "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl",
            &"x".repeat(500),
        ] {
            for (columns, rows) in [(20, 8), (40, 12), (120, 50)] {
                let (lines, cursor) = input_box(&editor(text), columns, rows, None);
                assert!(lines.len() < rows, "{} of {rows} for {text}", lines.len());
                assert!(texts(&lines).iter().all(|l| l.chars().count() <= columns));
                assert!(cursor.0 < lines.len() && cursor.1 <= columns);
            }
        }
    }

    #[test]
    fn the_menu_scrolls_with_the_selection() {
        let mut e = editor("/");
        e.selected = COMMANDS.len() - 1;
        let (lines, _) = input_box(&e, 80, 24, None);
        let last = texts(&lines).pop().unwrap();
        assert!(last.starts_with("> /exit"), "{last}");
        assert_eq!(lines.len(), 3 + MENU_ROWS);
    }

    #[test]
    fn commands_and_files_are_suggested() {
        let names = |text: &str| -> Vec<String> {
            suggest(text).items.into_iter().map(|s| s.text).collect()
        };
        assert_eq!(names("/l"), ["/load ", "/list"]);
        assert_eq!(names("/").len(), COMMANDS.len());
        assert!(names("1 / 2").is_empty() && names("/save a").is_empty());
        assert!(names("/type a").is_empty() && names("/nothing a").is_empty());
        let examples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/mvp/");
        let found = names(&format!("/run {examples}AR"));
        assert_eq!(found, [format!("{examples}arithmetic.nx")]);
        let folder = names(&format!("/run {}", examples.strip_suffix("vp/").unwrap()));
        assert_eq!(folder, [examples]);
    }

    #[test]
    fn choosing_a_file_runs_it() {
        let examples = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/mvp/");
        let mut e = editor(&format!("/run {examples}cl"));
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        let expected = format!("/run {examples}clamp.nx");
        assert_eq!(e.key(enter, is_incomplete), Action::Submit(expected));
    }

    #[test]
    fn names_complete_to_their_common_start() {
        assert_eq!(common_prefix(&["balance", "bar"]), Some("ba".into()));
        assert_eq!(common_prefix(&["é1", "é2"]), Some("é".into()));
        assert_eq!(common_prefix(&[]), None);
    }

    #[test]
    fn the_examples_in_the_help_work() {
        let mut session = Session::default();
        let cancel = AtomicBool::new(false);
        for row in EXAMPLES.lines() {
            let input = row.split("   ").next().unwrap();
            if let Err(e) = session.evaluate(input, &cancel) {
                panic!("{e}");
            }
        }
    }

    #[test]
    fn the_welcome_box_is_even() {
        let lines = texts(&welcome());
        let widths: Vec<_> = lines.iter().map(|l| l.chars().count()).collect();
        let boxed = &widths[..widths.len() - 1];
        assert!(boxed.iter().all(|w| *w == boxed[0]), "{lines:?}");
    }
}
