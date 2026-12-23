#!/usr/bin/env python3
"""Создаёт новую голосовую команду в resources/commands/<id>/command.toml."""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent / "resources" / "commands"

TYPES = {
    "1": ("url", "Адрес сайта (https://...)"),
    "2": ("open", "Путь к программе, файлу или папке"),
    "3": ("cli_cmd", "Команда консоли"),
    "4": ("script", None),
}

LUA = """jarvis.log("info", "Команда выполнена: " .. jarvis.context.phrase)
jarvis.audio.play_ok()

return { chain = true }
"""


def ask(prompt):
    while True:
        value = input(f"{prompt}: ").strip()
        if value:
            return value


def main():
    name = ask("Имя команды (латиницей, например youtube)")
    if not re.fullmatch(r"[a-z0-9][a-z0-9_]*", name):
        sys.exit("Только a-z, 0-9 и _ (не в начале).")
    folder = ROOT / name
    if folder.exists():
        sys.exit(f"Уже существует: {folder}")

    choice = ask("Что делает? 1 - сайт, 2 - программа/файл, 3 - консоль, 4 - Lua-скрипт")
    if choice not in TYPES:
        sys.exit("Нужно ввести 1, 2, 3 или 4.")
    field, prompt = TYPES[choice]
    value = ask(prompt) if prompt else "script.lua"

    phrases = [p.strip() for p in ask("Фразы через запятую").split(",") if p.strip()]
    if not phrases:
        sys.exit("Нужна хотя бы одна фраза.")

    # JSON-строки и списки строк являются корректным TOML
    toml = "\n".join([
        "[[commands]]",
        f"{field} = {json.dumps(value, ensure_ascii=False)}",
        f"phrases = {json.dumps(phrases, ensure_ascii=False)}",
        'sounds = ["ok1", "ok2", "ok3"]',
        "",
    ])

    folder.mkdir(parents=True)
    (folder / "command.toml").write_text(toml, encoding="utf-8")
    if field == "script":
        (folder / "script.lua").write_text(LUA, encoding="utf-8")

    print(f"\nГотово: {folder}")
    print("Дальше: python post_build.py --sync и перезапустите Jarvis.")


if __name__ == "__main__":
    main()
