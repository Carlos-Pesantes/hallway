# Images

How pictures get from Microsoft Graph to the screen, in both front-ends and for agents. Phase 3
(ROADMAP.md) builds this in the slices listed at the end.

## What counts as an image

- **Pictures in messages.** Graph sends them inside the HTML body as `<img>` whose `src` is a
  message's hosted content on `graph.microsoft.com`
  (`…/messages/{id}/hostedContents/{id}/$value`). Only those are images to us. An `<img>`
  pointing anywhere else stays text (`[alt]`): the app fetches nothing outside Microsoft's
  sign-in and Graph hosts (`crates/net`), except the file hosts Graph itself redirects a
  download to (docs/graph.md).
- **Pictures attached as files** (a `reference` attachment named `.png`, `.jpg`, `.jpeg`,
  `.gif`, `.webp` or `.bmp`): Graph's large preview of the file, through the shares API. The
  file stays a file too, which opens it.
- **Profile photos**: `GET /users/{id}/photos/48x48/$value`. The engine asks for the photos of
  the people in one-to-one chats and of the authors of the messages on screen. The desktop draws
  them beside authors and in direct-chat rows (the presence mark stays beside them), with the
  person's initials on a disc until a photo is ready or when there is none. The terminal shows no
  avatars: names already lead each message, and a two-cell picture says little.
- Files, cards and link previews come with their own slices and reuse what is here.

## The data path

1. **Model** (`crates/model`): `Message.images: Vec<ImageRef>`, where `ImageRef` holds an opaque
   `ImageId` chosen by the provider, the alt text if the sender gave one, and the size if the
   body said. For Graph the id is the hosted content's path under `/v1.0/`, so only Graph can
   resolve it.
2. **Provider contract**: a `loadImage { id }` request answered by an `image` event with the
   encoded bytes and their media type, or by `imageFailed` with a reason. A provider that can't fetch images says
   so through its capabilities, and the view says why nothing is shown (AGENTS.md rule 15).
3. **Engine** (`crates/engine/src/images.rs`): an image cache keyed by `ImageId`. It decodes with
   `craft-image-codecs` (pure Rust, builds for wasm) under size limits (32 MB files, about 50
   megapixels), scales down to at most 1600 pixels a side, and keeps RGBA. Decoding runs where
   events are applied, on the app's loop; moving it to a worker is a known follow-up for very large
   pictures.
   Hostile files fail with a reason; they never panic and never allocate past the limit. The cache
   loads an image when its message is on screen, not when the conversation is listed.
4. **View**: each `MessageRow` carries `images: [ImageView]` with the id, the alt text
   ("Image" when the sender gave none), the size, and a state: `loading`, `ready`, `failed`
   with a reason, or `unavailable` with a reason. Pixels are not in the view (it is JSON); a
   front-end asks `Session::image(id)` for them. `ui.inspect` and `data.messages` show the same
   entries, so an agent knows what a person sees without the pixels.

## Drawing

**Desktop (egui).** A texture per ready image, sized to the row, with the alt text as the
accessible name and `Role::Image`. Until it is ready, a placeholder of the same size (no layout
jump) says "Loading image" or the reason it can't be shown.

**Terminal.** Pictures go through the best protocol the terminal has, falling back in this order:

1. **Kitty graphics protocol, Unicode placeholder mode.** The picture is sent once (RGBA, chunked
   base64) and placed virtually. The app then writes placeholder characters (U+10EEEE with
   row and column marks, the image number in the foreground colour) into ordinary cells. The
   picture therefore scrolls, clips and redraws with the text. ratatui needs nothing special, and
   it works through tmux with passthrough. Supported by kitty, Ghostty and others.
2. **Sixel**, for terminals that have it and not kitty's protocol.
3. **Half blocks** (`▀` with foreground and background colours): a coarse picture in any
   colour terminal.
4. **Alt text**: `[Image: alt]`, which is also what `ui.render`, the snapshot tests and screen
   readers get in every mode.

The app picks the protocol at start by asking the terminal (a kitty graphics query, then the
device attributes, whose answer says whether it has sixel), which works over SSH and through
multiplexers that pass the protocol on. When nothing answers it goes by what the terminal says it
is (`TERM`, `TERM_PROGRAM`, `KITTY_WINDOW_ID`, `COLORTERM`; inside tmux, half blocks).
`--images kitty|sixel|blocks|off` overrides it. People's photos carry their availability as a
badge on the corner, as on the desktop; someone without one gets a plain head and shoulders.
Kitty images are sent once per size (a picture that changes is sent under a new number and the
old one deleted), already scaled to their cells, and placed
with a crop for pictures half scrolled out; sixel uses a fixed 6×6×6 colour cube. Both are drawn
over the half blocks, so a terminal that ignores them still shows the picture. The terminal app
reserves the same rows for a picture whichever way it is drawn, so text layout and snapshots
don't depend on the terminal.

**Where the encoder lives.** Encoding for kitty and sixel stays in this repository, in
`crates/tui/src/graphics.rs`. This is a deliberate departure from AGENTS.md rule 9's SHOULD: the
Craft apps draw with egui and have no terminal front-end, so a craft-libs crate would have one
user. If that changes, the module is self-contained and can move as it is.
`ratatui-image` (MIT) was considered and set aside: it brings a second copy of the `image`
decoders and its own protocol detection, while craft-libs already decodes.

## Accessibility and agents

- Every image has a name: the sender's alt text, or "Image". The state is part of what a screen
  reader hears ("Image: build graph, loading").
- Colour is never the only signal; the alt text is always reachable.
- `ui.screenshot` shows the pictures; `ui.inspect` and `ui.render` show the alt text and state.

## Slices

1. Image references in the model, Graph's `<img>` read into them, fixtures with pictures, and
   `ImageView` in the view with the state `unavailable` ("Pictures aren't shown yet"). Both
   front-ends draw the alt text.
2. The `loadImage` request, fetching hosted content in the Graph provider and synthetic pictures
   in the fixture provider, and the engine's decoding cache. The state becomes `loading`, `ready` or
   `failed`.
3. Desktop: textures and placeholders.
4. Terminal: half blocks, then kitty and sixel.
5. Profile photos as avatars, in the sidebar for direct chats and beside authors.
