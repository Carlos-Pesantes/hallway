//! JSON wire types exchanged between Hallway clients, `hallway-relay`, and Microsoft Graph
//! change notifications.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::token::ChannelId;

/// Relay HTTP/SSE wire protocol version.
pub const PROTOCOL_VERSION: u32 = 1;

/// Maximum webhook body accepted by the relay and forwarded in a single SSE notification frame.
pub const MAX_WEBHOOK_BYTES: usize = 256 * 1024;

/// Maximum `validationToken` length echoed during a Graph subscription handshake.
pub const MAX_VALIDATION_TOKEN_BYTES: usize = 1024;

/// Request body for `POST /v1/channels`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateChannelRequest {
    /// Requested channel lifetime in seconds; the relay clamps this to its configured bounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl_seconds: Option<u64>,
}

/// Response body from `POST /v1/channels`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateChannelResponse {
    pub protocol_version: u32,
    pub channel_id: ChannelId,
    /// Stateless HMAC-signed token embedded in `hook_url`.
    pub hook_token: String,
    /// Full public HTTPS URL to pass to Microsoft Graph as `notificationUrl` and
    /// `lifecycleNotificationUrl`.
    pub hook_url: String,
    /// Relative or absolute SSE stream URL (`GET /v1/stream/{channel_id}`).
    pub stream_url: String,
    /// Per-channel bearer token used to authenticate `GET /v1/stream/{id}`, `renew`, and `DELETE`.
    pub stream_token: String,
    /// When the channel and its `hook_token` expire unless renewed.
    pub expires_at: DateTime<Utc>,
}

/// Response body from `POST /v1/channels/{id}/renew`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenewChannelResponse {
    pub hook_token: String,
    pub hook_url: String,
    pub expires_at: DateTime<Utc>,
}

/// Payload for SSE `event: resync`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResyncPayload {
    pub reason: String,
}

/// Payload for SSE `event: reconnect`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconnectPayload {
    pub reason: String,
}

/// Outer Microsoft Graph change-notification / lifecycle-notification webhook body.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphNotificationEnvelope {
    #[serde(default)]
    pub value: Vec<GraphNotification>,
    #[serde(default)]
    pub validation_tokens: Vec<String>,
}

/// One notification item inside [`GraphNotificationEnvelope::value`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphNotification {
    #[serde(default)]
    pub subscription_id: String,
    #[serde(default)]
    pub client_state: Option<String>,
    #[serde(default)]
    pub change_type: Option<String>,
    #[serde(default)]
    pub resource: Option<String>,
    #[serde(default)]
    pub lifecycle_event: Option<String>,
    #[serde(default)]
    pub tenant_id: Option<String>,
    #[serde(default)]
    pub resource_data: Option<GraphResourceData>,
    #[serde(default)]
    pub encrypted_content: Option<GraphEncryptedContent>,
}

/// Unencrypted metadata accompanying a notification (`resourceData`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphResourceData {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(rename = "@odata.type", default)]
    pub odata_type: Option<String>,
    #[serde(rename = "@odata.id", default)]
    pub odata_id: Option<String>,
}

/// Encrypted resource payload delivered when `includeResourceData: true`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphEncryptedContent {
    /// Base64-encoded AES-256-CBC ciphertext of the UTF-8 resource JSON.
    pub data: String,
    /// Base64-encoded HMAC-SHA256 over the decoded `data` bytes using the decrypted `data_key`.
    pub data_signature: String,
    /// Base64-encoded symmetric key wrapped with RSA-OAEP-SHA1 using the subscription certificate.
    pub data_key: String,
    /// Identifier matching the subscription's `encryptionCertificateId`.
    #[serde(default)]
    pub encryption_certificate_id: Option<String>,
    /// Optional thumbprint reported by Graph.
    #[serde(default)]
    pub encryption_certificate_thumbprint: Option<String>,
}
