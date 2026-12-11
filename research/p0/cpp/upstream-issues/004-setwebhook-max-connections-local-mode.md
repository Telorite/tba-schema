# Issue draft (NOT filed): setWebhook max_connections range/default differ in local mode

**Repo:** tdlib/telegram-bot-api
**Title:** `setWebhook` `max_connections`: documented range 1-100 / default 40 not applied by local-mode server

## Summary

The Bot API documentation for `setWebhook` states `max_connections`
is an Integer in range 1-100, default 40. That matches the hosted
server behavior, but a local-mode (self-hosted) server silently
differs: the default is 100 and values up to 100000 are accepted
(clamped instead of rejected). The documentation does not mention
the mode-dependent behavior or the `--max-webhook-connections`
option that also overrides the default.

## Evidence

- Server (master == pinned `5df614c91dab8662cfbb24a501ec89949fdcfebb`):
  `get_webhook_max_connections` at
  https://github.com/tdlib/telegram-bot-api/blob/5df614c91dab8662cfbb24a501ec89949fdcfebb/telegram-bot-api/Client.cpp#L17996
  ```cpp
  td::int32 Client::get_webhook_max_connections(const Query *query) const {
    auto default_value = parameters_->default_max_webhook_connections_;
    auto max_value = parameters_->local_mode_ ? 100000 : 100;
    return get_integer_arg(query, "max_connections", default_value, 1, max_value);
  }
  ```
- Default resolution at
  https://github.com/tdlib/telegram-bot-api/blob/5df614c91dab8662cfbb24a501ec89949fdcfebb/telegram-bot-api/telegram-bot-api.cpp#L483
  ```cpp
  parameters->default_max_webhook_connections_ = parameters->local_mode_ ? 100 : 40;
  ```
  (option parsed at L248, `--max-webhook-connections`).
- Docs: https://core.telegram.org/bots/api#setwebhook documents
  "1-100. Defaults to 40" with no mode caveat.

## Repro

```bash
# local-mode server (telegram-bot-api --local)
curl -X POST https://localhost/bot<TOKEN>/setWebhook \
  -d url=https://example.com/webhook -d max_connections=5000
# Accepted (clamped to <=100000) despite documented maximum 100.
# Omitting max_connections defaults to 100 locally, not 40.
```

## Duplicate check (2026-12-11, read-only search)

GitHub issue search `"max_connections"` in tdlib/telegram-bot-api
returns 4 closed unrelated issues (#625 CMake/docker, #1 general
questions, #478 SSL setup, #171 local server updates). No issue
covers the local-mode range/default divergence.

## Framing note

This may be intentional local-mode relaxation. The ask is narrow:
either document the mode-dependent range/default (and the server
option) or apply the documented bounds in local mode too.
Proposed framing: documentation clarification, not a behavior bug.
