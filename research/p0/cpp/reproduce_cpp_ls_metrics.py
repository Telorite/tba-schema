#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Re-run the selected cpp_inspect definition, fact, and guard queries."""

import json
import os
import subprocess
from pathlib import Path


ROOT = Path(
    os.environ.get(
        "TBA_CPP_RESEARCH_ROOT",
        Path(__file__).resolve().parents[3] / "target/research/p0-cpp",
    )
)
REPO = ROOT / "telegram-bot-api"
PROJECT = REPO.resolve()
CLIENT = PROJECT / "telegram-bot-api" / "Client.cpp"
BIN = ROOT / "cpp_ls-target" / "release" / "cpp_inspect"
OUTPUT = ROOT / "cpp_ls-diagnostics"
OUTPUT.mkdir(exist_ok=True)

CALLS = [
    ("registration.getMe", 222, "process_get_me_query", "reference"),
    ("registration.sendMessage", 241, "process_send_message_query", "reference"),
    ("registration.getUpdates", 414, "process_get_updates_query", "reference"),
    ("getMe.answer_query", 14411, "answer_query", "call"),
    ("getMe.JsonUser_type", 14411, "JsonUser", "type"),
    ("sendMessage.fail_limit", 14661, "fail_query_flood_limit_exceeded", "call"),
    ("sendMessage.get_input_message_text", 14666, "get_input_message_text", "call"),
    ("sendMessage.do_send_message", 14667, "do_send_message", "call"),
    ("sendMessage.get_link_preview_options", 12635, "get_link_preview_options", "call"),
    ("sendMessage.get_input_entities", 12637, "get_input_entities", "call"),
    ("sendMessage.get_formatted_text", 12647, "get_formatted_text", "call"),
    ("getUpdates.fail_conflict", 17706, "fail_query_conflict", "call"),
    ("getUpdates.get_integer_arg.offset", 17711, "get_integer_arg", "call"),
    ("getUpdates.get_integer_arg.limit", 17712, "get_integer_arg", "call"),
    ("getUpdates.get_integer_arg.timeout", 17713, "get_integer_arg", "call"),
    ("getUpdates.update_allowed_update_types", 17715, "update_allowed_update_types", "call"),
    ("getUpdates.do_get_updates", 17726, "do_get_updates", "call"),
    ("JsonLivePhoto.json_store_file", 2595, "json_store_file", "call"),
    ("JsonLivePhoto.JsonPhoto_type", 2588, "JsonPhoto", "type"),
]

GUARDS = [
    ("getMe.guard.my_bot_type_", 14407, "my_bot_type_"),
    ("sendMessage.guard.r_chat_id", 14657, "r_chat_id"),
    ("sendMessage.guard.yet_unsent_message_count_", 14659, "yet_unsent_message_count_"),
    ("sendMessage.guard.it", 14660, "it"),
    ("sendMessage.guard.MAX_CONCURRENTLY_SENT_CHAT_MESSAGES", 14660, "MAX_CONCURRENTLY_SENT_CHAT_MESSAGES"),
    ("getUpdates.guard.webhook_url_", 17705, "webhook_url_"),
    ("getUpdates.guard.webhook_set_query_", 17705, "webhook_set_query_"),
    ("getUpdates.guard.active_webhook_set_query_", 17705, "active_webhook_set_query_"),
    ("getUpdates.guard.previous_get_updates_offset_", 17718, "previous_get_updates_offset_"),
    ("getUpdates.guard.previous_get_updates_start_time_", 17718, "previous_get_updates_start_time_"),
    ("JsonUser.guard.user_info", 508, "user_info"),
    ("JsonUser.guard.full_bot_info_", 526, "full_bot_info_"),
    ("JsonUser.guard.inline_query_placeholder_", 537, "inline_query_placeholder_"),
    ("JsonUser.guard.active_usernames", 514, "active_usernames"),
    ("JsonLivePhoto.guard.mime_type_", 2592, "mime_type_"),
]


def inspect(args):
    proc = subprocess.run(
        [str(BIN), *args],
        cwd=PROJECT,
        text=True,
        capture_output=True,
        check=True,
    )
    return json.loads(proc.stdout)


def positioned(label, line, token, category):
    text = CLIENT.read_text().splitlines()[line - 1]
    column = text.index(token) + 1
    result = inspect(
        [
            "--project",
            str(PROJECT),
            "--file",
            "telegram-bot-api/Client.cpp",
            "--line",
            str(line),
            "--col",
            str(column),
            "define",
        ]
    )
    answer = result["answer"]
    found = answer.get("found", [])
    return {
        "label": label,
        "line": line,
        "column": column,
        "token": token,
        "category": category,
        "ok": result.get("ok", False),
        "found_count": len(found),
        "found": [
            {
                "name": item.get("name"),
                "kind": item.get("kind"),
                "where": item.get("where"),
                "scope": item.get("scope"),
            }
            for item in found
        ],
        "picked": answer.get("picked"),
    }


call_rows = [positioned(*item) for item in CALLS]
guard_rows = [positioned(label, line, token, "guard-reference") for label, line, token in GUARDS]

definition_report = {
    "cpp_inspect": subprocess.check_output(
        [str(BIN), "--version"], text=True
    ).strip(),
    "source": "telegram-bot-api/Client.cpp",
    "denominator": len(call_rows),
    "rows": call_rows,
}
guard_report = {
    "cpp_ls": "0.6.0",
    "denominator": len(guard_rows),
    "rows": guard_rows,
}
(OUTPUT / "selected-definitions.json").write_text(
    json.dumps(definition_report, indent=2) + "\n"
)
(OUTPUT / "selected-guard-references.json").write_text(
    json.dumps(guard_report, indent=2) + "\n"
)

facts = []
for file, name in [
    ("telegram-bot-api/Client.cpp", "process_get_me_query"),
    ("telegram-bot-api/Client.cpp", "process_send_message_query"),
    ("telegram-bot-api/Client.cpp", "process_get_updates_query"),
    ("telegram-bot-api/Client.cpp", "JsonUser"),
    ("telegram-bot-api/Client.cpp", "JsonLivePhoto"),
]:
    result = inspect(
        [
            "--project",
            str(PROJECT),
            "--file",
            file,
            "facts",
            "--name",
            name,
            "--limit",
            "50",
        ]
    )
    facts.append(
        {
            "file": file,
            "name": name,
            "matched": result["answer"].get("matched"),
            "total": result["answer"].get("total"),
            "facts": result["answer"].get("facts", []),
        }
    )
(OUTPUT / "selected-facts.json").write_text(
    json.dumps({"rows": facts}, indent=2) + "\n"
)

print(
    json.dumps(
        {
            "call_references": sum(row["found_count"] > 0 for row in call_rows),
            "call_denominator": len(call_rows),
            "guard_references": sum(row["found_count"] > 0 for row in guard_rows),
            "guard_denominator": len(guard_rows),
            "facts": facts,
        },
        indent=2,
    )
)
