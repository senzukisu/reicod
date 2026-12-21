# ⚙️ Settings

[Русская версия](ru/settings.md)

Open the settings with `Ctrl+,`. Everything the window does ends up in `settings.toml`,
and you can edit that file by hand just as well: **Edit in settings.toml** at the bottom
left opens it. Changes apply as soon as the file is saved, and your comments stay.

## Finding things

- **Search** looks at names, descriptions and keys. Words go in any order: `size font`
  finds every font size, `editor.minimap` finds the minimap.
- **Changed** shows only what differs from the defaults. The arrow next to a changed
  setting puts the default back.
- `↑` and `↓` in the search field go through the pages, `Ctrl+F` returns to it, `Esc`
  clears the search and then closes the window.

## Where the file lives

| Install | Folder |
|---|---|
| Installer or portable zip | `data\` next to `reicod.exe` |
| Built from source / no `data` folder | `%APPDATA%\ReiCod` (Windows), `~/Library/Application Support/ReiCod` (macOS), `~/.config/reicod` (Linux) |

Settings → About ReiCod shows the exact folder and opens it.

If the file has a mistake, the status bar says so and the previous settings stay in
effect.

## Everything at once

```toml
theme = "dark"              # dark | light

[general]
autosave = "off"            # off | on_focus_change | after_delay
autosave_delay_ms = 1000
check_for_updates = true

[ui]
language = "en"             # en | ru | uk; follows the system when missing
keymap = "vscode"           # vscode | jetbrains | sublime
font_family = "Segoe UI"
font_size = 13

[editor]
font_family = "JetBrains Mono"   # built in
font_size = 14
line_height = 1.5
tab_size = 4
line_numbers = true
relative_line_numbers = false
highlight_current_line = true
cursor_shape = "bar"        # bar | block | underline
cursor_blink = true
scroll_beyond_last_line = true
minimap = true              # the whole file in miniature on the right

[search]                    # how Find (Ctrl+F) starts out
case_sensitive = false
whole_word = false
regex = false
smartcase = false           # match case when the query has a capital letter
wrap = true                 # after the last match, go back to the first

[files]
show_ignored = false        # show what .gitignore hides in the file tree

[layout]
status_bar = true
cursor_position = true
line_endings = true
encoding = true
language = true
project_button = true
account_button = true
snow = true                 # on the start screen, December 15 to January 10

[git]
branch_button = true
worktree_button = true
gutter = true               # marks next to lines changed since the last commit
inline_blame = true         # who changed the cursor line and when, at its end

[sync]
settings = true             # this file in a secret gist, the same on every computer
notes_folder = ""           # empty: Documents/ReiCod Notes

[discord]
enabled = true
details = "Editing {file}"
state = "In {project}[ · {branch}]"
elapsed = "app"             # app | file | off

[languages.Python]
tab_size = 4
path_suffixes = ["pyx"]     # on top of the built-in ones
enabled = true

[terminal]
shell = "pwsh.exe"          # default: PowerShell 7 if installed, else Windows PowerShell
args = ["-NoLogo"]
font_family = "Cascadia Mono"    # default: the editor font
font_size = 13
line_height = 1.3
cursor_shape = "block"      # block | bar | underline, until a program sets its own
scrollback = 10000          # lines
working_directory = "project"    # project | home

[github]
client_id = "Ov23li..."     # your own OAuth app instead of ReiCod's

[ai]
default_agent = "Claude"

[[ai.agents]]
name = "Claude"
provider = "anthropic"      # anthropic | openai | openai_compatible | ollama | acp
model = "claude-sonnet-5-5"
api_key_env = "ANTHROPIC_API_KEY"

[[ai.agents]]
name = "Local"
provider = "ollama"
model = "qwen3-coder"
endpoint = "http://localhost:11434"
```

API keys never go into the file. Instead you name an environment variable, and the
settings window shows whether it's set.

## Debugging

F5 starts the debugger. Without a config it guesses from the open file: a `.py` file runs
under **debugpy** (`pip install debugpy`), a Rust project is built with `cargo build` and
runs under **lldb-dap** (from LLVM), Go runs under **Delve** (`dlv`). Anything else, or
arguments and environment, goes in `.reicod/debug.toml` in the project; the first
configuration is the one F5 runs:

```toml
[[configuration]]
name = "Server"
adapter = "python"          # python | lldb | go
program = "app/main.py"     # relative to the project
args = ["--port", "8000"]
cwd = "."
env = { DEBUG = "1" }
stop_on_entry = false
build = ["cargo", "build"]  # optional, runs first
```

Breakpoints stay on their line numbers while you edit; move them by hand if lines shift.

## Discord status

While Discord runs on the same computer, your profile shows what you're doing in ReiCod.
Every line of it is a template you can change in Settings → Discord or under `[discord]`:

| Key | What it is |
|---|---|
| `details`, `state` | The two lines while a file is open |
| `idle_details`, `idle_state` | The two lines with no file open |
| `large_image`, `small_image` | An https link, or an image key of your Discord app |
| `large_text`, `small_text` | Their tooltips |
| `button1_label`, `button1_url`, `button2_…` | Up to two buttons |
| `elapsed` | The timer: since ReiCod started (`app`), since the file opened (`file`), or `off` |
| `client_id` | Your own Discord application, for your own title and images |

Variables: `{file}` `{path}` `{extension}` `{language}` `{project}` `{branch}` `{line}`
`{column}` `{lines}` `{app}` `{version}`. A part in square brackets disappears when a
variable inside it is empty, so `In {project}[ · {branch}]` reads `In notes` outside git.
`{{`, `}}`, `[[` and `]]` stand for the characters themselves.

Leave a key out to get the default; **Reset** on the Discord page removes them all. Set
`enabled = false` to show nothing.

## Signing in to GitHub

Click **Sign in** in the title bar.

ReiCod copies a short code and opens github.com/login/device. Paste the code there and
confirm, and ReiCod signs in. Your password never goes through ReiCod.

`[github] client_id` swaps in your own OAuth app; leave it out to use ReiCod's.

The token is kept in the Windows Credential Manager, not in a file. **Sign out** in the
account menu removes it.

ReiCod asks for your profile, repositories and gists. If you signed in before 0.4, sign
out and in again once so it can write gists.

## Sync

Everything goes through your GitHub account; nothing is stored anywhere else.

- **Settings.** `settings.toml` lives in a secret gist called "ReiCod settings". On a new
  computer ReiCod takes it from there; after that, whichever side changed last wins. The
  file it replaced stays next to it as `settings.toml.bak`. Turn it off with
  `[sync] settings = false`.
- **My notes** (File → My notes) opens `Documents/ReiCod Notes`, or `[sync] notes_folder`.
  It is kept in your private `reicod-notes` repository, created on first use: a commit a
  little after you save, and a pull when you come back to the window. When two computers
  change the same lines, the git panel opens on the conflict.
- **Publishing.** File → Publish the note on the website makes the open note a secret
  gist with `#reicod` in its description. It isn't listed on GitHub or on your profile:
  only people you give the link to can open it, at
  `senzukisu.github.io/reicod/note.html?g=<id>`. The link is copied. Publishing again
  updates it. "Take the note off the website" deletes the gist.

## Custom languages

`<settings folder>/languages/<name>/config.toml`:

```toml
name = "RON"
grammar = "rust"            # one of the built-in grammars
path_suffixes = ["ron"]
line_comment = "// "
```

Put a `highlights.scm` next to it to use your own highlight queries. They use the
tree-sitter format with Zed-style capture names (`@keyword`, `@function.method`, …).

> [!NOTE]
> Custom **themes** arrive in 0.6, and **extensions** (new grammars, themes and commands
> in WASM, installed from the settings window) in 0.8.
