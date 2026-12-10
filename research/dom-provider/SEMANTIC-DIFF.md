# Semantic diff vs predecessor provider (snapshot 2d8be93c…)

Predecessor summary cee05859… (09f643c base + links/md), successor summary provider-after6. Every changed fact below is classified; unexplained changes: none.

| Category | Count | Meaning |
|---|---|---|
| default-captured | 1 | prose default now captured (defaults to True) |
| discriminator-const | 187 | `always`/`must be` discriminator becomes const (default removed, one_of single) |
| enum+default-captured | 1 | missing enum value regular + By-default captured |
| false-enum-removed | 2 | examples/suffixes no longer harvested as closed enum |
| numeric-enum-arithmetic | 2 | `6 * 3600` style items evaluated with checked multiplication |
| sentinel-zero | 1 | Pass 0 sentinel joins one_of, never becomes default |
| union-form-preserved | 1 | RichText gains String + Array-of-RichText alternatives before object branches |

## Non-discriminator changes (detail)

| Field | Before | After | Justification (HTML text) |
|---|---|---|---|
| KeyboardButtonRequestManagedBot.suggested_username | `{"default": null, "kind": "string", "max_len": null, "min_len": null, "one_of": ["game", "gay", "bot"]}` | `{"default": null, "kind": "string", "max_len": null, "min_len": null, "one_of": []}` | Optional. Suggested username for the bot. The username must end with “bot”. If the user creating the bot has a Telegram  |
| RichText | `{"elements": ["RichTextBold", "RichTextItalic", "RichTextUnderline", "RichTextStrikethrough", "RichTextSpoiler` | `{"elements": ["string", "array", "RichTextBold", "RichTextItalic", "RichTextUnderline", "RichTextStrikethrough` | This object represents a rich formatted text. Currently, it can be either a String for plain text, an Array of RichText, |
| VideoQuality.codec | `{"default": null, "kind": "string", "max_len": null, "min_len": null, "one_of": ["h265", "av01"]}` | `{"default": null, "kind": "string", "max_len": null, "min_len": null, "one_of": []}` | Codec that was used to encode the video, for example, “h264”, “h265”, or “av01” |
| createNewStickerSet.sticker_type | `{"default": null, "kind": "string", "max_len": null, "min_len": null, "one_of": ["mask", "custom_emoji"]}` | `{"default": "regular", "kind": "string", "max_len": null, "min_len": null, "one_of": ["regular", "mask", "cust` | Type of stickers in the set, pass “regular”, “mask”, or “custom_emoji”. By default, a regular sticker set is created. |
| postStory.active_period | `{"default": null, "kind": "integer", "max": null, "min": null, "one_of": [86400]}` | `{"default": null, "kind": "integer", "max": null, "min": null, "one_of": [21600, 43200, 86400, 172800]}` | Period after which the story is moved to the archive, in seconds; must be one of 6 * 3600, 12 * 3600, 86400, or 2 * 8640 |
| promoteChatMember.can_restrict_members | `{"default": null, "kind": "bool"}` | `{"default": true, "kind": "bool"}` | Pass True if the administrator can restrict, ban or unban chat members, or access supergroup statistics. For backward co |
| repostStory.active_period | `{"default": null, "kind": "integer", "max": null, "min": null, "one_of": [86400]}` | `{"default": null, "kind": "integer", "max": null, "min": null, "one_of": [21600, 43200, 86400, 172800]}` | Period after which the story is moved to the archive, in seconds; must be one of 6 * 3600, 12 * 3600, 86400, or 2 * 8640 |
| setMySettings.inline_feedback_share_denominator | `{"default": null, "kind": "integer", "max": null, "min": null, "one_of": [1, 10, 100, 1000]}` | `{"default": null, "kind": "integer", "max": null, "min": null, "one_of": [1, 10, 100, 1000, 0]}` | Denominator of the share of chosen inline results received by the bot; the bot receives 1 out of inline_feedback_share_d |

Discriminator const fields (all `.type`/`.source`/`.status`/`.currency`): BackgroundFillFreeformGradient.type, BackgroundFillGradient.type, BackgroundFillSolid.type, BackgroundTypeChatTheme.type, BackgroundTypeFill.type, BackgroundTypePattern.type, BackgroundTypeWallpaper.type, BotCommandScopeAllChatAdministrators.type, BotCommandScopeAllGroupChats.type, BotCommandScopeAllPrivateChats.type, BotCommandScopeChat.type, BotCommandScopeChatAdministrators.type, BotCommandScopeChatMember.type, BotCommandScopeDefault.type, ChatBoostSourceGiftCode.source, ChatBoostSourceGiveaway.source, ChatBoostSourcePremium.source, ChatMemberAdministrator.status, ChatMemberBanned.status, ChatMemberLeft.status, ChatMemberMember.status, ChatMemberOwner.status, ChatMemberRestricted.status, ChatShareThemeEmoji.type, ChatShareThemeUniqueGift.type, EmojiTypeCustomEmoji.type, EmojiTypeEmoji.type, InlineQueryResultArticle.type, InlineQueryResultAudio.type, InlineQueryResultCachedAudio.type, InlineQueryResultCachedDocument.type, InlineQueryResultCachedGif.type, InlineQueryResultCachedMpeg4Gif.type, InlineQueryResultCachedPhoto.type, InlineQueryResultCachedSticker.type, InlineQueryResultCachedVideo.type, InlineQueryResultCachedVoice.type, InlineQueryResultContact.type, InlineQueryResultDocument.type, InlineQueryResultGame.type, InlineQueryResultGif.type, InlineQueryResultLocation.type, InlineQueryResultMpeg4Gif.type, InlineQueryResultPhoto.type, InlineQueryResultVenue.type, InlineQueryResultVideo.type, InlineQueryResultVoice.type, InputMediaAnimation.type, InputMediaAudio.type, InputMediaDocument.type, InputMediaLink.type, InputMediaLivePhoto.type, InputMediaLocation.type, InputMediaPhoto.type, InputMediaSticker.type, InputMediaVenue.type, InputMediaVideo.type, InputMediaVoiceNote.type, InputPaidMediaLivePhoto.type, InputPaidMediaPhoto.type, InputPaidMediaVideo.type, InputPro

Diagnostics in successor IR: allows_multiple_answers, allows_revoting, cache_time, can_edit_tag, can_manage_topics, can_react_to_messages, is_anonymous, is_open (unresolved-conditional: conditional defaults kept as prose).

Positive controls: Bool default-true occurrences 209 unchanged; objects 426, methods 194; lock changed only by serde direct dependency for custom2 wiring (2c002e35…).
