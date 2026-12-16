# ⚙️ Settings

[Русская версия](ru/settings.md)

Most things can be changed in the settings window (`Ctrl+,`). Everything it does
ends up in `settings.toml`, and **Edit in settings.toml** opens that file in ReiCod.
Changes apply as soon as the file is saved, and comments in it are kept.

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

[ui]
language = "en"             # en | ru; follows the system when missing
keymap = "vscode"           # vscode | jetbrains | sublime
font_family = "Segoe UI"
font_size = 13

[editor]
font_family = "JetBrains Mono"   # built in
font_size = 14
line_height = 1.5
tab_size = 4

[languages.Python]
tab_size = 4
path_suffixes = ["pyx"]     # on top of the built-in ones
enabled = true

[terminal]
shell = "pwsh.exe"          # default: PowerShell 7 if installed, else Windows PowerShell
args = ["-NoLogo"]
font_family = "Cascadia Mono"    # default: the editor font
font_size = 13

[github]
client_id = "Ov23li..."     # your OAuth app; without it, sign-in uses the GitHub CLI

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

## Signing in to GitHub

Click **Sign in** in the title bar.

- If `[github] client_id` is set, ReiCod uses the GitHub device flow. It copies a
  short code, opens github.com/login/device, and you paste the code there.
- Otherwise ReiCod reuses your GitHub CLI login (`gh auth login`).

The token is kept in the Windows Credential Manager, not in a file. **Sign out** in the
account menu removes it.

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
