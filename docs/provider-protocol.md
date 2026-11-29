# Provider protocol (v0, draft)

A provider answers for a person's conversations. The built-in Graph provider (phase 2) runs in
process. Out-of-tree plug-ins run as separate processes over craft-ipc (provider contract v1,
phase 5). The fixture provider stands in for both today. Requests and events are plain data, and
their JSON is what goes over the wire (`crates/provider/src/lib.rs`).

**Clean room.** This contract is written from what a person does and from Microsoft's public
documentation. It is never shaped around knowledge of undocumented services. Contributors here
do not read plug-in code.

## Capabilities

`conversations`, `messages`, `send`, `react`, `markRead`, `presence`, `realtime`, `typing`,
`receipts`, `activityFeed`, `savedItems`, `customEmoji`, `calls`, `images`, `checks`, `edit`,
`delete`.

Conversations may carry a summary: `lastActivity` (when the newest message arrived) and
`lastReadAt` (when the person last read). With one, the engine loads only conversations the
summary says are unread, and the rest when opened. Without one, unread counts are unknown until a
conversation is opened.

A provider announces its capabilities in `ProviderInfo`. A command that needs a missing
capability is disabled with a reason, and the view lists the feature under `unavailable`.

## Requests

```json
{"request": "snapshot"}
{"request": "listConversations", "first": ["t1/c9"]}
{"request": "loadMessages", "conversation": "c1", "before": null, "limit": 50}
{"request": "send", "conversation": "c1", "body": "hi", "replyTo": null, "quotes": null, "clientRef": "local-1"}
{"request": "react", "conversation": "c1", "message": "m1", "emoji": "👍", "on": true}
{"request": "markRead", "conversation": "c1", "message": "m9"}
{"request": "markUnread", "conversation": "c1", "from": "2026-11-24T15:00:00Z"}
{"request": "loadImage", "id": "chats/c1/messages/m1/hostedContents/h1/$value"}
{"request": "loadPreview", "url": "https://contoso.sharepoint.com/:b:/s/eng/EeX8a"}
{"request": "editMessage", "conversation": "c1", "message": "m9", "body": "fixed *it*"}
{"request": "deleteMessage", "conversation": "c1", "message": "m9"}
```

`snapshot` gives who is signed in, their teams and the conversations to show first; it may
leave out what is slow to list (a large organisation's channels, older chats), so the first
screen doesn't wait for it. After each snapshot (and once the kept settings have arrived) the
engine asks for `listConversations`, which reports the rest in parts as `conversations` events
`{conversations, last, missing}` (added or replaced by id) while the person works, without
holding up their requests. `first` names conversations the person keeps in the sidebar that the
engine knows nothing about yet: report those first. The last part has `last`; when it isn't
also `missing` (nothing failed to list), a conversation known from before and not reported since
the snapshot is gone. A provider that puts everything in the snapshot answers with one empty
part, `last`.

`loadMessages` with `before` (the earliest top-level message of the pages loaded since the
conversation was last loaded) asks for the page before it; `messages` says `complete` when
there is nothing earlier.

`watchPresence` `{people}` names whose availability is on screen; the provider reports changes
as `people` events until the next `watchPresence`. A provider with live updates subscribes; the
Graph provider checks once a minute until the relay (phase 4) can receive Graph's presence
notifications.

`watchConversations` `{open, activity}` names the conversation on screen and how present the
person is: `active` (using the app), `idle` (window behind another, or nothing pressed for five
minutes) or `away` (window hidden). The provider keeps them current until the next one, reporting
new messages as `messagePosted` (no `clientRef`), edits, reactions and deletions as
`messageChanged`, and conversations whose newest message moved as `conversations` parts (the
engine then loads those that are unread and in the sidebar). A provider with live updates
(`realtime`) subscribes; one with `checks` asks now and then, most often for `open` and least
while the person is `away`. The engine reads a message arriving in `open` only while the window
is in front (`app.window`).

`editMessage` and `deleteMessage` change a message the person sent. They are answered by
`messageChanged` with the message as it now is, or by `failed` with the message id as `clientRef`
(the engine puts an edit's words back in the message box). `markRead` is sent whenever the
person reads here, including messages read as they arrive; a provider may batch them, as long as
the newest read reaches the service.

`listConversations` `{first, since}` lists every channel and the chats active since `since` (a
provider may list more); `chatHistory` `{more}` follows its last part. `moreChats` lists the
next page of older chats when the person looks further back, answered by `conversations` and
`chatHistory`.

With `startChats`, `findPeople` `{query}` asks for people in the organisation whose name matches
what the person typed (two letters or more), answered by `people` (an empty list is an answer);
the engine offers those without a one-to-one chat as "Start a chat". `startChat`
`{people, clientRef}` opens the chat with them (the signed-in person is in it too): with one
person, the one-to-one chat they already have, else a new one. It is answered by `conversations`
with the chat and `chatStarted` `{clientRef, conversation}`, which the engine opens, or by
`failed` with the `clientRef`.

A channel may say it is its team's `primary` (main) channel; the app shows it under the team's
name. A conversation may carry `lastMessage` `{author, text}`, the newest message in brief, for
the chat history.

`loadSettings` is answered by `settings` `{settings}` (null when none are kept); `saveSettings`
carries `{settings}`, the app's own JSON, which the provider keeps as it is.

`search` carries `{query, id}` (the query as typed; `hallway_model::search` reads it) and is
answered by `searchResults` `{id, messages}`.

`sendFile` carries `{conversation, name, bytes, text, replyTo, clientRef}` and is answered like `send`.

An image id is whatever the provider put in a message's `images`; only that provider resolves it.
The engine asks for the pictures of the newest messages in the open conversation and thread, once
each (docs/images.md).

## Events

`snapshot`, `conversations` (parts of `listConversations`), `people` (people learned after the
snapshot, new names, or availability), `messages`,
`messagePosted` (with `clientRef` when it answers this client's send),
`messagesFailed` (`{conversation, error}`: that conversation's messages couldn't be read; the engine
says so there, on the notice line only when it is open, and doesn't ask again in the background
until it is opened or everything is refreshed),
`messageChanged`, `readMarked`, `image` (`{id, mediaType, bytes}`: the picture as the service
sent it; over a plug-in channel the bytes go in a bulk frame), `imageFailed` (`{id, error}`),
`linkPreview` (`{preview}`: title, subtitle, site, optional size and thumbnail image),
`linkPreviewFailed` (`{url}`),
`failed` (with `clientRef` for a failed send), and `unsupported`.

## Plug-ins (v1, planned)

- **Handshake:** `provider.hello` returns `{protocolVersion, capabilities, permissions}`. The
  person consents per capability.
- **Merging:** each capability goes to the person's chosen provider first, then a plug-in, then
  Graph. Results carry `via`.
- **Conformance:** `hallway-cli provider check <exe>`.
