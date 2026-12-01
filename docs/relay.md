# The Hallway Graph Webhook Relay

`hallway-relay` is a lightweight, self-hostable, zero-knowledge webhook router that turns Microsoft
Graph's public HTTPS change notifications into sub-second Server-Sent Events (SSE) streams for
Hallway desktop, terminal, and web clients.

Without a relay, Hallway checks Microsoft Graph on an adaptive cadence (`docs/graph.md`). With a
relay configured, messages, edits, reactions, and presence changes arrive as Graph pushes them,
while the existing checks stay ready as an automatic fallback whenever the relay is unreachable or
a tenant restricts a delegated subscription.

## Security model

- **Zero Microsoft credentials on the relay.** Hallway never sends Microsoft OAuth tokens to the
  relay and never relaxes `MicrosoftOnly`. The client registers, renews, and deletes subscriptions
  directly against `graph.microsoft.com/v1.0/subscriptions`.
- **End-to-end encrypted payloads (`includeResourceData: true`).** Each client generates an
  ephemeral 2048-bit RSA keypair and self-signed X.509v3 certificate in memory. Microsoft Graph
  encrypts each notification's resource JSON (`RSA-OAEP-SHA1` symmetric key wrap, `HMAC-SHA256`
  signature, `AES-256-CBC` with PKCS#7 padding) to the client's public key. The relay forwards the
  opaque ciphertext verbatim and cannot read message bodies or presence states.
- **Stateless HMAC-signed webhook URLs.** Every channel's `hook_url` embeds a 42-byte signed token
  (`version || key_id || channel_id || expires_unix || hmac_sha256[..16]`). The relay validates
  both Graph's `?validationToken=` handshake and webhook POSTs in constant time without a database
  lookup, rejecting unknown or expired hooks with `404`.
- **Per-channel stream secrets & key rotation.** Creating a channel (`POST /v1/channels`) requires a
  bearer token from `RELAY_TOKENS` (unless `--allow-unauthenticated` is set for private networks or
  Tailscale). The relay returns a random 256-bit `stream_token` scoped strictly to that channel for
  SSE streaming, renewal, and deletion. `RELAY_PREVIOUS_SECRET` allows zero-downtime secret
  rotation.

## Wire protocol (`crates/relay-protocol`)

| Endpoint | Auth | Purpose |
|---|---|---|
| `POST /v1/channels` | `Bearer <RELAY_TOKEN>` (optional when unauthenticated mode is enabled) | Register a channel; returns `channelId`, `hookToken`, `hookUrl`, `streamUrl`, `streamToken`, `expiresAt`. |
| `POST /v1/channels/{id}/renew` | `Bearer <streamToken>` | Extend channel expiry and mint a fresh `hookToken` without dropping the SSE stream. |
| `DELETE /v1/channels/{id}` | `Bearer <streamToken>` | Tear down the channel and free memory immediately. |
| `GET /v1/stream/{id}` | `Bearer <streamToken>` | SSE stream (`text/event-stream`). Supports `Last-Event-ID` replay from the channel's bounded ring buffer; sends `: keepalive` every 25s. |
| `POST /hook/{hookToken}` | HMAC signature on `hookToken` | Public Microsoft Graph webhook and lifecycle endpoint (`200 text/plain` for `?validationToken=`, `202 Accepted` for deliveries). |
| `GET /healthz`, `GET /readyz` | None | Liveness and readiness probes. |
| `GET /metrics` | Separate internal listener (`--metrics-addr`) | Prometheus text metrics (active channels, streams, webhook rate, lag/resync count, rate-limit hits). |

SSE event types:

- `notification` (`id: <u64>`): Raw Microsoft Graph webhook JSON envelope.
- `resync`: Sent when a client's `Last-Event-ID` aged out of the ring buffer or a slow consumer
  lagged behind; tells the client to run one immediate catch-up check.
- `reconnect`: Sent during graceful shutdown so connected clients reconnect promptly.

## Hosting & deployment (`deploy/relay/`)

`hallway-relay` is a single static Rust binary with zero external runtime dependencies. All options
can be set by CLI flags or environment variables:

```sh
RELAY_PUBLIC_URL=https://relay.example.com \
RELAY_TOKENS=replace-with-a-random-token \
RELAY_SECRET=$(openssl rand -hex 32) \
hallway-relay --listen 0.0.0.0:8080
```

Ready-to-use deployment templates live in `deploy/relay/`:

- **`Dockerfile`**: Multi-stage build into a distroless non-root static image (`amd64`/`arm64`).
- **`docker-compose.yml` + `Caddyfile`**: Relay plus automatic Let's Encrypt HTTPS via Caddy.
- **Tailscale Funnel**: Zero firewall ports and zero certificate setup:
  `hallway-relay --listen 127.0.0.1:8080 --public-url https://<host>.<tailnet>.ts.net --allow-unauthenticated`
  alongside `tailscale funnel 8080`.
- **`hallway-relay.service`**: Hardened `systemd` unit (`DynamicUser=yes`, `ProtectSystem=strict`).
- **`fly.toml`** and **`k8s.yaml`**: Fly.io, Cloud Run, and Kubernetes manifests (with SSE proxy
  buffering disabled).
- **Native TLS**: Pass `--tls-cert` and `--tls-key` (PEM) to terminate HTTPS directly via `rustls`.

## Client configuration

In `config.toml` (or via the `relay.set` command / Settings):

```toml
[relay]
url = "https://relay.example.com"
# Optional: store the token in the OS keychain via Settings / `relay.set`, pass
# HALLWAY_RELAY_TOKEN in the environment, or set `token = "..."` here for headless hosts.
```

Unset `url` (the default) keeps Hallway in polling-only mode.

## Graph subscription behaviour and limits

- **Presence**: One delegated subscription on `/communications/presences?$filter=id in (...)`
  (up to 650 watched people, 55-minute TTL renewed at 40 minutes).
- **Chats**: Probes `/users/{me}/chats/getAllMessages`; if Graph refuses delegated access on that
  path, falls back to subscribing to the open chat and recently active chats (`/chats/{id}/messages`,
  capped to protect tenant quotas) while keeping background chat-list polling for the rest.
- **Channels**: Subscribes to the open and sidebar-watched channels
  (`/teams/{team}/channels/{channel}/messages`, capped) when `ChannelMessage.Read.All` is granted.
- **Fallback**: Any resource Graph refuses to subscribe to stays on adaptive polling and is
  reported honestly in the client's diagnostics. While live subscriptions are healthy, fallback
  polling slows to a low-frequency safety net; on disconnect it immediately returns to the normal
  cadence.
