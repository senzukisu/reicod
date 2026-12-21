# ⚙️ Настройки

[English version](../settings.md)

Настройки открываются по `Ctrl+,`. Всё, что делает окно, попадает в `settings.toml`, и
этот файл можно править руками: **Изменить в settings.toml** внизу слева открывает его.
Изменения применяются сразу после сохранения, комментарии не теряются.

## Как найти нужное

- **Поиск** смотрит в названия, описания и ключи. Порядок слов не важен: `размер шрифт`
  найдёт все размеры шрифтов, `editor.minimap` — миникарту.
- **Изменённые** показывает только то, что отличается от исходного. Стрелка рядом с
  изменённой настройкой возвращает значение по умолчанию.
- `↑` и `↓` в поле поиска листают страницы, `Ctrl+F` возвращает в него, `Esc` очищает
  поиск, а затем закрывает окно.

## Где лежит файл

| Установка | Папка |
|---|---|
| Установщик или portable-архив | `data\` рядом с `reicod.exe` |
| Сборка из исходников / нет папки `data` | `%APPDATA%\ReiCod` (Windows), `~/Library/Application Support/ReiCod` (macOS), `~/.config/reicod` (Linux) |

Точный путь показан в Настройки → О ReiCod, там же кнопка «Открыть». Ошибка в файле
показывается в строке состояния, а настройки остаются прежними.

```toml
theme = "dark"              # dark | light

[general]
autosave = "off"            # off | on_focus_change | after_delay
autosave_delay_ms = 1000
check_for_updates = true

[ui]
language = "ru"             # ru | en | uk; без строки — как в системе
keymap = "vscode"           # vscode | jetbrains | sublime
font_family = "Segoe UI"
font_size = 13

[editor]
font_family = "JetBrains Mono"
font_size = 14
line_height = 1.5
tab_size = 4
line_numbers = true
relative_line_numbers = false
highlight_current_line = true
cursor_shape = "bar"        # bar | block | underline
cursor_blink = true
scroll_beyond_last_line = true
minimap = true              # весь файл в миниатюре справа

[search]                    # как начинается поиск (Ctrl+F)
case_sensitive = false
whole_word = false
regex = false
smartcase = false           # учитывать регистр, если в запросе есть заглавная
wrap = true                 # после последнего совпадения — снова первое

[files]
show_ignored = false        # показывать в дереве то, что скрывает .gitignore

[layout]
status_bar = true
cursor_position = true
line_endings = true
encoding = true
language = true
project_button = true
account_button = true
snow = true                 # на стартовом экране, с 15 декабря по 10 января

[git]
branch_button = true
worktree_button = true
gutter = true               # полоски у строк, изменённых с последнего коммита
inline_blame = true         # кто и когда менял строку с курсором, в её конце

[sync]
settings = true             # этот файл в секретном gist, одинаковый на всех компьютерах
notes_folder = ""           # пусто — «Документы/ReiCod Notes»

[discord]
enabled = true
details = "Редактирует {file}"
state = "Проект {project}[ · {branch}]"
elapsed = "app"             # app | file | off

[languages.Python]
tab_size = 4
path_suffixes = ["pyx"]     # в дополнение к встроенным
enabled = true

[terminal]
shell = "pwsh.exe"          # по умолчанию PowerShell 7, если есть, иначе Windows PowerShell
args = ["-NoLogo"]
font_family = "Cascadia Mono" # по умолчанию шрифт редактора
font_size = 13
line_height = 1.3
cursor_shape = "block"      # block | bar | underline, пока программа не задаст свой
scrollback = 10000          # строк
working_directory = "project"    # project | home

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

## Отладка

F5 запускает отладчик. Без настроек он догадывается по открытому файлу: `.py` запускается
под **debugpy** (`pip install debugpy`), Rust-проект собирается `cargo build` и запускается
под **lldb-dap** (из LLVM), Go — под **Delve** (`dlv`). Всё остальное, а ещё аргументы и
переменные окружения, — в `.reicod/debug.toml` в проекте; F5 запускает первую конфигурацию:

```toml
[[configuration]]
name = "Сервер"
adapter = "python"          # python | lldb | go
program = "app/main.py"     # относительно проекта
args = ["--port", "8000"]
cwd = "."
env = { DEBUG = "1" }
stop_on_entry = false
build = ["cargo", "build"]  # необязательно, выполняется перед запуском
```

Точки останова держатся за номер строки; если строки сдвинулись при правке, переставьте их.

## Статус в Discord

Пока Discord запущен на этом же компьютере, в профиле видно, чем вы заняты в ReiCod.
Каждая строка — шаблон, его можно поменять в Настройки → Discord или в `[discord]`:

| Ключ | Что это |
|---|---|
| `details`, `state` | Две строки, пока открыт файл |
| `idle_details`, `idle_state` | Две строки, когда файл не открыт |
| `large_image`, `small_image` | Ссылка https или ключ картинки вашего приложения Discord |
| `large_text`, `small_text` | Подсказки к ним |
| `button1_label`, `button1_url`, `button2_…` | До двух кнопок |
| `elapsed` | Таймер: с запуска ReiCod (`app`), с открытия файла (`file`) или `off` |
| `client_id` | Своё приложение Discord — со своим заголовком и картинками |

Переменные: `{file}` `{path}` `{extension}` `{language}` `{project}` `{branch}` `{line}`
`{column}` `{lines}` `{app}` `{version}`. Часть в квадратных скобках пропадает, если
переменная внутри пустая: `Проект {project}[ · {branch}]` без git — просто `Проект notes`.
`{{`, `}}`, `[[` и `]]` — сами эти символы.

Уберите ключ — будет значение по умолчанию; **Сбросить** на странице Discord убирает
все сразу. `enabled = false` — ничего не показывать.

## Вход через GitHub

Кнопка **Войти** в заголовке.

ReiCod копирует короткий код и открывает github.com/login/device. Вставьте код,
подтвердите — и вход выполнен. Пароль через ReiCod не проходит.

`[github] client_id` подставляет своё OAuth-приложение вместо приложения ReiCod.

Токен хранится в диспетчере учётных данных Windows, а не в файле. **Выйти** в меню
аккаунта удаляет его.

ReiCod просит доступ к профилю, репозиториям и gist. Если вы вошли до версии 0.4,
выйдите и войдите снова один раз, чтобы появилось право на gist.

## Синхронизация

Всё идёт через ваш аккаунт GitHub, больше нигде ничего не хранится.

- **Настройки.** `settings.toml` лежит в секретном gist «ReiCod settings». На новом
  компьютере ReiCod берёт его оттуда, дальше побеждает та сторона, что менялась
  последней. Заменённый файл остаётся рядом как `settings.toml.bak`. Выключить —
  `[sync] settings = false`.
- **Мои заметки** (Файл → Мои заметки) открывают «Документы/ReiCod Notes» или
  `[sync] notes_folder`. Папка хранится в вашем приватном репозитории `reicod-notes`,
  он создаётся при первом открытии: коммит вскоре после сохранения, получение — при
  возвращении в окно. Если два компьютера поменяли одни и те же строки, откроется
  Git-панель с конфликтом.
- **Публикация.** Файл → «Опубликовать заметку на сайте» делает открытую заметку
  секретным gist с `#reicod` в описании. Её нет ни в списке gist на GitHub, ни в
  профиле: открыть её может только тот, кому вы дали ссылку
  `senzukisu.github.io/reicod/note.html?g=<id>`. Ссылка копируется. Повторная публикация
  обновляет её. «Убрать заметку с сайта» удаляет gist.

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
