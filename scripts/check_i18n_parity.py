#!/usr/bin/env python3
"""Deterministic i18n parity, format-specifier, RTL, picker, and Spina-output verifier."""

from __future__ import annotations

import json
import pathlib
import re
import sys
import xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parent.parent

EXPECTED_LOCALES: tuple[str, ...] = (
    "en",
    "zh",
    "zh-Hant",
    "ja",
    "ko",
    "es",
    "fr",
    "de",
    "it",
    "pt-BR",
    "ru",
    "uk",
    "pl",
    "nl",
    "sv",
    "tr",
    "ar",
    "he",
    "hi",
    "id",
    "th",
    "vi",
)

RTL_LOCALES = {"ar", "he"}
# Full printf/brace token grammar; any lone `%` not matching a valid directive is rejected.
VALID_PLACEHOLDER_RE = re.compile(
    r"%%"
    r"|%(?:[1-9][0-9]*\$)?[-+#0 ]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?(?:hh|h|ll|l|q|L|z|t|j)?[@diouxXfFeEgGaAcCsSp]"
    r"|\{[A-Za-z0-9_.-]+\}"
)
BAD_SENTINEL_RE = re.compile(r"\b(TODO|TBD|FIXME|MISSING|FALLBACK|TRANSLATE_ME)\b")

# Core UI keys explicitly asserted to differ from English in every non-English locale.
MUST_TRANSLATE_KEYS: tuple[str, ...] = (
    "nav.tuner",
    "nav.chords",
    "nav.settings",
    "nav.startListening",
    "tuner.waitingMic",
    "tuner.inTune",
    "tuner.chimePauseBadge",
    "tuner.micPausedBriefly",
    "tuner.allTuned",
    "chords.title",
    "practice.title",
    "settings.language",
    "errors.micDenied",
    "errors.openMicSettings",
    "shortcuts.menuTitle",
)


def parse_placeholders(value: str) -> tuple[list[str], list[str]]:
    """Return (valid_tokens, invalid_percent_fragments)."""
    tokens: list[str] = []
    invalid: list[str] = []
    pos = 0
    while pos < len(value):
        if value[pos] == "%":
            m = VALID_PLACEHOLDER_RE.match(value, pos)
            if m:
                tokens.append(m.group(0))
                pos = m.end()
                continue
            invalid.append(value[pos : min(len(value), pos + 6)])
            pos += 1
        elif value[pos] == "{":
            m = VALID_PLACEHOLDER_RE.match(value, pos)
            if m:
                tokens.append(m.group(0))
                pos = m.end()
                continue
            invalid.append(value[pos : min(len(value), pos + 10)])
            pos += 1
        else:
            pos += 1
    return tokens, invalid


def flatten_strict(obj: dict, prefix: str = "") -> tuple[dict[str, str], list[str]]:
    """Flatten nested JSON dicts while rejecting dotted keys, collisions, and non-strings."""
    out: dict[str, str] = {}
    errs: list[str] = []
    for k, v in obj.items():
        if not k:
            errs.append(f"empty key segment forbidden at prefix {prefix!r}")
            continue
        if "." in k:
            errs.append(f"dotted key forbidden: {(prefix + '.' + k).lstrip('.')!r}")
        path = f"{prefix}.{k}" if prefix else k
        if isinstance(v, dict):
            sub, sub_errs = flatten_strict(v, path)
            errs.extend(sub_errs)
            for sk, sv in sub.items():
                if sk in out:
                    errs.append(f"flattening collision on {sk!r}")
                out[sk] = sv
        elif isinstance(v, str):
            if path in out:
                errs.append(f"flattening collision on {path!r}")
            out[path] = v
        else:
            errs.append(f"non-string leaf value at {path!r}: {type(v).__name__}")
    return out, errs


def expected_android_dir(code: str) -> str:
    if code == "en":
        return "values"
    if code == "pt-BR":
        return "values-pt-rBR"
    return "values-b+" + code.replace("-", "+")


def expected_windows_dir(code: str) -> str:
    return {"en": "en-US", "ja": "ja-JP"}.get(code, code)


def extract_swift_lang_cases(text: str) -> set[str]:
    m = re.search(r"public enum TonusLang[^{]+\{(.*?)public var id:", text, re.DOTALL)
    if not m:
        return set()
    out: set[str] = set()
    for line in m.group(1).splitlines():
        line = line.strip()
        if not line.startswith("case "):
            continue
        for part in line[5:].split(","):
            part = part.strip()
            if "=" in part:
                out.add(part.split("=", 1)[1].strip().strip('"'))
            elif part:
                out.add(part)
    return out


def extract_block_codes(text: str, marker: str, end_marker: str, pat: str) -> set[str]:
    start = text.find(marker)
    if start < 0:
        return set()
    end = text.find(end_marker, start)
    if end < 0:
        return set()
    return set(re.findall(pat, text[start:end]))


def parse_po_keys(path: pathlib.Path) -> dict[str, str]:
    text = path.read_text(encoding="utf-8")
    entries: dict[str, str] = {}
    ctx: str | None = None
    msgstr_lines: list[str] = []
    in_msgstr = False

    def flush() -> None:
        if ctx:
            entries[ctx] = "".join(msgstr_lines)

    for line in text.splitlines():
        if line.startswith("msgctxt "):
            flush()
            ctx = json.loads(line[len("msgctxt ") :])
            msgstr_lines = []
            in_msgstr = False
        elif line.startswith("msgstr "):
            msgstr_lines = [json.loads(line[len("msgstr ") :])]
            in_msgstr = True
        elif in_msgstr and line.startswith('"'):
            msgstr_lines.append(json.loads(line))
        elif line.strip() == "":
            flush()
            ctx = None
            msgstr_lines = []
            in_msgstr = False
    flush()
    return entries


def check_contract_and_generated(root: pathlib.Path) -> tuple[list[str], int, int]:
    errors: list[str] = []
    i18n_dir = root / "contracts" / "i18n"
    actual_files = sorted(p.stem for p in i18n_dir.glob("*.json"))
    expected_sorted = sorted(EXPECTED_LOCALES)
    if actual_files != expected_sorted:
        missing = sorted(set(expected_sorted) - set(actual_files))
        extra = sorted(set(actual_files) - set(expected_sorted))
        errors.append(f"contracts/i18n locale set mismatch: missing={missing}, extra={extra}")

    en_raw = json.loads((i18n_dir / "en.json").read_text(encoding="utf-8"))
    en_flat, en_struct_errs = flatten_strict(en_raw)
    errors.extend(f"en: {e}" for e in en_struct_errs)
    en_keys = set(en_flat.keys())
    en_ph_map: dict[str, list[str]] = {}
    for k, ev in en_flat.items():
        toks, bad = parse_placeholders(ev)
        if bad:
            errors.append(f"en.{k}: invalid format directive(s) {bad}")
        en_ph_map[k] = toks

    contracts_by_locale: dict[str, dict[str, str]] = {}
    for code in EXPECTED_LOCALES:
        path = i18n_dir / f"{code}.json"
        if not path.exists():
            continue
        flat, struct_errs = flatten_strict(json.loads(path.read_text(encoding="utf-8")))
        errors.extend(f"{code}: {e}" for e in struct_errs)
        contracts_by_locale[code] = flat
        keys = set(flat.keys())
        missing = sorted(en_keys - keys)
        extra = sorted(keys - en_keys)
        if missing:
            errors.append(f"{code}: missing {len(missing)} key(s): {missing[:10]}")
        if extra:
            errors.append(f"{code}: extra {len(extra)} key(s): {extra[:10]}")

        for key in sorted(en_keys & keys):
            lv = flat[key]
            if not lv.strip():
                errors.append(f"{code}.{key}: empty value")
                continue
            if BAD_SENTINEL_RE.search(lv):
                errors.append(f"{code}.{key}: contains untranslated sentinel in {lv!r}")
            lv_ph, bad = parse_placeholders(lv)
            if bad:
                errors.append(f"{code}.{key}: invalid format directive(s) {bad}")
            if lv_ph != en_ph_map[key]:
                errors.append(f"{code}.{key}: placeholder mismatch {lv_ph} != {en_ph_map[key]}")

        if code != "en":
            for key in MUST_TRANSLATE_KEYS:
                if key in flat and key in en_flat and flat[key] == en_flat[key]:
                    errors.append(f"{code}.{key}: untranslated (matches en.json {en_flat[key]!r})")
            if flat.get("tuner.chimePauseBadge") == flat.get("tuner.micPausedBriefly"):
                errors.append(f"{code}: chimePauseBadge and micPausedBriefly must stay distinct")

        if code in RTL_LOCALES:
            peg_a11y = flat.get("tuner.capoPegA11y", "")
            if "\u2066%@ → %@\u2069" not in peg_a11y:
                errors.append(f"{code}.tuner.capoPegA11y: must isolate LTR pitch transition '\\u2066%@ → %@\\u2069', got {peg_a11y!r}")

    # Schema and route manifests
    schema = json.loads((root / "contracts" / "schema_v1.json").read_text(encoding="utf-8"))
    if set(schema["properties"]["language"]["enum"]) != set(EXPECTED_LOCALES):
        errors.append("contracts/schema_v1.json language enum mismatch")
    routes = json.loads((root / "contracts" / "faber.routes.json").read_text(encoding="utf-8"))
    if set(routes["locales"]) != set(EXPECTED_LOCALES):
        errors.append("contracts/faber.routes.json locales mismatch")

    # 6-platform declarations, pickers, and RTL wiring
    apple_models = (root / "apple/Shared/Models/TonusModels.swift").read_text(encoding="utf-8")
    apple_settings = (root / "apple/Shared/Views/SettingsView.swift").read_text(encoding="utf-8")
    apple_root = (root / "apple/Shared/Views/TonusRootView.swift").read_text(encoding="utf-8")
    apple_app = (root / "apple/Shared/TonusApp.swift").read_text(encoding="utf-8")
    android_models = (root / "android/tonus-core/src/main/kotlin/com/lixiaolai/tonus/core/TonusModels.kt").read_text(encoding="utf-8")
    android_settings = (root / "android/app/src/main/kotlin/com/lixiaolai/tonus/ui/screens/SettingsScreen.kt").read_text(encoding="utf-8")
    android_main = (root / "android/app/src/main/kotlin/com/lixiaolai/tonus/MainActivity.kt").read_text(encoding="utf-8")
    android_headstock = (root / "android/app/src/main/kotlin/com/lixiaolai/tonus/ui/components/HeadstockCanvas.kt").read_text(encoding="utf-8")
    web_app = (root / "web/src/app.ts").read_text(encoding="utf-8")
    web_css = (root / "web/styles.css").read_text(encoding="utf-8")
    linux_state = (root / "linux/src/state.rs").read_text(encoding="utf-8")
    linux_views = (root / "linux/src/views.rs").read_text(encoding="utf-8")
    linux_main = (root / "linux/src/main.rs").read_text(encoding="utf-8")
    win_contracts = (root / "windows/Tonus.App/Contracts.cs").read_text(encoding="utf-8")
    win_views = (root / "windows/Tonus.App/MainWindow.Views.cs").read_text(encoding="utf-8")
    win_theme = (root / "windows/Tonus.App/MainWindow.Theme.cs").read_text(encoding="utf-8")
    store_schema = (root / "core/tonus-store/src/schema.rs").read_text(encoding="utf-8")

    decl_sets = {
        "core-store": extract_block_codes(store_schema, "pub const SUPPORTED_LANGUAGES", "];", r'"([A-Za-z-]+)"'),
        "apple": extract_swift_lang_cases(apple_models),
        "android": extract_block_codes(android_models, "enum class TonusLang", ";", r'\("([A-Za-z-]+)",'),
        "web": extract_block_codes(web_app, "const SUPPORTED_LANGS", "];", r'\["([A-Za-z-]+)",'),
        "linux": extract_block_codes(linux_state, "pub const SUPPORTED_LANGS", "];", r'\("([A-Za-z-]+)",'),
        "windows": extract_block_codes(win_contracts, "public static readonly (string Code, string NativeName)[] SupportedLangs", "];", r'\("([A-Za-z-]+)",'),
    }
    for label, found in decl_sets.items():
        if found != set(EXPECTED_LOCALES):
            errors.append(f"{label}: locale set mismatch missing={sorted(set(EXPECTED_LOCALES) - found)} extra={sorted(found - set(EXPECTED_LOCALES))}")

    # Verify Settings pickers bind dynamically to the 22-locale sets (not hardcoded 4-item lists)
    picker_checks = [
        ("apple picker", apple_settings, "ForEach(TonusLang.allCases)"),
        ("apple menu style", apple_settings, ".pickerStyle(.menu)"),
        ("android picker", android_settings, "TonusLang.entries.forEach"),
        ("android dropdown", android_settings, "DropdownMenu("),
        ("web select", web_app, 'id="lang-select"'),
        ("web dynamic options", web_app, "SUPPORTED_LANGS.map"),
        ("linux comborow", linux_views, "crate::state::SUPPORTED_LANGS.iter()"),
        ("windows combobox", win_views, "TonusAppState.SupportedLangs"),
        ("android persisted @SerialName", android_models, '@SerialName("language") @JsonNames("lang", "tuner_lang_v1") val lang: String'),
    ]
    for label, content, needle in picker_checks:
        if needle not in content:
            errors.append(f"{label}: missing required wiring {needle!r}")

    # Verify exact RTL locale sets and effective direction wiring across all 6 platforms
    android_enum_block = re.search(r"enum class TonusLang[^{]+\{(.*?);", android_models, re.DOTALL)
    android_rtl_codes = set(
        re.findall(r'\("([A-Za-z-]+)",\s*"[^"]+",\s*isRtl\s*=\s*true\)', android_enum_block.group(1))
    ) if android_enum_block else set()
    if android_rtl_codes != RTL_LOCALES:
        errors.append(f"android RTL set mismatch: got {sorted(android_rtl_codes)}, expected {sorted(RTL_LOCALES)}")
    if "val isRtl: Boolean = false" not in android_models:
        errors.append("android TonusLang default isRtl must be false")

    rtl_checks = [
        ("apple isRTL", apple_models, "public var isRTL: Bool { self == .ar || self == .he }"),
        ("apple root RTL", apple_root, ".environment(\\.layoutDirection, store.lang.isRTL ? .rightToLeft : .leftToRight)"),
        ("android root RTL", android_main, "LocalLayoutDirection provides if (store.lang.isRtl) LayoutDirection.Rtl else LayoutDirection.Ltr"),
        ("android headstock LTR", android_headstock, "LocalLayoutDirection provides LayoutDirection.Ltr"),
        ("web RTL_LANGS", web_app, 'new Set<LangCode>(["ar", "he"])'),
        ("web documentElement.dir", web_app, 'document.documentElement.dir = RTL_LANGS.has(state.lang) ? "rtl" : "ltr"'),
        ("web switch RTL CSS", web_css, ':root[dir="rtl"] .tonus-switch[aria-checked="true"] .tonus-switch-thumb'),
        ("linux is_rtl_lang", linux_state, 'matches!(lang, "ar" | "he")'),
        ("linux startup RTL", linux_main, "gtk4::Widget::set_default_direction(if crate::state::is_rtl_lang(&state_rc.borrow().lang) {\n            gtk4::TextDirection::Rtl\n        } else {\n            gtk4::TextDirection::Ltr\n        });"),
        ("linux refresh RTL", linux_main, "gtk4::Widget::set_default_direction(if crate::state::is_rtl_lang(&lg) {\n                    gtk4::TextDirection::Rtl\n                } else {\n                    gtk4::TextDirection::Ltr\n                });"),
        ("windows IsRtlLang", win_contracts, 'lang is "ar" or "he"'),
        ("windows FlowDirection", win_theme, "root.FlowDirection = TonusAppState.IsRtlLang(_state.Lang) ? FlowDirection.RightToLeft : FlowDirection.LeftToRight;"),
    ]
    for label, content, needle in rtl_checks:
        if needle not in content:
            errors.append(f"{label}: missing required RTL wiring {needle!r}")
    apple_scene_rtl_count = apple_app.count(".environment(\\.layoutDirection, store.lang.isRTL ? .rightToLeft : .leftToRight)")
    if apple_scene_rtl_count < 2:
        errors.append(f"apple TonusApp.swift: expected RTL override on BOTH MenuBarExtra and Settings scenes (found {apple_scene_rtl_count})")

    def check_gen_val(
        platform: str,
        code: str,
        key: str,
        val: str,
        is_android: bool = False,
        is_windows: bool = False,
    ) -> None:
        if not val.strip():
            errors.append(f"{platform} {code}.{key}: empty generated value")
            return
        if is_windows:
            # Spina 0.8.0+ emits .NET composite format placeholders ({0}, {1}, ...) and literal % in .resw.
            win_ph = re.findall(r"\{[0-9]+\}", val)
            stripped = re.sub(r"\{[0-9]+\}", "", val)
            if "{" in stripped or "}" in stripped:
                errors.append(f"{platform} {code}.{key}: invalid generated brace placeholder in {val!r}")
            exp_win = [f"{{{i}}}" for i in range(len([t for t in en_ph_map[key] if t != "%%"]))]
            if win_ph != exp_win:
                errors.append(f"{platform} {code}.{key}: placeholder mismatch {win_ph} != {exp_win}")
            return
        # Android XML escapes % -> % or positional %1$d; check exact token list via parse_placeholders.
        ph, bad = parse_placeholders(val)
        if bad:
            errors.append(f"{platform} {code}.{key}: invalid generated format directive(s) {bad} in {val!r}")
        if is_android:
            # Spina may convert %d/%@ -> %1$d/%1$s or keep raw %d/%@; compare normalized conversion specifiers & count.
            norm_gen = [re.sub(r"%[0-9]+\$", "%", t).replace("%s", "%@") for t in ph]
            norm_exp = [re.sub(r"%[0-9]+\$", "%", t).replace("%s", "%@") for t in en_ph_map[key]]
            if norm_gen != norm_exp:
                errors.append(f"{platform} {code}.{key}: placeholder mismatch {ph} != {en_ph_map[key]}")
        elif ph != en_ph_map[key]:
            errors.append(f"{platform} {code}.{key}: placeholder mismatch {ph} != {en_ph_map[key]}")

    # Verify actual CONTENT (key sets, non-empty values, AND placeholder signatures) of every Spina-generated catalog
    web_gen = json.loads((root / "web/generated/i18n.generated.json").read_text(encoding="utf-8"))
    if set(web_gen.get("locales", [])) != set(EXPECTED_LOCALES):
        errors.append("web/generated/i18n.generated.json locales metadata mismatch")
    web_messages = web_gen.get("messages", {})
    for code in EXPECTED_LOCALES:
        wkeys = web_messages.get(code, {})
        if set(wkeys.keys()) != en_keys:
            errors.append(f"web generated {code}: key mismatch missing={len(en_keys - set(wkeys))} extra={len(set(wkeys) - en_keys)}")
        for key in sorted(en_keys & set(wkeys.keys())):
            check_gen_val("web", code, key, str(wkeys[key]))

    xcstrings = json.loads((root / "apple/Generated/Localizable.xcstrings").read_text(encoding="utf-8"))
    xc_strings = xcstrings.get("strings", {})
    if set(xc_strings.keys()) != en_keys:
        errors.append(f"apple xcstrings: key set mismatch missing={len(en_keys - set(xc_strings))} extra={len(set(xc_strings) - en_keys)}")
    for code in EXPECTED_LOCALES:
        missing_xc = 0
        for key in en_keys:
            val = (
                xc_strings.get(key, {})
                .get("localizations", {})
                .get(code, {})
                .get("stringUnit", {})
                .get("value", "")
            )
            if not val.strip():
                missing_xc += 1
            else:
                check_gen_val("apple", code, key, val)
        if missing_xc:
            errors.append(f"apple xcstrings {code}: {missing_xc} missing/empty key(s)")

    android_name_to_key = {k.replace(".", "_").replace("-", "_").lower(): k for k in en_keys}
    android_expected_names = set(android_name_to_key.keys())
    win_name_to_key = {k.replace(".", "_").replace("-", "_"): k for k in en_keys}
    win_expected_names = set(win_name_to_key.keys())

    for code in EXPECTED_LOCALES:
        android_xml = root / "android/generated/res" / expected_android_dir(code) / "strings.xml"
        if not android_xml.exists():
            errors.append(f"Missing Android strings.xml: {android_xml.relative_to(root)}")
        else:
            tree = ET.parse(android_xml)
            found_android: dict[str, str] = {}
            for elem in tree.getroot().findall("string"):
                val = elem.text or ""
                if val.strip():
                    found_android[elem.attrib["name"]] = val
            if set(found_android.keys()) != android_expected_names:
                errors.append(
                    f"android {code}: key mismatch missing={len(android_expected_names - set(found_android))} "
                    f"extra={len(set(found_android) - android_expected_names)}"
                )
            for name in sorted(android_expected_names & set(found_android.keys())):
                check_gen_val("android", code, android_name_to_key[name], found_android[name], is_android=True)

        linux_po = root / "linux/generated/po" / f"{code}.po"
        if not linux_po.exists():
            errors.append(f"Missing Linux PO catalog: {linux_po.relative_to(root)}")
        else:
            po_entries = parse_po_keys(linux_po)
            non_empty_po = {k for k, v in po_entries.items() if v.strip()}
            if non_empty_po != en_keys:
                errors.append(
                    f"linux {code}.po: key mismatch missing={len(en_keys - non_empty_po)} "
                    f"extra={len(non_empty_po - en_keys)}"
                )
            for key in sorted(en_keys & non_empty_po):
                check_gen_val("linux", code, key, po_entries[key])

        win_resw = root / "windows/Generated/Strings" / expected_windows_dir(code) / "Resources.resw"
        if not win_resw.exists():
            errors.append(f"Missing Windows resw: {win_resw.relative_to(root)}")
        else:
            tree = ET.parse(win_resw)
            found_win: dict[str, str] = {}
            for data_el in tree.getroot().findall("data"):
                val_el = data_el.find("value")
                if val_el is not None and (val_el.text or "").strip():
                    found_win[data_el.attrib["name"]] = val_el.text or ""
            if set(found_win.keys()) != win_expected_names:
                errors.append(
                    f"windows {code}.resw: key mismatch missing={len(win_expected_names - set(found_win))} "
                    f"extra={len(set(found_win) - win_expected_names)}"
                )
            for name in sorted(win_expected_names & set(found_win.keys())):
                check_gen_val("windows", code, win_name_to_key[name], found_win[name], is_windows=True)

    return errors, len(EXPECTED_LOCALES), len(en_keys)


def main() -> int:
    errors, locale_count, key_count = check_contract_and_generated(ROOT)
    if errors:
        for err in errors:
            print(f"FAIL: {err}", file=sys.stderr)
        return 1
    print(
        f"OK: {locale_count} locales x {key_count} structural keys verified across contracts & all 5 Spina generated catalogs "
        f"(format grammar checked, {len(MUST_TRANSLATE_KEYS)} core keys asserted non-English, RTL={sorted(RTL_LOCALES)} & pickers wired on 6 platforms)."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
