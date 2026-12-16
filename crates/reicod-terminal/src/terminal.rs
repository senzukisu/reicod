//! A shell running in a PTY, and what's on its screen.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, Once};

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::tty;
use alacritty_terminal::vte::ansi;
use alacritty_terminal::Term;

use crate::colors::{Palette, Rgb};

/// What the UI hears from a running terminal. Sent from the PTY thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalEvent {
    /// New output; redraw.
    Changed,
    Title(String),
    Bell,
    Exited,
}

#[derive(Debug, Clone)]
pub struct TerminalOptions {
    /// Program and arguments; `None` uses `default_shell()`.
    pub shell: Option<(String, Vec<String>)>,
    pub working_directory: Option<PathBuf>,
    pub columns: u16,
    pub lines: u16,
    /// Lines of history to keep.
    pub scrollback: usize,
    /// Cursor shape until a program sets its own.
    pub cursor: CursorShape,
}

/// PowerShell 7 if installed, else Windows PowerShell; `$SHELL` elsewhere.
pub fn default_shell() -> (String, Vec<String>) {
    if cfg!(windows) {
        let pwsh = std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|dir| dir.join("pwsh.exe").is_file())
        });
        let program = if pwsh { "pwsh.exe" } else { "powershell.exe" };
        (program.into(), vec!["-NoLogo".into()])
    } else {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
        (shell, Vec::new())
    }
}

#[derive(Clone, Copy)]
struct Size {
    columns: usize,
    lines: usize,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.columns
    }
}

/// Forwards terminal events to the UI and answers the terminal's own
/// requests (cursor position reports etc.) by writing back into the PTY.
#[derive(Clone)]
struct Listener {
    on_event: Arc<dyn Fn(TerminalEvent) + Send + Sync>,
    pty: Arc<Mutex<Option<EventLoopSender>>>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let event = match event {
            Event::Wakeup => TerminalEvent::Changed,
            Event::Title(title) => TerminalEvent::Title(title),
            Event::ResetTitle => TerminalEvent::Title(String::new()),
            Event::Bell => TerminalEvent::Bell,
            Event::Exit | Event::ChildExit(_) => TerminalEvent::Exited,
            Event::PtyWrite(text) => {
                if let Some(pty) = self.pty.lock().unwrap().as_ref() {
                    let _ = pty.send(Msg::Input(text.into_bytes().into()));
                }
                return;
            }
            _ => return,
        };
        (self.on_event)(event);
    }
}

pub struct Terminal {
    term: Arc<FairMutex<Term<Listener>>>,
    /// `None` for a headless terminal fed by hand (tests).
    pty: Option<EventLoopSender>,
    parser: Option<ansi::Processor>,
}

impl Terminal {
    /// Starts the shell. `on_event` is called from a background thread.
    pub fn spawn(
        options: TerminalOptions,
        on_event: impl Fn(TerminalEvent) + Send + Sync + 'static,
    ) -> std::io::Result<Self> {
        static ENV: Once = Once::new();
        ENV.call_once(tty::setup_env);

        let listener = Listener {
            on_event: Arc::new(on_event),
            pty: Arc::new(Mutex::new(None)),
        };
        let size = Size {
            columns: options.columns.max(2) as usize,
            lines: options.lines.max(1) as usize,
        };
        let config = Config {
            scrolling_history: options.scrollback,
            default_cursor_style: ansi::CursorStyle {
                shape: match options.cursor {
                    CursorShape::Beam => ansi::CursorShape::Beam,
                    CursorShape::Underline => ansi::CursorShape::Underline,
                    CursorShape::Block => ansi::CursorShape::Block,
                },
                blinking: false,
            },
            ..Config::default()
        };
        let term = Arc::new(FairMutex::new(Term::new(config, &size, listener.clone())));

        let (program, args) = options.shell.unwrap_or_else(default_shell);
        let pty_options = tty::Options {
            shell: Some(tty::Shell::new(program, args)),
            working_directory: options.working_directory,
            drain_on_exit: true,
            env: [("TERM_PROGRAM".to_owned(), "ReiCod".to_owned())].into(),
            #[cfg(windows)]
            escape_args: true,
        };
        let pty = tty::new(&pty_options, window_size(size), 0)?;
        let event_loop = EventLoop::new(term.clone(), listener.clone(), pty, true, false)?;
        let sender = event_loop.channel();
        *listener.pty.lock().unwrap() = Some(sender.clone());
        event_loop.spawn();

        Ok(Self {
            term,
            pty: Some(sender),
            parser: None,
        })
    }

    /// A terminal with no process behind it; feed it bytes with `feed`.
    pub fn headless(columns: u16, lines: u16) -> Self {
        let listener = Listener {
            on_event: Arc::new(|_| {}),
            pty: Arc::new(Mutex::new(None)),
        };
        let size = Size {
            columns: columns as usize,
            lines: lines as usize,
        };
        Self {
            term: Arc::new(FairMutex::new(Term::new(
                Config::default(),
                &size,
                listener,
            ))),
            pty: None,
            parser: Some(ansi::Processor::new()),
        }
    }

    /// Process output as if the shell printed it (headless terminals only).
    pub fn feed(&mut self, bytes: &[u8]) {
        if let Some(parser) = &mut self.parser {
            parser.advance(&mut *self.term.lock(), bytes);
        }
    }

    /// Sends input to the shell. Typing scrolls back to the bottom.
    pub fn write(&self, bytes: impl Into<Vec<u8>>) {
        self.term.lock().scroll_display(Scroll::Bottom);
        if let Some(pty) = &self.pty {
            let _ = pty.send(Msg::Input(bytes.into().into()));
        }
    }

    /// Pastes text, wrapped in bracketed-paste markers if the shell asked for them.
    pub fn paste(&self, text: &str) {
        let text = text.replace("\r\n", "\r").replace('\n', "\r");
        if self.term.lock().mode().contains(TermMode::BRACKETED_PASTE) {
            let text = text.replace('\x1b', "");
            self.write(format!("\x1b[200~{text}\x1b[201~"));
        } else {
            self.write(text);
        }
    }

    pub fn resize(&self, columns: u16, lines: u16, cell_width: u16, cell_height: u16) {
        let size = Size {
            columns: columns.max(2) as usize,
            lines: lines.max(1) as usize,
        };
        let mut term = self.term.lock();
        if term.columns() == size.columns && term.screen_lines() == size.lines {
            return;
        }
        term.resize(size);
        drop(term);
        if let Some(pty) = &self.pty {
            let mut ws = window_size(size);
            ws.cell_width = cell_width;
            ws.cell_height = cell_height;
            let _ = pty.send(Msg::Resize(ws));
        }
    }

    /// Scrolls the history; positive is up.
    pub fn scroll(&self, lines: i32) {
        self.term.lock().scroll_display(Scroll::Delta(lines));
    }

    pub fn app_cursor(&self) -> bool {
        self.term.lock().mode().contains(TermMode::APP_CURSOR)
    }

    /// Whether the program wants mouse wheel as arrow keys (full-screen apps).
    pub fn alt_screen(&self) -> bool {
        self.term.lock().mode().contains(TermMode::ALT_SCREEN)
    }

    pub fn snapshot(&self, palette: &Palette) -> Snapshot {
        let term = self.term.lock();
        let content = term.renderable_content();
        let columns = term.columns();
        let lines = term.screen_lines();
        let offset = content.display_offset as i32;
        let blank = SnapshotCell {
            c: ' ',
            fg: palette.resolve(
                ansi::Color::Named(ansi::NamedColor::Foreground),
                content.colors,
            ),
            bg: palette.resolve(
                ansi::Color::Named(ansi::NamedColor::Background),
                content.colors,
            ),
            bold: false,
            italic: false,
            underline: false,
            wide: false,
        };
        let mut rows = vec![vec![blank; columns]; lines];

        for indexed in content.display_iter {
            let line = indexed.point.line.0 + offset;
            let column = indexed.point.column.0;
            if line < 0 || line as usize >= lines || column >= columns {
                continue;
            }
            let cell = &indexed.cell;
            let flags = cell.flags;
            let mut fg = palette.resolve(cell.fg, content.colors);
            let mut bg = palette.resolve(cell.bg, content.colors);
            if flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if flags.contains(Flags::DIM) {
                fg = Rgb {
                    r: (fg.r as u16 * 2 / 3) as u8,
                    g: (fg.g as u16 * 2 / 3) as u8,
                    b: (fg.b as u16 * 2 / 3) as u8,
                };
            }
            let hidden = flags.intersects(
                Flags::HIDDEN | Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER,
            );
            rows[line as usize][column] = SnapshotCell {
                c: if hidden { ' ' } else { cell.c },
                fg,
                bg,
                bold: flags.contains(Flags::BOLD),
                italic: flags.contains(Flags::ITALIC),
                underline: flags.intersects(Flags::ALL_UNDERLINES),
                wide: flags.contains(Flags::WIDE_CHAR),
            };
        }

        let cursor_line = content.cursor.point.line.0 + offset;
        let cursor = (content.cursor.shape != ansi::CursorShape::Hidden
            && cursor_line >= 0
            && (cursor_line as usize) < lines)
            .then(|| {
                let shape = match content.cursor.shape {
                    ansi::CursorShape::Beam => CursorShape::Beam,
                    ansi::CursorShape::Underline => CursorShape::Underline,
                    _ => CursorShape::Block,
                };
                (cursor_line as usize, content.cursor.point.column.0, shape)
            });

        Snapshot {
            rows,
            cursor,
            background: blank.bg,
            cursor_color: palette
                .resolve(ansi::Color::Named(ansi::NamedColor::Cursor), content.colors),
            scrolled_back: offset > 0,
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if let Some(pty) = &self.pty {
            let _ = pty.send(Msg::Shutdown);
        }
    }
}

fn window_size(size: Size) -> WindowSize {
    WindowSize {
        num_lines: size.lines as u16,
        num_cols: size.columns as u16,
        cell_width: 1,
        cell_height: 1,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Beam,
    Underline,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapshotCell {
    pub c: char,
    pub fg: Rgb,
    pub bg: Rgb,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// Takes two columns; the next cell is a blank spacer.
    pub wide: bool,
}

/// The visible screen, colors resolved.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub rows: Vec<Vec<SnapshotCell>>,
    /// Line, column and shape, if the cursor is visible.
    pub cursor: Option<(usize, usize, CursorShape)>,
    pub background: Rgb,
    pub cursor_color: Rgb,
    pub scrolled_back: bool,
}

impl Snapshot {
    pub fn row_text(&self, line: usize) -> String {
        self.rows[line]
            .iter()
            .map(|c| c.c)
            .collect::<String>()
            .trim_end()
            .to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_text_colors_and_cursor() {
        let mut term = Terminal::headless(20, 3);
        term.feed(b"hi \x1b[31mred\x1b[0m\r\nnext");
        let palette = Palette::dark();
        let snap = term.snapshot(&palette);
        assert_eq!(snap.row_text(0), "hi red");
        assert_eq!(snap.row_text(1), "next");
        assert_eq!(snap.rows[0][3].fg, palette.ansi[1]);
        assert_eq!(snap.rows[0][0].fg, palette.foreground);
        assert_eq!(snap.cursor, Some((1, 4, CursorShape::Block)));
    }

    #[test]
    fn scrolls_history_and_resizes() {
        let mut term = Terminal::headless(10, 2);
        term.feed(b"1\r\n2\r\n3\r\n4");
        let palette = Palette::dark();
        assert_eq!(term.snapshot(&palette).row_text(0), "3");
        term.scroll(2);
        let snap = term.snapshot(&palette);
        assert_eq!(snap.row_text(0), "1");
        assert!(snap.scrolled_back);
        assert_eq!(snap.cursor, None);

        term.resize(5, 4, 8, 16);
        let snap = term.snapshot(&palette);
        assert_eq!(snap.rows.len(), 4);
        assert_eq!(snap.rows[0].len(), 5);
    }

    #[test]
    fn wide_chars_take_two_cells() {
        let mut term = Terminal::headless(10, 1);
        term.feed("日本".as_bytes());
        let snap = term.snapshot(&Palette::dark());
        assert!(snap.rows[0][0].wide);
        assert_eq!(snap.rows[0][1].c, ' ');
        assert_eq!(snap.rows[0][2].c, '本');
    }

    #[test]
    fn runs_a_real_process() {
        let shell = if cfg!(windows) {
            (
                "cmd.exe".to_owned(),
                vec!["/c".to_owned(), "echo reicod-ok".to_owned()],
            )
        } else {
            (
                "sh".to_owned(),
                vec!["-c".to_owned(), "echo reicod-ok".to_owned()],
            )
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let term = Terminal::spawn(
            TerminalOptions {
                shell: Some(shell),
                working_directory: None,
                columns: 40,
                lines: 5,
                scrollback: 1000,
                cursor: CursorShape::Block,
            },
            move |event| {
                let _ = tx.send(event);
            },
        )
        .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let palette = Palette::dark();
        loop {
            let text: Vec<_> = (0..5)
                .map(|l| term.snapshot(&palette).row_text(l))
                .collect();
            if text.iter().any(|l| l.contains("reicod-ok")) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "no output: {text:?}");
            let _ = rx.recv_timeout(std::time::Duration::from_millis(200));
        }
    }
}
