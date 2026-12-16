# Настройки

Файл: `%APPDATA%\ReiCod\settings.toml` на Windows, `~/Library/Application Support/ReiCod`
на macOS, `~/.config/reicod` на Linux. Создаётся при первом изменении настроек.
Открыть: `Ctrl+,` → «Открыть settings.toml», или ☰ → ReiCod.

Чего нет в файле, то берётся по умолчанию. Ошибка в файле показывается в строке
состояния, а настройки остаются прежними.

```toml
theme = "dark"              # dark | light

[ui]
font_family = "Segoe UI"
font_size = 13

[editor]
font_family = "JetBrains Mono"
font_size = 14
line_height = 1.5
tab_size = 4

[languages.Python]
tab_size = 4
path_suffixes = ["pyx"]     # в дополнение к встроенным
enabled = true

[terminal]
shell = "pwsh.exe"          # по умолчанию PowerShell 7, если есть, иначе Windows PowerShell
args = ["-NoLogo"]
font_family = "Cascadia Mono" # по умолчанию шрифт редактора
font_size = 13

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

[[ai.agents]]
name = "Claude Code"
provider = "acp"
command = "claude-code-acp"
```

Ключи API в файл не пишутся: указывается имя переменной окружения. Окно настроек
показывает, задана ли она.

## Свои языки

`<папка настроек>/languages/<имя>/config.toml`:

```toml
name = "RON"
grammar = "rust"            # одна из встроенных грамматик
path_suffixes = ["ron"]
line_comment = "// "
```

Рядом можно положить `highlights.scm` со своими запросами подсветки (формат
tree-sitter, имена захватов как в Zed: `@keyword`, `@function.method`, …).
