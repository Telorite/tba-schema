# Issue draft (NOT filed): banChatSenderChat accepts undocumented until_date

**Repo:** tdlib/telegram-bot-api (docs)
**Title:** `banChatSenderChat`: `until_date` accepted by server but undocumented

## Summary

`banChatSenderChat` reads a working `until_date` argument and passes it to
`td_api::banChatMember`, so temporary sender-chat bans work, but the
parameter is absent from the documentation (which lists only `chat_id`
and `sender_chat_id`).

## Evidence

- Server (pinned `5df614c`):
  https://github.com/tdlib/telegram-bot-api/blob/5df614c91dab8662cfbb24a501ec89949fdcfebb/telegram-bot-api/Client.cpp#L17382
  ```cpp
  int32 until_date = get_integer_arg(query.get(), "until_date", 0);
  ```
  passed into `td_api::banChatMember(chat_id, messageSenderChat(sender_chat_id), until_date, false)`.
- Docs: https://core.telegram.org/bots/api#banchatsenderchat
- History: read since the method was added in `541126e` (2021-12-07); docs
  never gained the row. Framing as docs clarification is safer than a bug report.

## Duplicate check (2026-12-11, read-only search)

Related issue found: tdlib/telegram-bot-api#207 (closed 2021-12-09).
In its comments the same observation was raised (until_date read in
Client.cpp but "removed from the docs"), and a maintainer replied that
the docs entry was accidental and temporary chat bans are impossible.

Code evidence in the pinned tree contradicts the "impossible" part at
the Bot API layer: `process_ban_chat_sender_chat_query` passes
`until_date` into `td_api::banChatMember`, and TDLib's
`DialogParticipantManager::ban_dialog_participant`
(td/td/telegram/DialogParticipantManager.cpp:2368) applies it via
`chatMemberStatusBanned(banned_until_date)` for channel dialogs
(participant_dialog_id may be a chat). So the parameter is wired
end-to-end in the server stack; the open question is documentation.

Suggested filing framing: reference #207 and ask to either document
`until_date` for `banChatSenderChat` or stop reading it, citing the
code path above. No exact duplicate of this framing was found.

## Master re-verification (2026-12-11)

Fresh shallow clone of master: HEAD ==
`5df614c91dab8662cfbb24a501ec89949fdcfebb` (the pinned commit is
still the remote head). All pinned line evidence above re-checked
verbatim on this checkout; nothing changed.

Duplicate re-check (2026-12-11): `"until_date banChatSenderChat"`
search still 0 results; #207 remains the only related thread.
On master the handler is unchanged:
`process_ban_chat_sender_chat_query` at
https://github.com/tdlib/telegram-bot-api/blob/5df614c91dab8662cfbb24a501ec89949fdcfebb/telegram-bot-api/Client.cpp#L17379
with the `until_date` read at L17382.
