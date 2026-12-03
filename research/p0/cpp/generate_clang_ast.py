#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Generate filtered Clang JSON AST dumps for the P0 C++ specimen set."""
import hashlib
import json
import os
from pathlib import Path
import shlex
import subprocess

ROOT = Path(
    os.environ.get(
        "TBA_CPP_RESEARCH_ROOT",
        Path(__file__).resolve().parents[3] / "target/research/p0-cpp",
    )
)
REPO = ROOT / "telegram-bot-api"
CLIENT = REPO / "telegram-bot-api" / "Client.cpp"
COMPILE_DATABASE = ROOT / "build-server" / "compile_commands.json"
OUTPUT = ROOT / "clang-ast"
CLANGXX = os.environ.get("CLANGXX", "/usr/bin/clang++")
FILTERS = (
    ("get_formatted_text", "Client::get_formatted_text"),
    ("get_input_entities", "Client::get_input_entities"),
    ("get_input_message_text", "Client::get_input_message_text"),
    ("get_integer_arg", "Client::get_integer_arg"),
    ("get_link_preview_options", "Client::get_link_preview_options"),
    ("init_methods", "Client::init_methods"),
    ("JsonLivePhoto", "Client::JsonLivePhoto"),
    ("JsonUser", "Client::JsonUser"),
    ("process_get_me_query", "Client::process_get_me_query"),
    ("process_get_updates_query", "Client::process_get_updates_query"),
    ("process_send_message_query", "Client::process_send_message_query"),
    ("update_allowed_update_types", "Client::update_allowed_update_types"),
)


def compile_arguments(entry):
    argv = entry.get("arguments") or shlex.split(entry["command"])
    result = []
    skip_next = False
    output_flags = {"-o", "-MF", "-MT", "-MQ"}
    output_switches = {"-c", "-MD", "-MMD", "-MP"}
    for argument in argv:
        if skip_next:
            skip_next = False
            continue
        if argument in output_flags:
            skip_next = True
        elif argument in output_switches:
            continue
        else:
            result.append(argument)
    return result


def main():
    if not CLIENT.is_file() or not COMPILE_DATABASE.is_file():
        raise SystemExit(
            "expected pinned server checkout and compile database under "
            f"{ROOT}"
        )
    entries = json.loads(COMPILE_DATABASE.read_text(encoding="utf-8"))
    entry = next(
        (
            item
            for item in entries
            if Path(item["file"]).name == "Client.cpp"
            and "/telegram-bot-api/telegram-bot-api/" in item["file"]
        ),
        None,
    )
    if entry is None:
        raise SystemExit("compile database has no Bot API server Client.cpp entry")

    OUTPUT.mkdir(parents=True, exist_ok=True)
    rows = []
    for output_name, ast_filter in FILTERS:
        output = OUTPUT / f"Client_{output_name}.jsonseq"
        stderr_path = OUTPUT / f"Client_{output_name}.stderr"
        command = compile_arguments(entry) + [
            "-Xclang",
            "-ast-dump=json",
            "-Xclang",
            f"-ast-dump-filter={ast_filter}",
            "-fsyntax-only",
        ]
        with output.open("w", encoding="utf-8") as stdout:
            process = subprocess.run(
                command,
                cwd=entry["directory"],
                stdout=stdout,
                stderr=subprocess.PIPE,
                text=True,
                check=False,
            )
        stderr_path.write_text(process.stderr, encoding="utf-8")
        digest = hashlib.sha256(output.read_bytes()).hexdigest()
        rows.append(
            {
                "filter": ast_filter,
                "exit": process.returncode,
                "output": output.name,
                "bytes": output.stat().st_size,
                "sha256": digest,
                "stderr": stderr_path.name,
            }
        )

    report = {
        "compiler": subprocess.check_output(
            [CLANGXX, "--version"], text=True
        ).splitlines()[0],
        "source_commit": "5df614c91dab8662cfbb24a501ec89949fdcfebb",
        "source_sha256": hashlib.sha256(CLIENT.read_bytes()).hexdigest(),
        "denominator": len(FILTERS),
        "rows": rows,
    }
    report_path = OUTPUT / "generation-report.json"
    report_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2))
    return 0 if all(row["exit"] == 0 for row in rows) else 1


if __name__ == "__main__":
    raise SystemExit(main())
