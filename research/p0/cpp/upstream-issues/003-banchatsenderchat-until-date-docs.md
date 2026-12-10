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
