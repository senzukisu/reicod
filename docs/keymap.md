# ⌨️ Keyboard shortcuts

[Русская версия](ru/keymap.md)

These are the defaults (the **VS Code** preset). To pick **JetBrains** or **Sublime Text**
instead, go to Settings → Keyboard shortcuts → *Base keymap*, or set `keymap` under
`[ui]` in `settings.toml`. The change applies right away. A preset only changes the keys
listed [below](#presets); everything else stays the same.

> [!TIP]
> Every command is in the palette (`Ctrl+Shift+P`) next to its current shortcut. When
> unsure, start there.

## Everywhere

| Keys | Action |
|---|---|
| `Ctrl+Shift+P`, `F1` | Command palette |
| `Ctrl+P` | Open a file by name |
| `Ctrl+Shift+F` | Search the project: code and notes |
| `Ctrl+Shift+G` | Git panel; `Enter` in its message box commits |
| `` Ctrl+` `` | Show / hide the terminal |
| `` Ctrl+Shift+` `` | New terminal |
| `Ctrl+O` | Open a folder |
| `Ctrl+,` | Settings |
| `Ctrl+Shift+E` | Focus the file tree |
| `Ctrl+K`, then `Ctrl+T` | Dark / light theme |
| `Ctrl+Q` | Quit |
| `Esc` | Close a menu |

## Notes

| Keys | Action |
|---|---|
| `Ctrl+click`, `F12` on a `[[link]]` | Open the note (a missing one is created) |
| `[[` | Suggest note names (`↑` `↓`, `Enter` or `Tab` to insert, `Esc` to close) |
| `Ctrl+Shift+V` | Show / hide the preview |
| `Ctrl+Alt+N` | New note |
| `Ctrl+Alt+T` | Notes by tag |
| `Ctrl+Alt+B` | Show / hide the note panel |

## Debugger

| Keys | Action |
|---|---|
| `F9`, or a click on the line numbers | Set / clear a breakpoint |
| `F5` | Start debugging, or continue when paused |
| `Shift+F5` | Stop |
| `F6` | Pause |
| `F10` / `F11` / `Shift+F11` | Step over / into / out |

## Tabs and splits

| Keys | Action |
|---|---|
| `Ctrl+W` | Close the tab (in an empty pane, close the pane) |
| `Ctrl+Tab`, `Ctrl+PageDown` | Next tab |
| `Ctrl+Shift+Tab`, `Ctrl+PageUp` | Previous tab |
| `Ctrl+\` | Split right |
| `Ctrl+K`, then `Ctrl+\` | Split down |
| Middle click | Close a tab |

## Editor

| Keys | Action |
|---|---|
| Arrows | Move (with `Shift`, select) |
| `Ctrl+←` / `Ctrl+→` | By word (with `Shift`, select) |
| `Home` / `End` | Line start (first non-blank first) / line end |
| `Ctrl+Home` / `Ctrl+End` | Start / end of the document |
| `Ctrl+A` | Select all |
| `Ctrl+Backspace` / `Ctrl+Delete` | Delete a word |
| `Ctrl+Shift+K` | Delete line |
| `Shift+Alt+↓` | Duplicate line |
| `Alt+↑` / `Alt+↓` | Move line up / down |
| `Ctrl+C` / `Ctrl+X` | Copy / cut (the whole line if nothing is selected) |
| `Ctrl+V` | Paste |
| `Ctrl+Z` | Undo |
| `Ctrl+Shift+Z`, `Ctrl+Y` | Redo |
| `Ctrl+S` | Save |

## Find and replace

| Keys | Action |
|---|---|
| `Ctrl+F` | Find (the selection goes into the field) |
| `Ctrl+H` | Find and replace |
| `Enter`, `F3` | Next match |
| `Shift+Enter`, `Shift+F3` | Previous match |
| `Alt+C` / `Alt+W` / `Alt+R` | Match case / whole word / regex |
| `Enter` in the replace field | Replace and go to the next one |
| `Ctrl+Alt+Enter` | Replace all |
| `Esc` | Close |

## Palette, file finder, branch switcher

| Keys | Action |
|---|---|
| `↑` / `↓` | Move the selection |
| `Enter` | Run / open / switch |
| `Esc` | Close |

## Settings window

| Keys | Action |
|---|---|
| `Ctrl+F` | Go to the search field |
| `↑` / `↓` in the search field | Previous / next page |
| `Esc` | Clear the search, then close the window |

## File tree

| Keys | Action |
|---|---|
| `↑` / `↓` | Previous / next item |
| `→` / `←` | Expand / collapse, or go to the child / parent |
| `Enter`, `Space` | Open a file / toggle a folder |
| `Esc` | Back to the editor |
| `F5` | Re-read from disk |

## Terminal

Every key goes to the shell except the global ones above. `Ctrl+V` pastes and the
wheel scrolls back through the history. In `less`, `vim` and the like, the wheel sends
arrow keys.

## Presets

| Action | VS Code | JetBrains | Sublime Text |
|---|---|---|---|
| Command palette | `Ctrl+Shift+P` | `Ctrl+Shift+A` | `Ctrl+Shift+P` |
| Open a file | `Ctrl+P` | `Ctrl+Shift+N` | `Ctrl+P` |
| Settings | `Ctrl+,` | `Ctrl+Alt+S` | `Ctrl+,` |
| Terminal | `` Ctrl+` `` | `Alt+F12` | `` Ctrl+` `` |
| File tree | `Ctrl+B` | `Alt+1` | `Ctrl+K Ctrl+B` |
| Close tab | `Ctrl+W` | `Ctrl+F4` | `Ctrl+W` |
| Next / previous tab | `Ctrl+Tab` | `Alt+→` / `Alt+←` | `Ctrl+PageDown` / `Ctrl+PageUp` |
| Replace | `Ctrl+H` | `Ctrl+R` | `Ctrl+H` |
| Delete line | `Ctrl+Shift+K` | `Ctrl+Y` | `Ctrl+Shift+K` |
| Duplicate line | `Shift+Alt+↓` | `Ctrl+D` | `Ctrl+Shift+D` |
| Move line | `Alt+↑` / `Alt+↓` | `Ctrl+Shift+↑` / `↓` | `Ctrl+Shift+↑` / `↓` |

## Mouse

| Action | Result |
|---|---|
| Click / `Shift`+click | Place the cursor / extend the selection |
| Double / triple click | Select a word / a line |
| Drag a tab | Reorder, or move it to another pane |
| Click the branch in the title bar | Branches, stashes, worktrees |
| Click the avatar | Account menu |
