# ⚙️ Настройки

[English version](../settings.md)

Почти всё меняется в окне настроек (`Ctrl+,`). Всё, что оно делает, попадает в
`settings.toml`; кнопка **Изменить в settings.toml** открывает файл в ReiCod.
Изменения применяются сразу после сохранения, комментарии в файле не теряются.

## Где лежит файл

| Установка | Папка |
|---|---|
| Установщик или portable-архив | `data\` рядом с `reicod.exe` |
| Сборка из исходников / нет папки `data` | `%APPDATA%\ReiCod` (Windows), `~/Library/Application Support/ReiCod` (macOS), `~/.config/reicod` (Linux) |

Точный путь показан в Настройки → О ReiCod, там же кнопка «Открыть». Ошибка в файле
показывается в строке состояния, а настройки остаются прежними.

```toml
theme = "dark"              # dark | light

[ui]
language = "ru"             # ru | en; без строки — как в системе
keymap = "vscode"           # vscode | jetbrains | sublime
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

[github]
client_id = "Ov23li..."     # своё OAuth-приложение вместо приложения ReiCod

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

## Вход через GitHub

Кнопка **Войти** в заголовке.

ReiCod копирует короткий код и открывает github.com/login/device. Вставьте код,
подтвердите — и вход выполнен. Пароль через ReiCod не проходит.

`[github] client_id` подставляет своё OAuth-приложение вместо приложения ReiCod.

Токен хранится в диспетчере учётных данных Windows, а не в файле. **Выйти** в меню
аккаунта удаляет его.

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

> [!NOTE]
> Свои **темы** появятся в 0.6, **расширения** (грамматики, темы и команды в WASM с
> установкой из окна настроек) — в 0.8.
