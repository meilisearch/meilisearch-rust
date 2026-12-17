use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::task_info::TaskInfo;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteConfig {
    pub url: String,
    #[serde(rename = "searchApiKey")]
    pub search_api_key: String,
    #[serde(rename = "writeApiKey", skip_serializing_if = "Option::is_none")]
    // present in responses since 1.19
    pub write_api_key: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShardsConfig {
    pub remotes: Vec<String>,
    pub add_remotes: Vec<String>,
    pub remove_remotes: Vec<String>,
}
pub type RemotesMap = HashMap<String, RemoteConfig>;
pub type ShardsMap = HashMap<String, Vec<String>>;
pub type RemotesUpdateMap = HashMap<String, Option<RemoteConfig>>;
pub type ShardsUpdateMap = HashMap<String, Option<ShardsConfig>>;

/// Full network state returned by GET /network
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkState {
    pub remotes: Option<RemotesMap>,
    pub shards: Option<ShardsMap>,
    #[serde(rename = "self")]
    pub self_name: Option<String>,
    pub leader: Option<String>,
    pub version: Option<Uuid>,
}

/// Partial update body for PATCH /network
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remotes: Option<RemotesUpdateMap>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shards: Option<ShardsUpdateMap>,
    #[serde(rename = "self", skip_serializing_if = "Option::is_none")]
    pub self_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leader: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<Uuid>,
}

/// Response of PATCH /network.
///
/// Meilisearch enqueues a `networkTopologyChange` task when the network has a leader.
/// Without a leader, it applies the update at once and returns the new network state.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum NetworkUpdateResponse {
    Task(TaskInfo),
    Network(NetworkState),
}
