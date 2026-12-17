use serde::de::Error as SerdeError;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashMap, time::Duration};
use time::OffsetDateTime;

use crate::{
    errors::*,
    indexes::*,
    key::{Key, KeyBuilder, KeyUpdater, KeysQuery, KeysResults},
    network::{NetworkState, NetworkUpdate, NetworkUpdateResponse},
    request::*,
    search::*,
    task_info::TaskInfo,
    tasks::{Task, TaskUid, TasksCancelQuery, TasksDeleteQuery, TasksResults, TasksSearchQuery},
    utils::SleepBackend,
    webhooks::{WebhookCreate, WebhookInfo, WebhookList, WebhookUpdate},
    DefaultHttpClient,
};

/// The top-level struct of the SDK, representing a client containing [indexes](../indexes/struct.Index.html).
#[derive(Debug, Clone)]
pub struct Client<Http: HttpClient = DefaultHttpClient> {
    pub(crate) host: String,
    pub(crate) api_key: Option<String>,
    pub(crate) http_client: Http,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwapIndexes {
    pub indexes: (String, String),
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rename: Option<bool>,
}

#[cfg(feature = "reqwest")]
impl Client {
    /// Create a client using the specified server.
    ///
    /// Don't put a '/' at the end of the host.
    ///
    /// In production mode, see [the documentation about authentication](https://www.meilisearch.com/docs/learn/security/master_api_keys#authentication).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    ///
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// ```
    pub fn new(
        host: impl Into<String>,
        api_key: Option<impl Into<String>>,
    ) -> Result<Client, Error> {
        let api_key = api_key.map(|key| key.into());
        let http_client = crate::reqwest::ReqwestClient::new(api_key.as_deref())?;

        Ok(Client {
            host: host.into(),
            api_key,
            http_client,
        })
    }
}

impl<Http: HttpClient> Client<Http> {
    // Create a client with a custom http client
    pub fn new_with_client(
        host: impl Into<String>,
        api_key: Option<impl Into<String>>,
        http_client: Http,
    ) -> Client<Http> {
        Client {
            host: host.into(),
            api_key: api_key.map(|key| key.into()),
            http_client,
        }
    }

    fn parse_indexes_results_from_value(
        &self,
        value: &Value,
    ) -> Result<IndexesResults<Http>, Error> {
        let raw_indexes = value["results"]
            .as_array()
            .ok_or_else(|| serde_json::Error::custom("Missing or invalid 'results' field"))
            .map_err(Error::ParseError)?;

        let limit = value["limit"]
            .as_u64()
            .ok_or_else(|| serde_json::Error::custom("Missing or invalid 'limit' field"))
            .map_err(Error::ParseError)? as u32;

        let offset = value["offset"]
            .as_u64()
            .ok_or_else(|| serde_json::Error::custom("Missing or invalid 'offset' field"))
            .map_err(Error::ParseError)? as u32;

        let total = value["total"]
            .as_u64()
            .ok_or_else(|| serde_json::Error::custom("Missing or invalid 'total' field"))
            .map_err(Error::ParseError)? as u32;

        let results = raw_indexes
            .iter()
            .map(|raw_index| Index::from_value(raw_index.clone(), self.clone()))
            .collect::<Result<_, _>>()?;

        let indexes_results = IndexesResults {
            limit,
            offset,
            total,
            results,
        };

        Ok(indexes_results)
    }

    pub async fn execute_multi_search_query<T: 'static + DeserializeOwned + Send + Sync>(
        &self,
        body: &MultiSearchQuery<'_, '_, Http>,
    ) -> Result<MultiSearchResponse<T>, Error> {
        self.http_client
            .request::<(), &MultiSearchQuery<Http>, MultiSearchResponse<T>>(
                &format!("{}/multi-search", self.host),
                Method::Post { body, query: () },
                200,
            )
            .await
    }

    pub async fn execute_federated_multi_search_query<
        T: 'static + DeserializeOwned + Send + Sync,
    >(
        &self,
        body: &FederatedMultiSearchQuery<'_, '_, Http>,
    ) -> Result<FederatedMultiSearchResponse<T>, Error> {
        self.http_client
            .request::<(), &FederatedMultiSearchQuery<Http>, FederatedMultiSearchResponse<T>>(
                &format!("{}/multi-search", self.host),
                Method::Post { body, query: () },
                200,
            )
            .await
    }

    /// Make multiple search requests.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*, search::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// #[derive(Serialize, Deserialize, Debug)]
    /// struct Movie {
    ///     name: String,
    ///     description: String,
    /// }
    ///
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let mut movies = client.index("search");
    /// # // add some documents
    /// # movies.add_or_replace(&[Movie{name:String::from("Interstellar"), description:String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.")},Movie{name:String::from("Unknown"), description:String::from("Unknown")}], Some("name")).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    ///
    /// let search_query_1 = SearchQuery::new(&movies)
    ///     .with_query("Interstellar")
    ///     .build();
    /// let search_query_2 = SearchQuery::new(&movies)
    ///     .with_query("")
    ///     .build();
    ///
    /// let response = client
    ///     .multi_search()
    ///     .with_search_query(search_query_1)
    ///     .with_search_query(search_query_2)
    ///     .execute::<Movie>()
    ///     .await
    ///     .unwrap();
    ///
    /// assert_eq!(response.results.len(), 2);
    /// # movies.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    ///
    /// # Federated Search
    ///
    /// You can use [`MultiSearchQuery::with_federation`] to perform a [federated
    /// search][1] where results from different indexes are merged and returned as
    /// one list.
    ///
    /// When executing a federated query, the type parameter `T` is less clear,
    /// as the documents in the different indexes potentially have different
    /// fields and you might have one Rust type per index. In most cases, you
    /// either want to create an enum with one variant per index and `#[serde
    /// (untagged)]` attribute, or if you need more control, just pass
    /// `serde_json::Map<String, serde_json::Value>` and then deserialize that
    /// into the appropriate target types later.
    ///
    /// [1]: https://www.meilisearch.com/docs/learn/multi_search/multi_search_vs_federated_search#what-is-federated-search
    #[must_use]
    pub fn multi_search(&self) -> MultiSearchQuery<'_, '_, Http> {
        MultiSearchQuery::new(self)
    }

    /// Return the host associated with this index.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*};
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// let client = Client::new("http://doggo.dog", Some(MEILISEARCH_API_KEY)).unwrap();
    ///
    /// assert_eq!(client.get_host(), "http://doggo.dog");
    /// ```
    #[must_use]
    pub fn get_host(&self) -> &str {
        &self.host
    }

    /// Return the api key associated with this index.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*};
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// let client = Client::new(MEILISEARCH_URL, Some("doggo")).unwrap();
    ///
    /// assert_eq!(client.get_api_key(), Some("doggo"));
    /// ```
    #[must_use]
    pub fn get_api_key(&self) -> Option<&str> {
        self.api_key.as_deref()
    }

    /// List all [Indexes](Index) with query parameters and return values as instances of [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let indexes: IndexesResults = client.list_all_indexes().await.unwrap();
    ///
    /// let indexes: IndexesResults = client.list_all_indexes().await.unwrap();
    /// println!("{:?}", indexes);
    /// # });
    /// ```
    pub async fn list_all_indexes(&self) -> Result<IndexesResults<Http>, Error> {
        let value = self.list_all_indexes_raw().await?;
        let indexes_results = self.parse_indexes_results_from_value(&value)?;
        Ok(indexes_results)
    }

    /// List all [Indexes](Index) and returns values as instances of [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let mut query = IndexesQuery::new(&client);
    /// query.with_limit(1);
    ///
    /// let indexes: IndexesResults = client.list_all_indexes_with(&query).await.unwrap();
    ///
    /// assert_eq!(indexes.limit, 1);
    /// # });
    /// ```
    pub async fn list_all_indexes_with(
        &self,
        indexes_query: &IndexesQuery<'_, Http>,
    ) -> Result<IndexesResults<Http>, Error> {
        let value = self.list_all_indexes_raw_with(indexes_query).await?;
        let indexes_results = self.parse_indexes_results_from_value(&value)?;

        Ok(indexes_results)
    }

    /// List all [Indexes](Index) and returns as Json.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let json_indexes = client.list_all_indexes_raw().await.unwrap();
    ///
    /// println!("{:?}", json_indexes);
    /// # });
    /// ```
    pub async fn list_all_indexes_raw(&self) -> Result<Value, Error> {
        let json_indexes = self
            .http_client
            .request::<(), (), Value>(
                &format!("{}/indexes", self.host),
                Method::Get { query: () },
                200,
            )
            .await?;

        Ok(json_indexes)
    }

    /// List all [Indexes](Index) with query parameters and returns as Json.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let mut query = IndexesQuery::new(&client);
    /// query.with_limit(1);
    ///
    /// let json_indexes = client.list_all_indexes_raw_with(&query).await.unwrap();
    ///
    /// println!("{:?}", json_indexes);
    /// # });
    /// ```
    pub async fn list_all_indexes_raw_with(
        &self,
        indexes_query: &IndexesQuery<'_, Http>,
    ) -> Result<Value, Error> {
        let json_indexes = self
            .http_client
            .request::<&IndexesQuery<Http>, (), Value>(
                &format!("{}/indexes", self.host),
                Method::Get {
                    query: indexes_query,
                },
                200,
            )
            .await?;

        Ok(json_indexes)
    }

    /// Get an [Index], this index should already exist.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let index = client.create_index("get_index", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap().try_make_index(&client).unwrap();
    /// let index = client.get_index("get_index").await.unwrap();
    ///
    /// assert_eq!(index.as_ref(), "get_index");
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_index(&self, uid: impl AsRef<str>) -> Result<Index<Http>, Error> {
        let mut idx = self.index(uid.as_ref());
        idx.fetch_info().await?;
        Ok(idx)
    }

    /// Get a raw JSON [Index], this index should already exist.
    ///
    /// If you use it directly from an [Index], you can use the method [`Index::fetch_info`], which is the equivalent method from an index.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let index = client.create_index("get_raw_index", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap().try_make_index(&client).unwrap();
    /// let raw_index = client.get_raw_index("get_raw_index").await.unwrap();
    ///
    /// assert_eq!(raw_index.get("uid").unwrap().as_str().unwrap(), "get_raw_index");
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_raw_index(&self, uid: impl AsRef<str>) -> Result<Value, Error> {
        self.http_client
            .request::<(), (), Value>(
                &format!("{}/indexes/{}", self.host, uid.as_ref()),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Create a corresponding object of an [Index] without any check or doing an HTTP call.
    pub fn index(&self, uid: impl Into<String>) -> Index<Http> {
        Index::new(uid, self.clone())
    }

    /// Create an [Index].
    ///
    /// The second parameter will be used as the primary key of the new index.
    /// If it is not specified, Meilisearch will **try** to infer the primary key.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// // Create a new index called movies and access it
    /// let task = client.create_index("create_index", None).await.unwrap();
    ///
    /// // Wait for the task to complete
    /// let task = task.wait_for_completion(&client, None, None).await.unwrap();
    ///
    /// // Try to get the inner index if the task succeeded
    /// let index = task.try_make_index(&client).unwrap();
    ///
    /// assert_eq!(index.as_ref(), "create_index");
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn create_index(
        &self,
        uid: impl AsRef<str>,
        primary_key: Option<&str>,
    ) -> Result<TaskInfo, Error> {
        self.http_client
            .request::<(), Value, TaskInfo>(
                &format!("{}/indexes", self.host),
                Method::Post {
                    query: (),
                    body: json!({
                        "uid": uid.as_ref(),
                        "primaryKey": primary_key,
                    }),
                },
                202,
            )
            .await
    }

    /// Delete an index from its UID.
    ///
    /// To delete an [Index], use the [`Index::delete`] method.
    pub async fn delete_index(&self, uid: impl AsRef<str>) -> Result<TaskInfo, Error> {
        self.http_client
            .request::<(), (), TaskInfo>(
                &format!("{}/indexes/{}", self.host, uid.as_ref()),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Alias for [`Client::list_all_indexes`].
    pub async fn get_indexes(&self) -> Result<IndexesResults<Http>, Error> {
        self.list_all_indexes().await
    }

    /// Alias for [`Client::list_all_indexes_with`].
    pub async fn get_indexes_with(
        &self,
        indexes_query: &IndexesQuery<'_, Http>,
    ) -> Result<IndexesResults<Http>, Error> {
        self.list_all_indexes_with(indexes_query).await
    }

    /// Alias for [`Client::list_all_indexes_raw`].
    pub async fn get_indexes_raw(&self) -> Result<Value, Error> {
        self.list_all_indexes_raw().await
    }

    /// Alias for [`Client::list_all_indexes_raw_with`].
    pub async fn get_indexes_raw_with(
        &self,
        indexes_query: &IndexesQuery<'_, Http>,
    ) -> Result<Value, Error> {
        self.list_all_indexes_raw_with(indexes_query).await
    }

    /// Swaps a list of two [Indexes](Index).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let task_index_1 = client.create_index("swap_index_1", None).await.unwrap();
    /// let task_index_2 = client.create_index("swap_index_2", None).await.unwrap();
    ///
    /// // Wait for the task to complete
    /// task_index_2.wait_for_completion(&client, None, None).await.unwrap();
    ///
    /// let task = client
    ///     .swap_indexes([&SwapIndexes {
    ///         indexes: (
    ///             "swap_index_1".to_string(),
    ///             "swap_index_2".to_string(),
    ///         ),
    ///         rename: None,
    ///     }])
    ///     .await
    ///     .unwrap();
    ///
    /// client.index("swap_index_1").delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// client.index("swap_index_2").delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn swap_indexes(
        &self,
        indexes: impl IntoIterator<Item = &SwapIndexes>,
    ) -> Result<TaskInfo, Error> {
        self.http_client
            .request::<(), Vec<&SwapIndexes>, TaskInfo>(
                &format!("{}/swap-indexes", self.host),
                Method::Post {
                    query: (),
                    body: indexes.into_iter().collect(),
                },
                202,
            )
            .await
    }

    /// Get stats of all [Indexes](Index).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let stats = client.get_stats().await.unwrap();
    /// # });
    /// ```
    pub async fn get_stats(&self) -> Result<ClientStats, Error> {
        self.http_client
            .request::<(), (), ClientStats>(
                &format!("{}/stats", self.host),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get health of Meilisearch server.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, errors::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let health = client.health().await.unwrap();
    ///
    /// assert_eq!(health.status, "available");
    /// # });
    /// ```
    pub async fn health(&self) -> Result<Health, Error> {
        self.http_client
            .request::<(), (), Health>(
                &format!("{}/health", self.host),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get health of Meilisearch server.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::client::*;
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let health = client.is_healthy().await;
    ///
    /// assert_eq!(health, true);
    /// # });
    /// ```
    pub async fn is_healthy(&self) -> bool {
        if let Ok(health) = self.health().await {
            health.status.as_str() == "available"
        } else {
            false
        }
    }

    /// Get the API [Keys](Key) from Meilisearch with parameters.
    ///
    /// See [`Client::create_key`], [`Client::get_key`], and the [meilisearch documentation](https://www.meilisearch.com/docs/reference/api/keys#get-all-keys).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, errors::Error, key::KeysQuery};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let mut query = KeysQuery::new();
    /// query.with_limit(1);
    ///
    /// let keys = client.get_keys_with(&query).await.unwrap();
    ///
    /// assert_eq!(keys.results.len(), 1);
    /// # });
    /// ```
    pub async fn get_keys_with(&self, keys_query: &KeysQuery) -> Result<KeysResults, Error> {
        let keys = self
            .http_client
            .request::<&KeysQuery, (), KeysResults>(
                &format!("{}/keys", self.host),
                Method::Get { query: keys_query },
                200,
            )
            .await?;

        Ok(keys)
    }

    /// Get the API [Keys](Key) from Meilisearch.
    ///
    /// See [`Client::create_key`], [`Client::get_key`], and the [meilisearch documentation](https://www.meilisearch.com/docs/reference/api/keys#get-all-keys).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, errors::Error, key::KeyBuilder};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let keys = client.get_keys().await.unwrap();
    ///
    /// assert_eq!(keys.limit, 20);
    /// # });
    /// ```
    pub async fn get_keys(&self) -> Result<KeysResults, Error> {
        let keys = self
            .http_client
            .request::<(), (), KeysResults>(
                &format!("{}/keys", self.host),
                Method::Get { query: () },
                200,
            )
            .await?;

        Ok(keys)
    }

    /// Get one API [Key] from Meilisearch.
    ///
    /// See also [`Client::create_key`], [`Client::get_keys`], and the [meilisearch documentation](https://www.meilisearch.com/docs/reference/api/keys#get-one-key).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, errors::Error, key::KeyBuilder};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let key = client.get_keys().await.unwrap().results.into_iter()
    /// #    .find(|k| k.name.as_ref().map_or(false, |name| name.starts_with("Default Search API Key")))
    /// #    .expect("No default search key");
    /// let key = client.get_key(key).await.expect("Invalid key");
    ///
    /// assert_eq!(key.name, Some("Default Search API Key".to_string()));
    /// # });
    /// ```
    pub async fn get_key(&self, key: impl AsRef<str>) -> Result<Key, Error> {
        self.http_client
            .request::<(), (), Key>(
                &format!("{}/keys/{}", self.host, key.as_ref()),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Delete an API [Key] from Meilisearch.
    ///
    /// See also [`Client::create_key`], [`Client::update_key`], [`Client::get_key`], and the [meilisearch documentation](https://www.meilisearch.com/docs/reference/api/keys#delete-a-key).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, errors::Error, key::KeyBuilder};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let key = KeyBuilder::new();
    /// let key = client.create_key(key).await.unwrap();
    /// let inner_key = key.key.clone();
    ///
    /// client.delete_key(key).await.unwrap();
    ///
    /// let keys = client.get_keys().await.unwrap();
    ///
    /// assert!(keys.results.iter().all(|key| key.key != inner_key));
    /// # });
    /// ```
    pub async fn delete_key(&self, key: impl AsRef<str>) -> Result<(), Error> {
        self.http_client
            .request::<(), (), ()>(
                &format!("{}/keys/{}", self.host, key.as_ref()),
                Method::Delete { query: () },
                204,
            )
            .await
    }

    /// Create an API [Key] in Meilisearch.
    ///
    /// See also [`Client::update_key`], [`Client::delete_key`], [`Client::get_key`], and the [meilisearch documentation](https://www.meilisearch.com/docs/reference/api/keys#create-a-key).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, errors::Error, key::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let name = "create_key".to_string();
    /// let mut key = KeyBuilder::new();
    /// key.with_name(&name);
    ///
    /// let key = client.create_key(key).await.unwrap();
    ///
    /// assert_eq!(key.name, Some(name));
    /// # client.delete_key(key).await.unwrap();
    /// # });
    /// ```
    pub async fn create_key(&self, key: impl AsRef<KeyBuilder>) -> Result<Key, Error> {
        self.http_client
            .request::<(), &KeyBuilder, Key>(
                &format!("{}/keys", self.host),
                Method::Post {
                    query: (),
                    body: key.as_ref(),
                },
                201,
            )
            .await
    }

    /// Update an API [Key] in Meilisearch.
    ///
    /// See also [`Client::create_key`], [`Client::delete_key`], [`Client::get_key`], and the [meilisearch documentation](https://www.meilisearch.com/docs/reference/api/keys#update-a-key).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, errors::Error, key::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let new_key = KeyBuilder::new();
    /// let mut new_key = client.create_key(new_key).await.unwrap();
    /// let mut key_update = KeyUpdater::new(new_key);
    ///
    /// let name = "my name".to_string();
    /// key_update.with_name(&name);
    ///
    /// let key = client.update_key(key_update).await.unwrap();
    ///
    /// assert_eq!(key.name, Some(name));
    /// # client.delete_key(key).await.unwrap();
    /// # });
    /// ```
    pub async fn update_key(&self, key: impl AsRef<KeyUpdater>) -> Result<Key, Error> {
        self.http_client
            .request::<(), &KeyUpdater, Key>(
                &format!("{}/keys/{}", self.host, key.as_ref().key),
                Method::Patch {
                    body: key.as_ref(),
                    query: (),
                },
                200,
            )
            .await
    }

    /// Get version of the Meilisearch server.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::client::*;
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let version = client.get_version().await.unwrap();
    /// # });
    /// ```
    pub async fn get_version(&self) -> Result<Version, Error> {
        self.http_client
            .request::<(), (), Version>(
                &format!("{}/version", self.host),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Wait until Meilisearch processes a [Task], and get its status.
    ///
    /// `task_id` = A task uid, or a value that holds one such as a [`TaskInfo`] or a [`Task`].
    ///
    /// `interval` = The frequency at which the server should be polled. **Default = 50ms**
    ///
    /// `timeout` = The maximum time to wait for processing to complete. **Default = 5000ms**
    ///
    /// If the waited time exceeds `timeout` then an [`Error::Timeout`] will be returned.
    ///
    /// See also [`Index::wait_for_task`, `Task::wait_for_completion`, `TaskInfo::wait_for_completion`].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, tasks::*};
    /// # use serde::{Serialize, Deserialize};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// #
    /// # #[derive(Debug, Serialize, Deserialize, PartialEq)]
    /// # struct Document {
    /// #    id: usize,
    /// #    value: String,
    /// #    kind: String,
    /// # }
    /// #
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movies = client.index("movies_client_wait_for_task");
    ///
    /// let task = movies.add_documents(&[
    ///     Document { id: 0, kind: "title".into(), value: "The Social Network".to_string() },
    ///     Document { id: 1, kind: "title".into(), value: "Harry Potter and the Sorcerer's Stone".to_string() },
    /// ], None).await.unwrap();
    ///
    /// let task_uid = task.get_task_uid();
    /// let status = client.wait_for_task(task, None, None).await.unwrap();
    ///
    /// assert!(matches!(status, Task::Succeeded { .. }));
    ///
    /// // Or with the task uid only
    /// let status = client.wait_for_task(task_uid, None, None).await.unwrap();
    /// # movies.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn wait_for_task(
        &self,
        task_id: impl TaskUid,
        interval: Option<Duration>,
        timeout: Option<Duration>,
    ) -> Result<Task, Error> {
        let interval = interval.unwrap_or_else(|| Duration::from_millis(50));
        let timeout = timeout.unwrap_or_else(|| Duration::from_millis(5000));

        let mut elapsed_time = Duration::new(0, 0);
        let mut task_result: Result<Task, Error>;

        while timeout > elapsed_time {
            task_result = self.get_task(task_id.task_uid()).await;
            match task_result {
                Ok(status) => match status {
                    Task::Failed { .. } | Task::Succeeded { .. } => {
                        return self.get_task(task_id.task_uid()).await;
                    }
                    Task::Enqueued { .. } | Task::Processing { .. } => {
                        elapsed_time += interval;
                        self.sleep_backend().sleep(interval).await;
                    }
                },
                Err(error) => return Err(error),
            };
        }

        Err(Error::Timeout)
    }

    /// Get a task from the server given a task uid, or a value that holds one such as a [`TaskInfo`] or a [`Task`].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, tasks::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let index = client.create_index("movies_get_task", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap().try_make_index(&client).unwrap();
    /// let task = index.delete_all_documents().await.unwrap();
    ///
    /// let task = client.get_task(task).await.unwrap();
    ///
    /// // Or with the task uid only
    /// let task = client.get_task(task.get_uid()).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_task(&self, task_id: impl TaskUid) -> Result<Task, Error> {
        self.http_client
            .request::<(), (), Task>(
                &format!("{}/tasks/{}", self.host, task_id.task_uid()),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get all tasks with query parameters from the server.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, tasks::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let mut query = TasksSearchQuery::new(&client);
    /// query.with_index_uids(["get_tasks_with"]);
    ///
    /// let tasks = client.get_tasks_with(&query).await.unwrap();
    /// # });
    /// ```
    pub async fn get_tasks_with(
        &self,
        tasks_query: &TasksSearchQuery<'_, Http>,
    ) -> Result<TasksResults, Error> {
        let tasks = self
            .http_client
            .request::<&TasksSearchQuery<Http>, (), TasksResults>(
                &format!("{}/tasks", self.host),
                Method::Get { query: tasks_query },
                200,
            )
            .await?;

        Ok(tasks)
    }

    /// Get the documents associated with a task.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, tasks::*};
    /// # use serde::{Serialize, Deserialize};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// # #[derive(Debug, Serialize, Deserialize, PartialEq)]
    /// # struct Document {
    /// #    id: usize,
    /// #    value: String,
    /// #    kind: String,
    /// # }
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let index = client.create_index("movies_get_task_documents", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap().try_make_index(&client).unwrap();
    /// let task = index.add_documents(&[
    ///     Document { id: 0, kind: "title".into(), value: "The Social Network".to_string() },
    ///     Document { id: 1, kind: "title".into(), value: "Harry Potter and the Sorcerer's Stone".to_string() },
    /// ], None).await.unwrap();
    ///
    ///
    /// let documents = client.get_task_documents(task).await.unwrap();
    /// println!("DOCUMENTS: {:?}", documents);
    ///
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    pub async fn get_task_documents(&self, task_id: impl AsRef<u32>) -> Result<Vec<Value>, Error> {
        self.http_client
            .request_ndjson::<(), ()>(
                &format!("{}/tasks/{}/documents", self.host, task_id.as_ref()),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Cancel tasks with filters [`TasksCancelQuery`].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, tasks::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let mut query = TasksCancelQuery::new(&client);
    /// query.with_index_uids(["movies"]);
    ///
    /// let res = client.cancel_tasks_with(&query).await.unwrap();
    /// # });
    /// ```
    pub async fn cancel_tasks_with(
        &self,
        filters: &TasksCancelQuery<'_, Http>,
    ) -> Result<TaskInfo, Error> {
        let tasks = self
            .http_client
            .request::<&TasksCancelQuery<Http>, (), TaskInfo>(
                &format!("{}/tasks/cancel", self.host),
                Method::Post {
                    query: filters,
                    body: (),
                },
                200,
            )
            .await?;

        Ok(tasks)
    }

    /// Delete tasks with filters [`TasksDeleteQuery`].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, tasks::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let mut query = TasksDeleteQuery::new(&client);
    /// query.with_index_uids(["movies"]);
    ///
    /// let res = client.delete_tasks_with(&query).await.unwrap();
    /// # });
    /// ```
    pub async fn delete_tasks_with(
        &self,
        filters: &TasksDeleteQuery<'_, Http>,
    ) -> Result<TaskInfo, Error> {
        let tasks = self
            .http_client
            .request::<&TasksDeleteQuery<Http>, (), TaskInfo>(
                &format!("{}/tasks", self.host),
                Method::Delete { query: filters },
                200,
            )
            .await?;

        Ok(tasks)
    }

    /// Get all tasks from the server.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, tasks::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let tasks = client.get_tasks().await.unwrap();
    ///
    /// assert!(tasks.results.len() > 0);
    /// # });
    /// ```
    pub async fn get_tasks(&self) -> Result<TasksResults, Error> {
        let tasks = self
            .http_client
            .request::<(), (), TasksResults>(
                &format!("{}/tasks", self.host),
                Method::Get { query: () },
                200,
            )
            .await?;

        Ok(tasks)
    }

    /// List batches using the Batches API.
    ///
    /// See: https://www.meilisearch.com/docs/reference/api/batches
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::client::Client;
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let batches = client.get_batches().await.unwrap();
    /// # let _ = batches;
    /// # });
    /// ```
    pub async fn get_batches(&self) -> Result<crate::batches::BatchesResults, Error> {
        let res = self
            .http_client
            .request::<(), (), crate::batches::BatchesResults>(
                &format!("{}/batches", self.host),
                Method::Get { query: () },
                200,
            )
            .await?;
        Ok(res)
    }

    /// List batches with pagination filters.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::Client, batches::BatchesQuery};
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let mut query = BatchesQuery::new(&client);
    /// query.with_limit(1);
    /// let batches = client.get_batches_with(&query).await.unwrap();
    /// # let _ = batches;
    /// # });
    /// ```
    pub async fn get_batches_with(
        &self,
        query: &crate::batches::BatchesQuery<'_, Http>,
    ) -> Result<crate::batches::BatchesResults, Error> {
        let res = self
            .http_client
            .request::<&crate::batches::BatchesQuery<'_, Http>, (), crate::batches::BatchesResults>(
                &format!("{}/batches", self.host),
                Method::Get { query },
                200,
            )
            .await?;
        Ok(res)
    }

    /// Get a single batch by its uid.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::client::Client;
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let uid: u32 = 42;
    /// let batch = client.get_batch(uid).await.unwrap();
    /// # let _ = batch;
    /// # });
    /// ```
    pub async fn get_batch(&self, uid: u32) -> Result<crate::batches::Batch, Error> {
        let res = self
            .http_client
            .request::<(), (), crate::batches::Batch>(
                &format!("{}/batches/{}", self.host, uid),
                Method::Get { query: () },
                200,
            )
            .await?;
        Ok(res)
    }

    /// Generates a new tenant token.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::client::Client;
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let api_key_uid = "76cf8b87-fd12-4688-ad34-260d930ca4f4".to_string();
    /// let token = client.generate_tenant_token(api_key_uid, serde_json::json!(["*"]), None, None).unwrap();
    ///
    /// let client = Client::new(MEILISEARCH_URL, Some(token)).unwrap();
    /// # });
    /// ```
    #[cfg(not(target_arch = "wasm32"))]
    pub fn generate_tenant_token(
        &self,
        api_key_uid: String,
        search_rules: Value,
        api_key: Option<&str>,
        expires_at: Option<OffsetDateTime>,
    ) -> Result<String, Error> {
        let api_key = match self.get_api_key() {
            Some(key) => api_key.unwrap_or(key),
            None => {
                return Err(Error::CantUseWithoutApiKey(
                    "generate_tenant_token".to_string(),
                ))
            }
        };

        crate::tenant_tokens::generate_tenant_token(api_key_uid, search_rules, api_key, expires_at)
    }

    /// Get the current network state (/network).
    ///
    /// Includes the `leader` and `version` fields introduced in Meilisearch v1.30.
    pub async fn get_network_state(&self) -> Result<NetworkState, Error> {
        self.http_client
            .request::<(), (), NetworkState>(
                &format!("{}/network", self.host),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Partially update the network state (/network).
    ///
    /// Returns a `networkTopologyChange` task that can be awaited for completion when the network has a leader,
    /// or the updated network state otherwise. See [`NetworkUpdateResponse`].
    pub async fn update_network_state(
        &self,
        body: &NetworkUpdate,
    ) -> Result<NetworkUpdateResponse, Error> {
        self.http_client
            .request::<(), &NetworkUpdate, NetworkUpdateResponse>(
                &format!("{}/network", self.host),
                Method::Patch { query: (), body },
                202,
            )
            .await
    }

    /// Convenience: set self to a remote name.
    pub async fn set_self_remote(&self, name: &str) -> Result<NetworkUpdateResponse, Error> {
        let update = NetworkUpdate {
            self_name: Some(name.to_string()),
            ..NetworkUpdate::default()
        };
        self.update_network_state(&update).await
    }

    /// Convenience: set the leader value in the network configuration.
    ///
    /// This is required when enabling sharding in Meilisearch v1.30+.
    pub async fn set_network_leader(&self, leader: &str) -> Result<NetworkUpdateResponse, Error> {
        let update = NetworkUpdate {
            leader: Some(leader.to_string()),
            ..NetworkUpdate::default()
        };
        self.update_network_state(&update).await
    }

    /// List all webhooks registered on the Meilisearch instance.
    ///
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, webhooks::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// if let Ok(webhooks) = client.get_webhooks().await {
    ///     println!("{}", webhooks.results.len());
    /// }
    /// # });
    /// ```
    pub async fn get_webhooks(&self) -> Result<WebhookList, Error> {
        self.http_client
            .request::<(), (), WebhookList>(
                &format!("{}/webhooks", self.host),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Retrieve a single webhook by its UUID.
    ///
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, webhooks::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # if let Ok(created) = client.create_webhook(&WebhookCreate::new("https://example.com")).await {
    /// if let Ok(webhook) = client.get_webhook(&created.uuid.to_string()).await {
    ///     println!("{}", webhook.webhook.url);
    /// #   let _ = client.delete_webhook(&webhook.uuid.to_string()).await;
    /// }
    /// # }
    /// # });
    /// ```
    pub async fn get_webhook(&self, uuid: impl AsRef<str>) -> Result<WebhookInfo, Error> {
        self.http_client
            .request::<(), (), WebhookInfo>(
                &format!("{}/webhooks/{}", self.host, uuid.as_ref()),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Create a new webhook.
    ///
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, webhooks::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// if let Ok(webhook) = client
    ///     .create_webhook(&WebhookCreate::new("https://example.com/webhook"))
    ///     .await
    /// {
    ///     assert!(webhook.is_editable);
    /// #   let _ = client.delete_webhook(&webhook.uuid.to_string()).await;
    /// }
    /// # });
    /// ```
    pub async fn create_webhook(&self, webhook: &WebhookCreate) -> Result<WebhookInfo, Error> {
        self.http_client
            .request::<(), &WebhookCreate, WebhookInfo>(
                &format!("{}/webhooks", self.host),
                Method::Post {
                    query: (),
                    body: webhook,
                },
                201,
            )
            .await
    }

    /// Update an existing webhook.
    ///
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, webhooks::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// if let Ok(webhook) = client.create_webhook(&WebhookCreate::new("https://example.com")).await {
    ///     let mut update = WebhookUpdate::new();
    ///     update.set_header("authorization", "SECURITY_KEY");
    ///     let _ = client
    ///         .update_webhook(&webhook.uuid.to_string(), &update)
    ///         .await;
    /// #   let _ = client.delete_webhook(&webhook.uuid.to_string()).await;
    /// }
    /// # });
    /// ```
    pub async fn update_webhook(
        &self,
        uuid: impl AsRef<str>,
        webhook: &WebhookUpdate,
    ) -> Result<WebhookInfo, Error> {
        self.http_client
            .request::<(), &WebhookUpdate, WebhookInfo>(
                &format!("{}/webhooks/{}", self.host, uuid.as_ref()),
                Method::Patch {
                    query: (),
                    body: webhook,
                },
                200,
            )
            .await
    }

    /// Delete a webhook by its UUID.
    ///
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, webhooks::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// if let Ok(webhook) = client.create_webhook(&WebhookCreate::new("https://example.com")).await {
    ///     let _ = client.delete_webhook(&webhook.uuid.to_string()).await;
    /// }
    /// # });
    /// ```
    pub async fn delete_webhook(&self, uuid: impl AsRef<str>) -> Result<(), Error> {
        self.http_client
            .request::<(), (), ()>(
                &format!("{}/webhooks/{}", self.host, uuid.as_ref()),
                Method::Delete { query: () },
                204,
            )
            .await
    }

    fn sleep_backend(&self) -> SleepBackend {
        SleepBackend::infer(self.http_client.is_tokio())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientStats {
    /// Storage space claimed by Meilisearch and LMDB in bytes
    pub database_size: usize,

    /// Storage space used by the database in bytes, excluding unused space claimed by LMDB
    pub used_database_size: usize,

    /// When the last update was made to the database in the `RFC 3339` format
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_update: Option<OffsetDateTime>,

    /// The statistics for each index found in the database
    pub indexes: HashMap<String, IndexStats>,
}

/// Health of the Meilisearch server.
///
/// # Example
///
/// ```
/// # use meilisearch_sdk::{client::*, indexes::*, errors::Error};
/// Health {
///     status: "available".to_string(),
/// };
/// ```
#[derive(Debug, Clone, Deserialize)]
pub struct Health {
    pub status: String,
}

/// Version of a Meilisearch server.
///
/// # Example
///
/// ```
/// # use meilisearch_sdk::{client::*, indexes::*, errors::Error};
/// Version {
///     commit_sha: "b46889b5f0f2f8b91438a08a358ba8f05fc09fc1".to_string(),
///     commit_date: "2019-11-15T09:51:54.278247+00:00".to_string(),
///     pkg_version: "0.1.1".to_string(),
/// };
/// ```
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub commit_sha: String,
    pub commit_date: String,
    pub pkg_version: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::RemoteConfig;
    use crate::tasks::TaskType;

    #[tokio::test]
    async fn test_get_network_state_parses_leader_and_version() {
        let mut s = mockito::Server::new_async().await;
        let base = s.url();

        let response_body = serde_json::json!({
            "remotes": {
                "ms-00": {
                    "url": "http://ms-00",
                    "searchApiKey": "SEARCH",
                    "writeApiKey": "WRITE"
                },
                "ms-01": {
                    "url": "http://ms-01",
                    "searchApiKey": "SEARCH-1"
                }
            },
            "self": "ms-00",
            "leader": "ms-00",
            "version": "00000000-0000-0000-0000-000000000000"
        })
        .to_string();

        let _m = s
            .mock("GET", "/network")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(response_body)
            .create_async()
            .await;

        let client = Client::new(base, None::<String>).unwrap();
        let state = client.get_network_state().await.unwrap();
        assert_eq!(state.leader.as_deref(), Some("ms-00"));
        assert_eq!(
            state
                .version
                .expect("version should be present")
                .to_string(),
            "00000000-0000-0000-0000-000000000000"
        );
        let remotes = state.remotes.expect("remotes should be present");
        let ms00 = remotes.get("ms-00").expect("ms-00 should exist");
        assert_eq!(ms00.write_api_key.as_deref(), Some("WRITE"));
        let ms01 = remotes.get("ms-01").expect("ms-01 should exist");
        assert_eq!(ms01.write_api_key, None);
    }

    #[tokio::test]
    async fn test_update_network_returns_task() {
        let mut s = mockito::Server::new_async().await;
        let base = s.url();

        let response_body = serde_json::json!({
            "taskUid": 42,
            "indexUid": null,
            "status": "enqueued",
            "type": "networkTopologyChange",
            "enqueuedAt": "2024-10-11T11:49:53.000Z",
            "details": {
                "oldVersion": "00000000-0000-0000-0000-000000000000",
                "newVersion": "11111111-1111-1111-1111-111111111111"
            }
        })
        .to_string();

        let _m = s
            .mock("PATCH", "/network")
            .with_status(202)
            .with_header("content-type", "application/json")
            .with_body(response_body)
            .create_async()
            .await;

        let client = Client::new(base, None::<String>).unwrap();
        let update = NetworkUpdate {
            leader: Some("ms-01".to_string()),
            remotes: Some(std::iter::once(("ms-02".to_string(), None::<RemoteConfig>)).collect()),
            ..NetworkUpdate::default()
        };

        let response = client
            .update_network_state(&update)
            .await
            .expect("update_network_state failed");
        let NetworkUpdateResponse::Task(task) = response else {
            panic!("expected a task, got {:?}", response);
        };
        assert_eq!(task.task_uid, 42);
        match task.update_type {
            TaskType::NetworkTopologyChange { details } => {
                let details = details.expect("details should be present");
                assert_eq!(
                    details
                        .info
                        .get("newVersion")
                        .and_then(|v| v.as_str())
                        .unwrap(),
                    "11111111-1111-1111-1111-111111111111"
                );
            }
            _ => panic!("expected NetworkTopologyChange task"),
        }
    }

    #[tokio::test]
    async fn test_update_network_without_leader_returns_network() {
        let mut s = mockito::Server::new_async().await;
        let base = s.url();

        // Response of Meilisearch v1.60.1 when the network has no leader
        let response_body = serde_json::json!({
            "self": "ms-00",
            "remotes": {
                "ms-00": {
                    "url": "http://ms-00",
                    "searchApiKey": "XXX...",
                    "writeApiKey": null,
                    "status": "available"
                }
            },
            "shards": {},
            "leader": null,
            "version": "01a27fed-9bd9-72c0-af59-b8bfcfddda78"
        })
        .to_string();

        let _m = s
            .mock("PATCH", "/network")
            .match_body(mockito::Matcher::Json(
                serde_json::json!({ "self": "ms-00" }),
            ))
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(response_body)
            .create_async()
            .await;

        let client = Client::new(base, None::<String>).unwrap();
        let response = client.set_self_remote("ms-00").await.unwrap();
        let NetworkUpdateResponse::Network(network) = response else {
            panic!("expected the network, got {:?}", response);
        };
        assert_eq!(network.self_name.as_deref(), Some("ms-00"));
        assert_eq!(network.leader, None);
        assert!(network.remotes.unwrap().contains_key("ms-00"));
    }

    use big_s::S;
    use time::OffsetDateTime;

    use meilisearch_test_macro::meilisearch_test;

    use crate::{key::Action, reqwest::qualified_version};

    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    struct Document {
        id: String,
    }

    #[meilisearch_test]
    async fn test_get_task_with_uid(client: Client, index: Index) {
        let task_info = index.delete_all_documents().await.unwrap();

        let task = client.get_task(task_info.task_uid).await.unwrap();

        assert_eq!(task.get_uid(), task_info.task_uid);
    }

    #[meilisearch_test]
    async fn test_wait_for_task_with_uid(client: Client, index: Index) {
        let task_info = index.delete_all_documents().await.unwrap();

        let task = client
            .wait_for_task(task_info.task_uid, None, None)
            .await
            .unwrap();

        assert_eq!(task.get_uid(), task_info.task_uid);
        assert!(matches!(task, Task::Succeeded { .. }));
    }

    #[meilisearch_test]
    async fn test_set_self_remote_without_leader(client: Client) {
        let mut features = crate::features::ExperimentalFeatures::new(&client);
        features.set_network(true);
        features.update().await.unwrap();

        let response = client.set_self_remote("ms-00").await.unwrap();

        let NetworkUpdateResponse::Network(network) = response else {
            panic!("expected the network, got {:?}", response);
        };
        assert_eq!(network.self_name.as_deref(), Some("ms-00"));
    }

    #[meilisearch_test]
    async fn test_swapping_two_indexes(client: Client) {
        let index_1 = client.index("test_swapping_two_indexes_1");
        let index_2 = client.index("test_swapping_two_indexes_2");

        let t0 = index_1
            .add_documents(
                &[Document {
                    id: "1".to_string(),
                }],
                None,
            )
            .await
            .unwrap();

        index_2
            .add_documents(
                &[Document {
                    id: "2".to_string(),
                }],
                None,
            )
            .await
            .unwrap();

        t0.wait_for_completion(&client, None, None).await.unwrap();

        let task = client
            .swap_indexes([&SwapIndexes {
                indexes: (
                    "test_swapping_two_indexes_1".to_string(),
                    "test_swapping_two_indexes_2".to_string(),
                ),
                rename: None,
            }])
            .await
            .unwrap();
        task.wait_for_completion(&client, None, None).await.unwrap();

        let document = index_1.get_document("2").await.unwrap();

        assert_eq!(
            Document {
                id: "2".to_string()
            },
            document
        );
    }

    #[meilisearch_test]
    async fn test_methods_has_qualified_version_as_header() {
        let mut s = mockito::Server::new_async().await;
        let mock_server_url = s.url();
        let path = "/hello";
        let address = &format!("{mock_server_url}{path}");
        let user_agent = &*qualified_version();
        let client = Client::new(mock_server_url, None::<String>).unwrap();

        let assertions = vec![
            (
                s.mock("GET", path)
                    .match_header("User-Agent", user_agent)
                    .create_async()
                    .await,
                client
                    .http_client
                    .request::<(), (), ()>(address, Method::Get { query: () }, 200),
            ),
            (
                s.mock("POST", path)
                    .match_header("User-Agent", user_agent)
                    .create_async()
                    .await,
                client.http_client.request::<(), (), ()>(
                    address,
                    Method::Post {
                        query: (),
                        body: {},
                    },
                    200,
                ),
            ),
            (
                s.mock("DELETE", path)
                    .match_header("User-Agent", user_agent)
                    .create_async()
                    .await,
                client.http_client.request::<(), (), ()>(
                    address,
                    Method::Delete { query: () },
                    200,
                ),
            ),
            (
                s.mock("PUT", path)
                    .match_header("User-Agent", user_agent)
                    .create_async()
                    .await,
                client.http_client.request::<(), (), ()>(
                    address,
                    Method::Put {
                        query: (),
                        body: (),
                    },
                    200,
                ),
            ),
            (
                s.mock("PATCH", path)
                    .match_header("User-Agent", user_agent)
                    .create_async()
                    .await,
                client.http_client.request::<(), (), ()>(
                    address,
                    Method::Patch {
                        query: (),
                        body: (),
                    },
                    200,
                ),
            ),
        ];

        for (m, req) in assertions {
            let _ = req.await;

            m.assert_async().await;
        }
    }

    #[meilisearch_test]
    async fn test_get_tasks(client: Client) {
        let tasks = client.get_tasks().await.unwrap();
        assert_eq!(tasks.limit, 20);
    }

    #[meilisearch_test]
    async fn test_get_task_documents() {
        let mut s = mockito::Server::new_async().await;
        let base = s.url();

        let response_body = r#"{"id":1,"title":"Book 1"}
        {"id":2,"title":"Book 2"}"#;

        let _m = s
            .mock("GET", "/tasks/1/documents")
            .with_status(200)
            .with_header("content-type", "application/x-ndjson")
            .with_body(response_body)
            .create_async()
            .await;

        let client = Client::new(base, None::<String>).unwrap();

        let task_id = Box::new(1u32);

        let documents = client.get_task_documents(task_id).await.unwrap();
        assert_eq!(documents.len(), 2);
        assert_eq!(documents[0]["id"], 1);
        assert_eq!(documents[0]["title"], "Book 1");
        assert_eq!(documents[1]["id"], 2);
        assert_eq!(documents[1]["title"], "Book 2");
    }

    #[meilisearch_test]
    async fn test_get_task_documents_empty_response() {
        let mut s = mockito::Server::new_async().await;
        let base = s.url();

        let _m = s
            .mock("GET", "/tasks/1/documents")
            .with_status(200)
            .with_header("content-type", "application/x-ndjson")
            .with_body("")
            .create_async()
            .await;

        let client = Client::new(base, None::<String>).unwrap();

        let task_id = Box::new(1u32);

        let documents = client.get_task_documents(task_id).await.unwrap();

        assert!(documents.is_empty());
    }

    #[meilisearch_test]
    async fn test_rename_index_via_swap(client: Client, name: String) -> Result<(), Error> {
        let from = format!("{name}_from");
        let to = format!("{name}_to");

        client
            .create_index(&from, None)
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        let task = client
            .swap_indexes([&SwapIndexes {
                indexes: (from.clone(), to.clone()),
                rename: Some(true),
            }])
            .await?;
        task.wait_for_completion(&client, None, None).await?;

        let new_index = client.get_index(&to).await?;
        assert_eq!(new_index.uid, to);
        // Optional: old uid should no longer resolve
        assert!(client.get_raw_index(&from).await.is_err());

        new_index
            .delete()
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        Ok(())
    }

    #[meilisearch_test]
    async fn test_get_tasks_with_params(client: Client) {
        let query = TasksSearchQuery::new(&client);
        let tasks = client.get_tasks_with(&query).await.unwrap();

        assert_eq!(tasks.limit, 20);
    }

    #[meilisearch_test]
    async fn test_get_keys(client: Client) {
        let keys = client.get_keys().await.unwrap();

        assert!(keys.results.len() >= 2);
    }

    #[meilisearch_test]
    async fn test_delete_key(client: Client, name: String) {
        let mut key = KeyBuilder::new();
        key.with_name(&name);
        let key = client.create_key(key).await.unwrap();

        client.delete_key(&key).await.unwrap();
        let keys = KeysQuery::new()
            .with_limit(10000)
            .execute(&client)
            .await
            .unwrap();

        assert!(keys.results.iter().all(|k| k.key != key.key));
    }

    #[meilisearch_test]
    async fn test_error_delete_key(client: Client, name: String) {
        // ==> accessing a key that does not exist
        let error = client.delete_key("invalid_key").await.unwrap_err();
        insta::assert_snapshot!(error, @"Meilisearch invalid_request: api_key_not_found: API key `invalid_key` not found.. https://docs.meilisearch.com/errors#api_key_not_found");

        // ==> executing the action without enough right
        let mut key = KeyBuilder::new();

        key.with_name(&name);
        let key = client.create_key(key).await.unwrap();
        let master_key = client.api_key.clone();

        // create a new client with no right
        let client = Client::new(client.host, Some(key.key.clone())).unwrap();
        // with a wrong key
        let error = client.delete_key("invalid_key").await.unwrap_err();
        insta::assert_snapshot!(error, @"Meilisearch auth: invalid_api_key: The provided API key is invalid.. https://docs.meilisearch.com/errors#invalid_api_key");
        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: ErrorCode::InvalidApiKey,
                error_type: ErrorType::Auth,
                ..
            })
        ));
        // with a good key
        let error = client.delete_key(&key.key).await.unwrap_err();
        insta::assert_snapshot!(error, @"Meilisearch auth: invalid_api_key: The provided API key is invalid.. https://docs.meilisearch.com/errors#invalid_api_key");
        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: ErrorCode::InvalidApiKey,
                error_type: ErrorType::Auth,
                ..
            })
        ));

        // cleanup
        let client = Client::new(client.host, master_key).unwrap();
        client.delete_key(key).await.unwrap();
    }

    #[meilisearch_test]
    async fn test_create_key(client: Client, name: String) {
        let expires_at = OffsetDateTime::now_utc() + time::Duration::HOUR;
        let mut key = KeyBuilder::new();
        key.with_action(Action::DocumentsAdd)
            .with_name(&name)
            .with_expires_at(expires_at)
            .with_description("a description")
            .with_index("*");
        let key = client.create_key(key).await.unwrap();

        assert_eq!(key.actions, vec![Action::DocumentsAdd]);
        assert_eq!(&key.name, &Some(name));
        // We can't compare the two timestamps directly because of some nanoseconds imprecision with the floats
        assert_eq!(
            key.expires_at.unwrap().unix_timestamp(),
            expires_at.unix_timestamp()
        );
        assert_eq!(key.indexes, vec![S("*")]);

        client.delete_key(key).await.unwrap();
    }

    #[meilisearch_test]
    async fn test_error_create_key(client: Client, name: String) {
        // ==> Invalid index name
        /* TODO: uncomment once meilisearch fix this bug: https://github.com/meilisearch/meilisearch/issues/2158
        let mut key = KeyBuilder::new();
        key.with_index("invalid index # / \\name with spaces");
        let error = client.create_key(key).await.unwrap_err();

        assert!(matches!(
            error,
            Error::MeilisearchError {
                error_code: ErrorCode::InvalidApiKeyIndexes,
                error_type: ErrorType::InvalidRequest,
                ..
            }
        ));
        */
        // ==> executing the action without enough right
        let mut no_right_key = KeyBuilder::new();
        no_right_key.with_name(format!("{name}_1"));
        let no_right_key = client.create_key(no_right_key).await.unwrap();

        // backup the master key for cleanup at the end of the test
        let master_client = client.clone();
        let client = Client::new(&master_client.host, Some(no_right_key.key.clone())).unwrap();

        let mut key = KeyBuilder::new();
        key.with_name(format!("{name}_2"));
        let error = client.create_key(key).await.unwrap_err();

        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: ErrorCode::InvalidApiKey,
                error_type: ErrorType::Auth,
                ..
            })
        ));

        // cleanup
        master_client
            .delete_key(client.api_key.unwrap())
            .await
            .unwrap();
    }

    #[meilisearch_test]
    async fn test_update_key(client: Client, description: String) {
        let mut key = KeyBuilder::new();
        key.with_name("test_update_key");
        let mut key = client.create_key(key).await.unwrap();

        let name = S("new name");
        key.with_description(&description);
        key.with_name(&name);

        let key = key.update(&client).await.unwrap();

        assert_eq!(key.description, Some(description));
        assert_eq!(key.name, Some(name));

        client.delete_key(key).await.unwrap();
    }

    #[meilisearch_test]
    async fn test_get_index(client: Client, index_uid: String) -> Result<(), Error> {
        let task = client.create_index(&index_uid, None).await?;
        let index = client
            .wait_for_task(task, None, None)
            .await?
            .try_make_index(&client)
            .unwrap();

        assert_eq!(index.uid, index_uid);
        index
            .delete()
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_error_create_index(client: Client, index: Index) -> Result<(), Error> {
        let error = client
            .create_index("Wrong index name", None)
            .await
            .unwrap_err();

        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: ErrorCode::InvalidIndexUid,
                error_type: ErrorType::InvalidRequest,
                ..
            })
        ));

        // we try to create an index with the same uid of an already existing index
        let error = client
            .create_index(&*index.uid, None)
            .await?
            .wait_for_completion(&client, None, None)
            .await?
            .unwrap_failure();

        assert!(matches!(
            error,
            MeilisearchError {
                error_code: ErrorCode::IndexAlreadyExists,
                error_type: ErrorType::InvalidRequest,
                ..
            }
        ));
        Ok(())
    }

    #[meilisearch_test]
    async fn test_list_all_indexes(client: Client) {
        let all_indexes = client.list_all_indexes().await.unwrap();

        assert_eq!(all_indexes.limit, 20);
        assert_eq!(all_indexes.offset, 0);
    }

    #[meilisearch_test]
    async fn test_list_all_indexes_with_params(client: Client) {
        let mut query = IndexesQuery::new(&client);
        query.with_limit(1);
        let all_indexes = client.list_all_indexes_with(&query).await.unwrap();

        assert_eq!(all_indexes.limit, 1);
        assert_eq!(all_indexes.offset, 0);
    }

    #[meilisearch_test]
    async fn test_list_all_indexes_raw(client: Client) {
        let all_indexes_raw = client.list_all_indexes_raw().await.unwrap();

        assert_eq!(all_indexes_raw["limit"], json!(20));
        assert_eq!(all_indexes_raw["offset"], json!(0));
    }

    #[meilisearch_test]
    async fn test_list_all_indexes_raw_with_params(client: Client) {
        let mut query = IndexesQuery::new(&client);
        query.with_limit(1);
        let all_indexes_raw = client.list_all_indexes_raw_with(&query).await.unwrap();

        assert_eq!(all_indexes_raw["limit"], json!(1));
        assert_eq!(all_indexes_raw["offset"], json!(0));
    }

    #[meilisearch_test]
    async fn test_get_primary_key_is_none(mut index: Index) {
        let primary_key = index.get_primary_key().await;

        assert!(primary_key.is_ok());
        assert!(primary_key.unwrap().is_none());
    }

    #[meilisearch_test]
    async fn test_get_primary_key(client: Client, index_uid: String) -> Result<(), Error> {
        let mut index = client
            .create_index(index_uid, Some("primary_key"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?
            .try_make_index(&client)
            .unwrap();

        let primary_key = index.get_primary_key().await;
        assert!(primary_key.is_ok());
        assert_eq!(primary_key?.unwrap(), "primary_key");

        index
            .delete()
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        Ok(())
    }
}
