# Issue draft (NOT filed): copyMessages/forwardMessages accept undocumented message_effect_id

**Repo:** tdlib/telegram-bot-api (docs)
**Title:** `copyMessages`/`forwardMessages`: `message_effect_id` accepted by server but undocumented

## Summary

Both plural handlers read `message_effect_id` and apply it via
`get_message_send_options`, but the Bot API documentation rows exist only
for the singular `copyMessage`/`forwardMessage` methods.

## Evidence

- Server (pinned `5df614c`):
  https://github.com/tdlib/telegram-bot-api/blob/5df614c91dab8662cfbb24a501ec89949fdcfebb/telegram-bot-api/Client.cpp#L15102 (`copyMessages`)
  https://github.com/tdlib/telegram-bot-api/blob/5df614c91dab8662cfbb24a501ec89949fdcfebb/telegram-bot-api/Client.cpp#L15169 (`forwardMessages`)
- Docs: https://core.telegram.org/bots/api#copymessages param list ends at
  `remove_caption`; `#forwardmessages` ends at `protect_content`.
- History: commit `5dc9c0d` "Add message_effect_id to copyMessages/forwardMessages"
  (2025-12-18) added it deliberately; docs rows were missed.
- Adjacent: both plural handlers also read `suggested_post_parameters`
  (via `get_input_suggested_post_info`), likewise absent from the plural docs sections.

## Repro

```bash
curl -X POST https://api.telegram.org/bot<TOKEN>/copyMessages \
  -d chat_id=<ID> -d from_chat_id=<ID> -d message_ids="[1]" -d message_effect_id=<ID>
# Effect is applied despite no documented parameter.
```

## Duplicate check (2026-12-11, read-only search)

No duplicate found: GitHub issue search `"message_effect_id"` in this
repo returns 0 results. Related: #714 (copy/forward return schema,
open) and #741 (copyMessages reply_parameters, closed as inapplicable
to plural calls) - different parameters.

## Master re-verification (2026-12-11)

Fresh shallow clone of master: HEAD ==
`5df614c91dab8662cfbb24a501ec89949fdcfebb` (the pinned commit is
still the remote head). All pinned line evidence above re-checked
verbatim on this checkout; nothing changed.

Duplicate re-check (2026-12-11): `"message_effect_id"` search
re-run, still 0 results in tdlib/telegram-bot-api.
