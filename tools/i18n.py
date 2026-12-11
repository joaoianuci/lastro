#!/usr/bin/env python3
"""Textos da interface do Lastro em 10 idiomas.

Fonte: i18n/<idioma>.json (pt-BR é o original). Este script gera os arquivos de cada plataforma
e confere que nada falta:

    python3 tools/i18n.py generate   # escreve Android strings.xml e macOS .lproj
    python3 tools/i18n.py check      # sai com erro se faltar chave, idioma ou placeholder

Cada plataforma recebe só as chaves que o seu código usa:
- Android: R.string.<chave> e R.plurals.<chave> em android/app/src/main/java/app/lastro/wallet/*.kt
- macOS:   L("<chave>") e LP("<chave>") em app/Sources/Lastro/*.swift
"""
import json
import plistlib
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CATALOG = ROOT / "i18n"
KOTLIN = ROOT / "android/app/src/main/java/app/lastro/wallet"
SWIFT = ROOT / "app/Sources/Lastro"
ANDROID_RES = ROOT / "android/app/src/main/res"
MAC_RES = SWIFT / "Resources"

SOURCE = "pt-BR"
LANGS = ["pt-BR", "en", "es", "zh-Hans", "hi", "ar", "fr", "ru", "ja", "de"]
# Categorias de plural (CLDR) que cada idioma precisa ter.
PLURALS = {
    "pt-BR": ["one", "many", "other"], "en": ["one", "other"], "es": ["one", "many", "other"],
    "zh-Hans": ["other"], "hi": ["one", "other"], "ar": ["zero", "one", "two", "few", "many", "other"],
    "fr": ["one", "many", "other"], "ru": ["one", "few", "many", "other"], "ja": ["other"], "de": ["one", "other"],
}
NOT_TRANSLATED = {"app_name": "Lastro"}  # só Android, igual em todos os idiomas

PLACEHOLDER = re.compile(r"%(\d)\$([sd])|\{hash\}")


def android_dir(lang):
    if lang == SOURCE:
        return "values"
    if lang == "zh-Hans":
        return "values-b+zh+Hans"
    return "values-" + lang


def placeholders(text):
    return sorted(m.group(0) for m in PLACEHOLDER.finditer(text))


def load_catalog():
    return {lang: json.loads((CATALOG / f"{lang}.json").read_text(encoding="utf-8"))
            for lang in LANGS if (CATALOG / f"{lang}.json").exists()}


def used_keys():
    kotlin = "\n".join(p.read_text(encoding="utf-8") for p in sorted(KOTLIN.glob("*.kt")))
    swift = "\n".join(p.read_text(encoding="utf-8") for p in sorted(SWIFT.glob("*.swift")))
    android = {(kind, key) for kind, key in re.findall(r"\bR\.(string|plurals)\.(\w+)", kotlin)}
    mac = {("plurals" if fn == "LP" else "string", key) for fn, key in re.findall(r"\b(LP?)\(\"(\w+)\"", swift)}
    return android, mac


# ---------------- Android ----------------

def android_escape(text):
    text = text.replace("\\", "\\\\").replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
    text = text.replace("'", "\\'").replace('"', '\\"').replace("\n", "\\n")
    if text[:1] in "@?":
        text = "\\" + text
    return text


def android_xml(lang, entries, keys):
    lines = ['<?xml version="1.0" encoding="utf-8"?>',
             f"<!-- Gerado por tools/i18n.py a partir de i18n/{lang}.json. Não edite à mão. -->"]
    if lang == SOURCE:
        lines.append('<resources xmlns:tools="http://schemas.android.com/tools" tools:locale="pt">')
        for key, value in NOT_TRANSLATED.items():
            lines.append(f'    <string name="{key}" translatable="false">{android_escape(value)}</string>')
    else:
        lines.append("<resources>")
    for kind, key in sorted(keys, key=lambda k: k[1]):
        value = entries[key]
        if kind == "string":
            lines.append(f'    <string name="{key}">{android_escape(value)}</string>')
        else:
            lines.append(f'    <plurals name="{key}">')
            for quantity in PLURALS[lang]:
                lines.append(f'        <item quantity="{quantity}">{android_escape(value[quantity])}</item>')
            lines.append("    </plurals>")
    lines.append("</resources>")
    return "\n".join(lines) + "\n"


# ---------------- macOS ----------------

def to_apple(text, plural=False):
    if plural:  # dentro de um plural há um só número
        return PLACEHOLDER.sub(lambda m: "%ld" if m.group(2) == "d" else m.group(0), text)
    return PLACEHOLDER.sub(lambda m: m.group(0) if not m.group(1) else
                           f"%{m.group(1)}${'@' if m.group(2) == 's' else 'ld'}", text)


def strings_escape(text):
    return text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")


def mac_files(lang, entries, keys):
    lines = [f"/* Gerado por tools/i18n.py a partir de i18n/{lang}.json. Não edite à mão. */"]
    plurals = {}
    for kind, key in sorted(keys, key=lambda k: k[1]):
        value = entries[key]
        if kind == "string":
            lines.append(f'"{key}" = "{strings_escape(to_apple(value))}";')
        else:
            rule = {"NSStringFormatSpecTypeKey": "NSStringPluralRuleType", "NSStringFormatValueTypeKey": "ld"}
            for quantity in PLURALS[lang]:
                rule[quantity] = to_apple(value[quantity], plural=True)
            plurals[key] = {"NSStringLocalizedFormatKey": "%#@n@", "n": rule}
    strings = "\n".join(lines) + "\n"
    stringsdict = plistlib.dumps(plurals, sort_keys=True).decode("utf-8")
    return strings, stringsdict


# ---------------- gerar / conferir ----------------

def outputs(catalog, android, mac):
    files = {}
    for lang in LANGS:
        entries = catalog[lang]
        files[ANDROID_RES / android_dir(lang) / "strings.xml"] = android_xml(lang, entries, android)
        strings, stringsdict = mac_files(lang, entries, mac)
        files[MAC_RES / f"{lang}.lproj" / "Localizable.strings"] = strings
        files[MAC_RES / f"{lang}.lproj" / "Localizable.stringsdict"] = stringsdict
    return files


def check_catalog(catalog, android, mac):
    problems = []
    source = catalog.get(SOURCE)
    if source is None:
        return [f"falta i18n/{SOURCE}.json"]
    for lang in LANGS:
        if lang not in catalog:
            problems.append(f"falta i18n/{lang}.json")
            continue
        entries = catalog[lang]
        missing = set(source) - set(entries)
        extra = set(entries) - set(source)
        problems += [f"{lang}: falta a chave {k}" for k in sorted(missing)]
        problems += [f"{lang}: chave a mais {k}" for k in sorted(extra)]
        for key in sorted(set(source) & set(entries)):
            src, value = source[key], entries[key]
            if isinstance(src, dict) != isinstance(value, dict):
                problems.append(f"{lang}/{key}: tipo diferente do original (texto x plural)")
                continue
            if isinstance(src, str):
                if not value.strip():
                    problems.append(f"{lang}/{key}: vazio")
                elif placeholders(value) != placeholders(src):
                    problems.append(f"{lang}/{key}: placeholders {placeholders(value)} ≠ {placeholders(src)}")
                continue
            if sorted(value) != sorted(PLURALS[lang]):
                problems.append(f"{lang}/{key}: plurais {sorted(value)} ≠ {sorted(PLURALS[lang])}")
            for quantity, form in value.items():
                if not form.strip():
                    problems.append(f"{lang}/{key}[{quantity}]: vazio")
                elif placeholders(form) != ["%1$d"]:
                    problems.append(f"{lang}/{key}[{quantity}]: o plural precisa de exatamente um %1$d")
    # Chave montada em tempo de execução não é vista aqui e sairia crua na tela: só chave literal.
    for path in sorted(SWIFT.glob("*.swift")):
        if path.name == "Localization.swift":  # onde L() e LP() são definidos
            continue
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            for call in re.findall(r"\bLP?\((?!\"\w+\")[^)]*", line):
                if not line.lstrip().startswith(("func ", "///", "//")):
                    problems.append(f"{path.name}:{number}: L()/LP() precisa de uma chave literal: {call.strip()}")
    for platform, keys in (("Android", android), ("macOS", mac)):
        for kind, key in sorted(keys, key=lambda k: k[1]):
            if key not in source:
                problems.append(f"{platform}: o código usa {key}, que não existe em i18n/{SOURCE}.json")
            elif (kind == "plurals") != isinstance(source[key], dict):
                problems.append(f"{platform}: {key} usado como {kind}, mas no catálogo é "
                                f"{'plural' if isinstance(source[key], dict) else 'texto'}")
    return problems


def read_android(path):
    tree = ET.parse(path)
    result = {}
    for node in tree.getroot():
        name = node.get("name")
        if node.get("translatable") == "false":
            continue
        if node.tag == "string":
            result[name] = [placeholders(node.text or "")]
        elif node.tag == "plurals":
            result[name] = [placeholders(item.text or "") for item in node]
    return result


def read_mac(folder):
    result = {}
    strings = (folder / "Localizable.strings").read_text(encoding="utf-8")
    apple = re.compile(r"%\d\$[@d]|%\d\$ld|%ld|\{hash\}")
    for key, value in re.findall(r'^"(\w+)" = "((?:[^"\\]|\\.)*)";$', strings, re.M):
        result[key] = [sorted(apple.findall(value))]
    for key, entry in plistlib.loads((folder / "Localizable.stringsdict").read_bytes()).items():
        rule = entry["n"]
        result[key] = [sorted(apple.findall(v)) for q, v in rule.items() if not q.startswith("NSString")]
    return result


def check_platform_files(android, mac):
    """Confere os arquivos que vão de fato para os apps, não só o catálogo."""
    problems = []
    for platform, reader, where, keys in (
        ("Android", read_android, lambda lang: ANDROID_RES / android_dir(lang) / "strings.xml", android),
        ("macOS", read_mac, lambda lang: MAC_RES / f"{lang}.lproj", mac),
    ):
        tables = {}
        for lang in LANGS:
            path = where(lang)
            if not path.exists():
                problems.append(f"{platform}: falta {path.relative_to(ROOT)}")
                continue
            tables[lang] = reader(path)
        source = tables.get(SOURCE, {})
        expected = {key for _, key in keys}
        if set(source) != expected:
            problems.append(f"{platform}: {SOURCE} tem {sorted(set(source) ^ expected)} fora do esperado")
        for lang, table in tables.items():
            for key in sorted(set(source) - set(table)):
                problems.append(f"{platform}/{lang}: falta {key}")
            for key in sorted(set(table) - set(source)):
                problems.append(f"{platform}/{lang}: sobra {key}")
            for key in sorted(set(source) & set(table)):
                want = source[key][-1]  # plural: a forma "other" do original
                for got in table[key]:
                    if got != want:
                        problems.append(f"{platform}/{lang}/{key}: placeholders {got} ≠ {want}")
    return problems


def main(command):
    catalog = load_catalog()
    android, mac = used_keys()
    problems = check_catalog(catalog, android, mac)
    if command == "generate":
        if problems:
            print("\n".join(problems))
            return 1
        for path, content in outputs(catalog, android, mac).items():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8")
        print(f"Gerado: {len(LANGS)} idiomas, Android {len(android)} chaves, macOS {len(mac)} chaves.")
        return 0
    if command == "check":
        if not problems:
            for path, content in outputs(catalog, android, mac).items():
                if not path.exists() or path.read_text(encoding="utf-8") != content:
                    problems.append(f"{path.relative_to(ROOT)} está desatualizado: rode tools/i18n.py generate")
            problems += check_platform_files(android, mac)
        unused = set(catalog.get(SOURCE, {})) - {k for _, k in android | mac}
        if unused:
            print(f"Aviso: chaves sem uso no código: {', '.join(sorted(unused))}")
        if problems:
            print("\n".join(problems))
            print(f"FALHOU: {len(problems)} problema(s).")
            return 1
        print(f"OK: {len(LANGS)} idiomas; Android {len(android)} chaves, macOS {len(mac)} chaves; "
              "todas presentes e com os mesmos placeholders do pt-BR.")
        return 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1] if len(sys.argv) > 1 else ""))
