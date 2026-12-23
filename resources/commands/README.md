# Как добавить команду

Быстрый способ: `python new_command.py` из корня проекта.

Вручную: создайте папку `resources/commands/youtube/` и в ней `command.toml`:

```toml
[[commands]]
url = "https://youtube.com"
phrases = ["открой ютуб", "включи ютуб"]
```

Вместо `url` можно указать:

- `open = 'C:\Program Files\App\app.exe'` (программа, файл или папка; одинарные кавычки для путей Windows);
- `cli_cmd = "shutdown /s /t 60"` (команда консоли);
- `script = "script.lua"` (Lua-скрипт в той же папке).

Необязательные поля: `id` (по умолчанию имя папки), `type` (определяется сам), `sounds`.
Фразы по языкам: `phrases.ru = [...]`, `phrases.en = [...]`.
Папки, начинающиеся с `_`, не загружаются.

После изменений: `python post_build.py --sync`, затем перезапуск Jarvis.
`--sync` удаляет из `target/` файлы, которых нет в `resources/`, поэтому правьте команды только в `resources/`.

Ошибки в командах пишутся в лог Jarvis.
