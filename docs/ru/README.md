<div align="center">

<img src="../../assets/icon.png" width="112" alt="ReiCod">

# ReiCod

**Код и заметки о нём — в одном быстром окне.**

Нативный редактор кода на Rust с отрисовкой на видеокарте,<br>
который вырастает в заметки в духе Obsidian, понимающие ваш код.

[![Release](https://img.shields.io/github/v/release/senzukisu/reicod?style=flat-square&color=74ade8)](https://github.com/senzukisu/reicod/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/senzukisu/reicod/total?style=flat-square&color=a1c181)](https://github.com/senzukisu/reicod/releases)
![Platform](https://img.shields.io/badge/platform-Windows-b477cf?style=flat-square)
![Rust](https://img.shields.io/badge/rust-1.100%2B-d19a66?style=flat-square)
[![License](https://img.shields.io/badge/license-MIT-6eb4bf?style=flat-square)](../../LICENSE)

### [⬇ Скачать для Windows](https://github.com/senzukisu/reicod/releases/latest)

[Сайт](https://senzukisu.github.io/reicod/) · [Обзор](#-коротко-в-картинках) · [Установка](#-установка) · [План](#-план) · [Документация](#-документация) · [English 🇬🇧](../../README.md)

<br>

<img src="../../assets/promo/reicod-promo.gif" width="880" alt="ReiCod в работе">

<sub>Целиком: <a href="../../assets/promo/reicod-promo.mp4">reicod-promo.mp4</a></sub>

</div>

---

## ✨ Зачем ReiCod

Код живёт в редакторе, а мысли о нём — в Notion, Obsidian или в `notes.txt`, который
никто не открывает. ReiCod держит и то и другое в одном окне и связывает: заметка может
ссылаться на функцию, и ссылка найдёт её, даже когда код вокруг изменился.
На очереди — заметки для веток и задачи из TODO.

Что уже есть:

<table>
<tr>
<td width="50%" valign="top">

### ⚡ Быстрый с порога
Rust и [GPUI](https://gpui.rs) — интерфейс на видеокарте, как в Zed. Открывается
мгновенно и не тормозит на больших файлах: рисуются только видимые строки, а заново
разбирается только то, что вы изменили.

</td>
<td width="50%" valign="top">

### 🎨 29 языков
Подсветка tree-sitter для Rust, Python, TypeScript, Go, C/C++, C#, Java, Kotlin,
SQL и других. Нужен ещё один — положите папку с `config.toml` и `highlights.scm`
в `languages/`.

</td>
</tr>
<tr>
<td valign="top">

### 🧭 Не мешает работать
Вкладки, сплиты, палитра команд, нечёткий поиск файлов, поиск и замена с regex.
Пресеты клавиш **VS Code, JetBrains или Sublime Text**.

</td>
<td valign="top">

### 🖥 Встроенный терминал
`` Ctrl+` `` открывает PowerShell, cmd, Git Bash или WSL прямо в проекте. Цвета,
вкладки, полноэкранные программы вроде `vim` и `htop` работают.

</td>
</tr>
<tr>
<td valign="top">

### 🌿 Git-панель и заголовок
`Ctrl+Shift+G` открывает изменения: добавляйте файлы, коммитьте, исправляйте последний
коммит, получайте и отправляйте, решайте конфликты, листайте историю. В заголовке —
ветки, stash и worktree.

</td>
<td valign="top">

### 🐞 Настоящий отладчик
Точки останова, шаги, стек вызовов и переменные через DAP: Python, Rust, C/C++ и Go
сразу. Git отмечает изменённые строки и показывает, кто написал текущую.

</td>
</tr>
<tr>
<td valign="top">

### 📝 Заметки со связями
Каждый Markdown-файл — заметка. `[[Ссылки]]` на заметки и на код с подсказками при
наборе, обратные ссылки, `#теги` и живой предпросмотр рядом с текстом.

</td>
<td valign="top">

### ☁️ Синхронизация через GitHub
Войдите — и настройки будут одинаковыми на всех компьютерах. **Мои заметки** хранятся
в вашем приватном репозитории и тоже везде одинаковые. Опубликуйте заметку, чтобы поделиться:
она откроется на сайте ReiCod по ссылке, а без ссылки её никто не найдёт.

</td>
</tr>
<tr>
<td valign="top">

### 🎛 Настройки, в которых легко найти нужное
Один поиск на всё: по словам или по имени ключа. Видно, что вы меняли, и любую строку
можно вернуть одним нажатием. Внутри это обычный `settings.toml`.

</td>
<td valign="top">

### 🌍 Русский, английский и украинский
Интерфейс на всех трёх, документация на русском и английском. По умолчанию как в
системе, сменить можно в Настройки → Внешний вид.

</td>
</tr>
</table>

## 👀 Коротко в картинках

<table>
<tr>
<td width="50%"><img src="../../assets/promo/editor.png" alt="Редактор"></td>
<td width="50%"><img src="../../assets/promo/palette.png" alt="Палитра команд"></td>
</tr>
<tr>
<td align="center"><b>Редактор.</b> Встроенный JetBrains Mono, подсветка tree-sitter.</td>
<td align="center"><b>Палитра команд.</b> <code>Ctrl+Shift+P</code>, все команды с клавишами.</td>
</tr>
<tr>
<td><img src="../../assets/promo/terminal.png" alt="Terminal"></td>
<td><img src="../../assets/promo/branches.png" alt="Branch switcher"></td>
</tr>
<tr>
<td align="center"><b>Терминал.</b> Вкладки, цвета, любая оболочка.</td>
<td align="center"><b>Ветки.</b> Введите имя — создастся новая.</td>
</tr>
<tr>
<td><img src="../../assets/promo/search.png" alt="Поиск по проекту"></td>
<td><img src="../../assets/promo/git.png" alt="Git-панель"></td>
</tr>
<tr>
<td align="center"><b>Поиск по проекту.</b> <code>Ctrl+Shift+F</code>, заметки и код в одном списке.</td>
<td align="center"><b>Git-панель.</b> <code>Ctrl+Shift+G</code>, просмотр, коммит и пуш.</td>
</tr>
<tr>
<td><img src="../../assets/promo/notes.png" alt="Заметки"></td>
<td><img src="../../assets/promo/account.png" alt="Меню аккаунта"></td>
</tr>
<tr>
<td align="center"><b>Заметки.</b> Markdown, задачи, ссылки в код, обратные ссылки.</td>
<td align="center"><b>Аккаунт GitHub.</b> Заметки и настройки синхронизируются между компьютерами.</td>
</tr>
<tr>
<td><img src="../../assets/promo/start.png" alt="Стартовый экран"></td>
<td><img src="../../assets/promo/settings.png" alt="Настройки"></td>
</tr>
<tr>
<td align="center"><b>Стартовый экран.</b> Что делать дальше и какими клавишами. До 10 января идёт снег.</td>
<td align="center"><b>Настройки.</b> Найти любую по паре слов, вернуть как было одним нажатием.</td>
</tr>
</table>

## 📦 Установка

**Установщик.** Скачайте `ReiCod-Setup-0.4.3.exe` из
[последнего релиза](https://github.com/senzukisu/reicod/releases/latest) и запустите.
Выберите папку (по умолчанию `%LOCALAPPDATA%\Programs\ReiCod`) — всё будет лежать в ней:

```text
ReiCod\
├─ reicod.exe
├─ uninstall.exe
└─ data\          ← настройки и ваши языки
```

**Обновления приходят сами.** При запуске ReiCod проверяет новый релиз; нажмите
«Обновить до …» в заголовке — он скачается, установится и перезапустит программу.

Удалить — через *Параметры → Приложения* или `uninstall.exe`. Он спросит, оставить
ли настройки.

**Portable.** Распакуйте `ReiCod-0.4.3-portable.zip` куда угодно, хоть на флешку.
Настройки сохраняются в папку `data` рядом с программой.

> [!NOTE]
> Пока только Windows 10 и 11. Код кроссплатформенный, сборки для macOS и Linux
> запланированы к 1.0.

> [!TIP]
> SmartScreen может предупредить о новой неподписанной программе: **Подробнее → Выполнить в любом случае**.

<details>
<summary><b>Сборка из исходников</b></summary>

Нужен Rust 1.100+ (`rustup update stable`) и MSVC toolchain на Windows.

```powershell
cargo run --release -- C:\path\to\project
cargo test --workspace
```

</details>

## ⌨️ Первые шаги

| Клавиши | Что |
|---|---|
| `Ctrl+O` | Открыть папку |
| `Ctrl+P` | Открыть файл по имени |
| `Ctrl+Shift+P` | Все команды |
| `` Ctrl+` `` | Терминал |
| `Ctrl+\` | Разделить вправо |
| `Ctrl+,` | Настройки |

Переходите с другого редактора? Настройки → **Горячие клавиши** → *Как в редакторе*.
Полный список — в [keymap.md](keymap.md).

## 🗺 План

| | Версия | Что |
|:-:|---|---|
| ✅ | **0.1** | Окно, дерево файлов, редактор, IME |
| ✅ | **0.2** | Подсветка, вкладки, сплиты, палитра, поиск и замена, терминал, настройки |
| ✅ | **0.2.2** | Установщик, автообновление, английский интерфейс, вход через GitHub, ветки, пресеты клавиш |
| ✅ | **0.3** «Marginalia» | **Заметки:** `[[вики-ссылки]]`, обратные ссылки, теги, живой предпросмотр. **Отладчик** через DAP. **Git-гаттер** и автор строки. «Открыть с помощью ReiCod» в Проводнике. Статус в Discord |
| ✅ | **0.4** «Wayfinder» | Ссылки из заметок на код, переживающие рефакторинг, общий поиск. **Миникарта** и полосы прокрутки. **Git-панель:** стейджинг, коммиты, история, конфликты. **Синхронизация** через аккаунт GitHub: настройки и заметки на всех компьютерах, профиль ReiCod на сайте, публикация заметок |
| 🔜 | **0.5** «Almanac» | TODO как задачи, заметка на ветку, журнал дня |
| | 0.6 | Шаблоны, `/`-команды, быстрая заметка, **свои темы** |
| | 0.7 | LSP, панель ИИ-агента, запуск блоков кода из заметок |
| | 0.8 | Граф заметок, **расширения** (языки, темы и команды в WASM) |
| | 0.9 «Commons» | Работа вместе: совместное редактирование по ссылке, разбор pull request'ов в редакторе |
| | 1.0 «Keystone» | Стабильная версия: сборки для macOS и Linux, скорость, проверяемая в CI, замороженный формат настроек, ссылок и расширений, импорт из Obsidian и VS Code, поддержка экранных дикторов |

## 📚 Документация

- [Горячие клавиши](keymap.md)
- [Настройки и свои языки](settings.md)
- [Как устроен код](architecture.md)
- [Как всё начиналось: решения версии 0.1](stage-1.md)
- [История изменений](CHANGELOG.md)
- 🇬🇧 [English docs](../../README.md)

## 🤝 Участие

Нашли ошибку или чего-то не хватает? [Создайте issue](https://github.com/senzukisu/reicod/issues/new).
В ReiCod туда же ведёт Справка → *Сообщить об ошибке*.

<div align="center">
<br>
<sub>Лицензия MIT · JetBrains Mono — SIL Open Font License · сделано на 🦀</sub>
</div>
