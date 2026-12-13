# Issue draft (NOT filed): repostStory ignores documented from_story_id parameter

**Repo:** tdlib/telegram-bot-api
**Title:** `repostStory` ignores documented `from_story_id` parameter (server reads `story_id`)

## Summary

The `repostStory` handler reads query argument `"story_id"` instead of the
documented `"from_story_id"`. Clients following the Bot API documentation
send `from_story_id` and silently get `story_id = 0` (the default), so the
repost targets a non-existent story. The literal `"from_story_id"` never
occurs in `Client.cpp`.

## Evidence

- Server (pinned `5df614c91dab8662cfbb24a501ec89949fdcfebb`, identical to current master):
  `process_repost_story_query` at
  https://github.com/tdlib/telegram-bot-api/blob/5df614c91dab8662cfbb24a501ec89949fdcfebb/telegram-bot-api/Client.cpp#L15854
  ```cpp
  auto from_story_id = get_integer_arg(query.get(), "story_id", 0, 0, 1000000000);
  ```
  The variable is even named `from_story_id` and passed to
  `td_api::storyFullId(from_chat_id, from_story_id)` — apparently copy-pasted
  from `editStory`/`deleteStory`, where `story_id` is the documented name.
- Docs: https://core.telegram.org/bots/api#repoststory documents required
  `from_story_id` ("Unique identifier of the story that should be reposted");
  there is no `story_id` parameter.
- History: present since introduction commit `0503778` "Add repostStory"
  (2025-08-19); still present on master (master SHA == pinned commit).

## Repro

```bash
curl -X POST https://api.telegram.org/bot<TOKEN>/repostStory \
  -d business_connection_id=<ID> -d from_chat_id=<ID> \
  -d from_story_id=123 -d active_period=86400
# Expected: story 123 reposted. Actual: story_id defaults to 0, request fails.
# Sending undocumented story_id=123 works.
```

## Suggested fix

Read `"from_story_id"` (optionally keeping `"story_id"` as a compatibility
fallback, like other legacy aliases in this codebase).

## Duplicate check (2026-12-11, read-only search)

No duplicate found: GitHub issue search `repo:tdlib/telegram-bot-api
"repostStory"` and `"from_story_id"` return 0 results; bugs.telegram.org
has no repostStory issue. Related but distinct: #452 (stories feature
request, 2023) and #588 (story publishing request, 2024).

## Master re-verification (2026-12-11)

Fresh shallow clone of master: HEAD ==
`5df614c91dab8662cfbb24a501ec89949fdcfebb` (the pinned commit is
still the remote head). All pinned line evidence above re-checked
verbatim on this checkout; nothing changed.

Duplicate re-check (2026-12-11): GitHub issue searches
`"repostStory"`, `"from_story_id repostStory"`, `"story_id"` in
tdlib/telegram-bot-api all return 0 results.
