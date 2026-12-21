# Changelog

[Русская версия](docs/ru/CHANGELOG.md). The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Each stage of the roadmap
is one version: 0.3, 0.4 and so on. A fix between stages gets a third number, like 0.3.1.

## [0.4.3] «Wayfinder» — 2026-12-21

### Added
- Settings: **Changed** shows only what differs from the defaults, and an arrow next to a
  changed setting puts the default back.
- Settings search takes several words in any order and finds keys like `editor.minimap`.
- The font lists can be searched, and every font is shown in itself.
- Keys for the settings window: `↑` `↓` for pages, `Ctrl+F` for the search, `Esc` to clear
  it and then close the window.
- The start screen lists what to do next, with your own shortcuts, and every line can be
  clicked.
- A little snow on the start screen from December 15 to January 10. It can be turned off in
  Settings → Window & Layout.

### Changed
- A tidier look: sharp icons instead of symbols from fonts, indent guides and the open file
  marked in the tree, an accent line on the active tab, a clearer git panel.
- The settings window opens on the page you left.
- Less work while drawing: highlights and the minimap are kept until the text changes, and
  the comparison with the last commit moved to the background.
- The installer is compressed, so it's much smaller to download.
- The architecture docs are rewritten.

### Fixed
- Clicking a section in the settings list scrolls to it.
- Starting ReiCod without a network no longer signs you out of GitHub.
- Discord texts typed right before closing the settings are saved.
- Highlighting no longer goes stale when a file is reloaded from disk.

## [0.4.2] «Wayfinder» — 2026-12-18

### Changed
- Published notes are secret gists: not listed on GitHub or on your profile, open only
  to people who have the link. A note published earlier turns secret the next time you publish
  it: the old public gist is deleted and the link changes.

### Fixed
- Pull, push and fetch in the git panel no longer hang on «Pulling…»: git doesn't wait for a
  password window it can't show, a stalled connection gives up after 30 seconds, and GitHub
  repositories use your ReiCod sign-in.
- Notes sync runs one at a time, so two syncs no longer leave merge commits in the history.
- Push is highlighted only when there is something to send, and Commit stays quiet with
  nothing to commit; pressing it says so.
- Amend refuses a commit that is already pushed instead of preparing a push that would fail.
- Field placeholders follow a language change without a restart.

## [0.4.1] «Wayfinder» — 2026-12-18

### Fixed
- The file tree button brings the files back from the git panel, and opening a folder
  (File → My notes included) always shows its files.
- The search, command and terminal buttons in the status bar close what they opened on
  a second click, instead of closing and opening it again.
- Messages like "Open a note (.md) first" or "Publishing…" show up as a short notice at
  the bottom of the window, not at the far end of the status bar where they were easy
  to miss.
- "View your profile on the website" opens your profile, not the site's sign-in.
- Settings → Sync → Now shows that it's syncing.
- "Open with ReiCod" in Explorer follows ReiCod's language, Ukrainian included, not the
  one the installer ran in.

## [0.4.0] «Wayfinder» — 2026-12-17

### Added
- **Sync through your GitHub account.** Settings travel in a secret gist, so a new
  computer starts with yours. File → My notes opens a folder kept in your private
  `reicod-notes` repository and synced a little after each save. File → Publish the
  note on the website turns a note into a public gist the ReiCod website shows, on your
  profile too, and copies the link. Signed in before? Sign out and in once to allow
  gists.
- **Git panel** (`Ctrl+Shift+G`, or the branch icon in the status bar), in place of the
  file tree. Changed files split into staged and not; stage or unstage one or all,
  discard with a second click to confirm. Commit from the message box with `Enter`;
  with nothing staged it commits everything. Amend the last commit, pull, push or
  publish a new branch, and see how far ahead or behind it is. Conflicts get their own
  list: keep ours, take theirs, mark resolved by hand, or abort the merge. The History
  tab lists commits with their branches and tags; click one for its files.
- **Search the project** (`Ctrl+Shift+F`, or the magnifier in the status bar): every
  file of the folder at once, notes first and then code, grouped by file. Match case,
  whole word and regex toggles; it searches as you type and Enter opens the line.
  Selected text becomes the query.
- **Ukrainian interface** (`[ui] language = "uk"`, or picked up from the system).
- **Links from notes into code.** `[[src/parser.rs]]` opens the file, `[[src/parser.rs#parse]]`
  the function or type (`Parser::run` works too), `[[src/parser.rs:120]]` a line. A
  symbol is found by its name, so the link survives the code moving around; a short
  path like `[[parser.rs]]` is enough. `[[` suggests project files once you type two
  letters, and after `#` the names defined in that file. Missing files are muted in
  the preview.
- **Minimap.** The whole file in tiny colored text on the right, with the part on screen
  marked. Click or drag it to move around (`[editor] minimap`).
- **Scrollbars** in the editor, both ways. The vertical one also shows where the git
  changes and find results are.
- **What's new.** After an update a small notice in the corner offers the release notes;
  they open in their own window. Help → What's new and Settings → About open it too.

### Changed
- Smoother motion: the mouse wheel and jumps (links, the minimap, Go to line) glide
  instead of snapping, the terminal and debugger panels grow open, side panels slide
  in, and popups settle more softly.
- Settings → About is shorter: no roadmap and no fact cards. The roadmap lives in the README.
- A cleaner welcome screen, with project search and the git panel among its shortcuts.

### Fixed
- Menu shortcuts like `Ctrl+K Ctrl+T` are no longer cut off.
- A Markdown list item written over several indented lines reads as one item.

## [0.3.1] «Marginalia» — 2026-12-16

### Fixed
- The GitHub avatar now shows on networks that often drop connections to GitHub's
  image server: ReiCod retries, and keeps the last avatar for when it can't connect.

## [0.3.0] «Marginalia» — 2026-12-16

Notes in the margins of your code: the first stage of the notes app, a debugger, and git
right next to the lines.

### Added
- **Notes.** Every Markdown file in the open folder is a note. `[[Links]]` are
  highlighted and open with Ctrl+click or F12; a link to a note that doesn't exist yet
  creates it. `[[Note#Heading|label]]` and `![[embeds]]` are understood.
- **The note panel** on the right: what links to this note, what it links to (missing
  notes marked), and its `#tags`. Tags inside code don't count; front matter `tags:` do.
- **Preview** (Ctrl+Shift+V) next to the note, updated as you type: headings, lists and
  tasks, quotes, code, tables. Links and tags in it are clickable; a click on a block puts
  the cursor on its line.
- Typing `[[` suggests note names.
- "View your profile on the website" in the account menu.
- New note (Ctrl+Alt+N) and notes by tag (Ctrl+Alt+T), nested tags like `#work/rust`.
- **Git gutter:** a green bar for new lines, blue for changed, a red notch where lines
  were deleted, compared with the last commit.
- **Debugger** over the Debug Adapter Protocol: breakpoints (F9 or a click on the line
  numbers), F5 to start or continue, stepping, pause and stop, the call stack, a variables
  tree and the program's output in a bottom panel. Python (debugpy), Rust/C/C++ (lldb-dap)
  and Go (Delve) out of the box; `.reicod/debug.toml` for anything else.
- **Discord status**, every line of it a template with variables like `{file}`,
  `{project}` and `{branch}`; images, buttons and the timer are yours to set too. A
  preview and a Reset button in Settings → Discord; it can be turned off.
- Status bar buttons like Zed's: file tree (now hideable), find a file, all commands,
  preview, note panel, terminal.
- **Inline blame:** at the end of the cursor line, who changed it, when, and the commit
  message. It follows unsaved edits too.
- **"Open with ReiCod" in the Explorer menu** for folders, the empty space in a folder,
  and files. A checkbox in the installer, switches in Settings → General; the
  uninstaller removes it.
- Quiet animations: menus and dropdowns fade in, settings pages settle, switches slide.
- About ReiCod shows the release name, a few facts and the roadmap.
- **Settings, laid out like Zed's:** General, Appearance, Keymap, Editor, Languages,
  Search & Files, Window & Layout, Terminal, Version Control, Extensions, AI, About.
- Autosave: off, when you leave the editor, or after a pause in typing.
- Editor: line numbers on or off, relative numbers, current line highlight, cursor shape
  and blinking, scrolling past the last line.
- Find starts with your defaults for case, whole word and regex; smart case; wrap around.
- Show the files `.gitignore` hides in the file tree.
- Pick what the title bar and the status bar show.
- Terminal: line height, cursor shape, scrollback length, start in the project or home folder.
- Each language has its own page: highlighting, tab size, file types.
- Turn off the update check at startup.

### Changed
- The "User" label is gone from the settings window.
- Sign in with GitHub works out of the box: a code on screen, confirmed in the browser.
  The GitHub CLI is no longer needed.

### Fixed
- Clicking an empty text field (Settings → Discord, settings search) crashed ReiCod.
- `uninstall.exe` opened by hand (not from *Apps & features*) showed the installer
  instead of removing ReiCod.
- The portable zip now has its `data` folder, so settings stay next to the exe. In
  0.2.2 they went to `%APPDATA%`.

## [0.2.2] — 2026-12-16

### Added
- **Installer.** `ReiCod-Setup.exe` installs into a folder you choose. The program,
  its `data` folder with your settings and `uninstall.exe` sit side by side. It adds
  Start menu and desktop shortcuts and an *Apps & features* entry. A portable zip
  is also available.
- If there's a `data` folder next to `reicod.exe`, settings live there.
- **English and Russian interface** (`[ui] language`, follows the system by default).
- **Sign in with GitHub.** Your avatar shows in the title bar, and clicking it opens
  the account menu. The token is kept in the system keychain.
- **Updates.** ReiCod checks GitHub for a new release at startup. When one is out, an
  *Update to …* button appears in the title bar. It downloads the installer with a progress
  bar, then restarts into the new version. You can also check by hand under Settings →
  About.
- **Branch, stash and worktree switcher** in the title bar.
- **Keymap presets:** VS Code, JetBrains, Sublime Text (`[ui] keymap`).
- Delete, duplicate and move line commands.
- Settings pages: Terminal, Keyboard shortcuts, About ReiCod.
- JetBrains Mono ships with the app and is the default editor font.
- A Help menu: docs, shortcuts, what's new, report a bug.

### Fixed
- The settings window no longer cuts off content on the right.
- Menus show shortcuts as written. On a Russian layout `Ctrl+,` used to show as
  `ctrl-shift-.`.
- Menus open below the title bar instead of covering it.

## [0.2.0] — 2026-12-16

### Added
- Syntax highlighting with tree-sitter for 29 languages. The language is picked by
  file extension and shown in the status bar.
- Languages are folders with `config.toml`, and you can replace the highlighting with
  your own `highlights.scm`.
- `settings.toml`, applied as soon as it's saved. Comments survive edits made from the
  settings window.
- A Zed-style settings window (`Ctrl+,`) with search, sections and dropdowns. It covers
  theme, fonts, line height, tab size, per-language options, custom languages and
  AI agents.
- Tabs (drag to reorder, middle-click to close) and splits (`Ctrl+\`, `Ctrl+K Ctrl+\`).
- Command palette (`Ctrl+Shift+P`) and fuzzy file finder (`Ctrl+P`).
- Find and replace (`Ctrl+F`, `Ctrl+H`) with case, whole word and regex (`$1` groups).
- Built-in terminal (`` Ctrl+` ``), with tabs, colors and full-screen programs.
- App icon; the window opens maximized.

## [0.1.1] — 2026-12-15

### Added
- A Zed-style title bar: the ☰ menu with shortcuts, the project name and the git branch.

## [0.1.0] — 2026-12-15

The first version: a window, a file tree and an editor.

### Added
- A rope buffer that keeps CRLF and BOM and saves atomically.
- Grapheme-aware cursor and selection, smart Home, auto-indent.
- Word-level undo/redo; an IME composition is one step.
- Custom GPUI editor element: line numbers, current line, mouse selection.
- Text input through the system input handler: any layout, IME, emoji panel.
- A `.gitignore`-aware file tree you can drive from the keyboard.
- Dark and light themes.

[0.4.3]: https://github.com/senzukisu/reicod/compare/v0.4.2...v0.4.3
[0.4.2]: https://github.com/senzukisu/reicod/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/senzukisu/reicod/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/senzukisu/reicod/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/senzukisu/reicod/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/senzukisu/reicod/compare/v0.2.2...v0.3.0
[0.2.2]: https://github.com/senzukisu/reicod/compare/v0.2.0...v0.2.2
[0.2.0]: https://github.com/senzukisu/reicod/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/senzukisu/reicod/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/senzukisu/reicod/releases/tag/v0.1.0
