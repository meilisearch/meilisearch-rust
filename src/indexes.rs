use crate::{
    client::Client,
    documents::{DocumentDeletionQuery, DocumentQuery, DocumentsQuery, DocumentsResults},
    errors::{
        Error, ErrorCode, ErrorType, MeilisearchCommunicationError, MeilisearchError,
        MEILISEARCH_VERSION_HINT,
    },
    request::*,
    search::*,
    similar::*,
    task_info::TaskInfo,
    tasks::*,
    DefaultHttpClient,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{collections::HashMap, fmt::Display, time::Duration};
use time::OffsetDateTime;

/// A Meilisearch [index](https://www.meilisearch.com/docs/learn/core_concepts/indexes).
///
/// # Example
///
/// You can create an index remotely and, if that succeed, make an `Index` out of it.
/// See the [`Client::create_index`] method.
/// ```
/// # use meilisearch_sdk::{client::*, indexes::*};
/// #
/// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
/// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
/// #
/// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
/// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
///
/// // get the index called movies or create it if it does not exist
/// let movies = client
///     .create_index("index", None)
///     .await
///     .unwrap()
///     // We wait for the task to execute until completion
///     .wait_for_completion(&client, None, None)
///     .await
///     .unwrap()
///     // Once the task finished, we try to create an `Index` out of it
///     .try_make_index(&client)
///     .unwrap();
///
/// assert_eq!(movies.as_ref(), "index");
/// # movies.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
/// # });
/// ```
///
/// Or, if you know the index already exist remotely you can create an [Index] with its builder.
/// ```
/// # use meilisearch_sdk::{client::*, indexes::*};
/// #
/// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
/// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
/// #
/// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
/// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
///
/// // Meilisearch would be able to create the index if it does not exist during:
/// // - the documents addition (add and update routes)
/// // - the settings update
/// let movies = Index::new("movies", client);
///
/// assert_eq!(movies.uid, "movies");
/// # });
/// ```
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Index<Http: HttpClient = DefaultHttpClient> {
    #[serde(skip_serializing)]
    pub client: Client<Http>,
    pub uid: String,
    #[serde(with = "time::serde::rfc3339::option")]
    pub updated_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub created_at: Option<OffsetDateTime>,
    pub primary_key: Option<String>,
}

fn is_valid_document_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 511
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_index_not_found(error: &Error) -> bool {
    matches!(error, Error::Meilisearch(error) if error.error_code == ErrorCode::IndexNotFound)
}

fn infer_primary_key(documents: &[serde_json::Value]) -> Option<String> {
    let first = documents.first().and_then(serde_json::Value::as_object)?;
    let mut candidates = first
        .keys()
        .filter(|key| key.to_lowercase().ends_with("id"));
    let candidate = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    Some(candidate.clone())
}

fn check_document_ids(
    documents: &[serde_json::Value],
    primary_key: Option<&str>,
) -> Result<(), Error> {
    let Some(primary_key) = primary_key else {
        return Ok(());
    };
    for document in documents {
        let Some(id) = document
            .get(primary_key)
            .and_then(serde_json::Value::as_str)
        else {
            continue;
        };
        if !is_valid_document_id(id) {
            return Err(Error::Meilisearch(MeilisearchError {
                error_message: format!(
                    "Document identifier `\"{id}\"` is invalid. A document identifier can be of type integer or string, only composed of alphanumeric characters (a-z A-Z 0-9), hyphens (-) and underscores (_), and can not be more than 511 bytes."
                ),
                error_code: ErrorCode::InvalidDocumentId,
                error_type: ErrorType::InvalidRequest,
                error_link: "https://docs.meilisearch.com/errors#invalid_document_id"
                    .to_string(),
            }));
        }
    }
    Ok(())
}

impl<Http: HttpClient> Index<Http> {
    pub fn new(uid: impl Into<String>, client: Client<Http>) -> Index<Http> {
        Index {
            uid: uid.into(),
            client,
            primary_key: None,
            created_at: None,
            updated_at: None,
        }
    }
    /// Internal Function to create an [Index] from `serde_json::Value` and [Client].
    pub(crate) fn from_value(
        raw_index: serde_json::Value,
        client: Client<Http>,
    ) -> Result<Index<Http>, Error> {
        #[derive(Deserialize, Debug)]
        #[allow(non_snake_case)]
        struct IndexFromSerde {
            uid: String,
            #[serde(with = "time::serde::rfc3339::option")]
            updatedAt: Option<OffsetDateTime>,
            #[serde(with = "time::serde::rfc3339::option")]
            createdAt: Option<OffsetDateTime>,
            primaryKey: Option<String>,
        }

        let i: IndexFromSerde = serde_json::from_value(raw_index).map_err(Error::ParseError)?;

        Ok(Index {
            uid: i.uid,
            client,
            created_at: i.createdAt,
            updated_at: i.updatedAt,
            primary_key: i.primaryKey,
        })
    }

    /// Update an [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, task_info::*, tasks::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let mut index = client
    /// #   .create_index("index_update", None)
    /// #   .await
    /// #   .unwrap()
    /// #   .wait_for_completion(&client, None, None)
    /// #   .await
    /// #   .unwrap()
    /// # // Once the task finished, we try to create an `Index` out of it
    /// #   .try_make_index(&client)
    /// #   .unwrap();
    /// #
    /// index.primary_key = Some("special_id".to_string());
    /// let task = index.update()
    ///     .await
    ///     .unwrap()
    ///     .wait_for_completion(&client, None, None)
    ///     .await
    ///     .unwrap();
    ///
    /// let index = client.get_index("index_update").await.unwrap();
    ///
    /// assert_eq!(index.primary_key, Some("special_id".to_string()));
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn update(&self) -> Result<TaskInfo, Error> {
        let mut index_update = IndexUpdater::new(self, &self.client);

        if let Some(ref primary_key) = self.primary_key {
            index_update.with_primary_key(primary_key);
        }

        index_update.execute().await
    }

    /// Delete the index.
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
    /// # let index = client.create_index("delete", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap().try_make_index(&client).unwrap();
    ///
    /// // get the index named "movies" and delete it
    /// let index = client.index("delete");
    /// let task = index.delete().await.unwrap();
    ///
    /// client.wait_for_task(task, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn delete(self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!("{}/indexes/{}", self.client.host, self.uid),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Search for documents matching a specific query in the index.
    ///
    /// See also [`Index::search`].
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
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movies = client.index("execute_query");
    ///
    /// // add some documents
    /// # movies.add_or_replace(&[Movie{name:String::from("Interstellar"), description:String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.")},Movie{name:String::from("Unknown"), description:String::from("Unknown")}], Some("name")).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    ///
    /// let query = SearchQuery::new(&movies).with_query("Interstellar").with_limit(5).build();
    /// let results = movies.execute_query::<Movie>(&query).await.unwrap();
    ///
    /// assert!(results.hits.len() > 0);
    /// # movies.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn execute_query<T: 'static + DeserializeOwned + Send + Sync>(
        &self,
        body: &SearchQuery<'_, Http>,
    ) -> Result<SearchResults<T>, Error> {
        self.client
            .http_client
            .request::<(), &SearchQuery<Http>, SearchResults<T>>(
                &format!("{}/indexes/{}/search", self.client.host, self.uid),
                Method::Post { body, query: () },
                200,
            )
            .await
    }

    /// Search for documents matching a specific query in the index.
    ///
    /// See also [`Index::execute_query`].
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
    /// let results = movies.search()
    ///     .with_query("Interstellar")
    ///     .with_limit(5)
    ///     .execute::<Movie>()
    ///     .await
    ///     .unwrap();
    ///
    /// assert!(results.hits.len() > 0);
    /// # movies.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    #[must_use]
    pub fn search(&self) -> SearchQuery<'_, Http> {
        SearchQuery::new(self)
    }

    /// Returns the facet stats matching a specific query in the index.
    ///
    /// See also [`Index::facet_search`].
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
    ///     genre: String,
    /// }
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movies = client.index("execute_query2");
    ///
    /// // add some documents
    /// # movies.add_or_replace(&[Movie{name:String::from("Interstellar"), genre:String::from("scifi")},Movie{name:String::from("Inception"), genre:String::from("drama")}], Some("name")).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # movies.set_filterable_attributes(["genre"]).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    ///
    /// let query = FacetSearchQuery::new(&movies, "genre").with_facet_query("scifi").build();
    /// let res = movies.execute_facet_query(&query).await.unwrap();
    ///
    /// assert!(res.facet_hits.len() > 0);
    /// # movies.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn execute_facet_query(
        &self,
        body: &FacetSearchQuery<'_, Http>,
    ) -> Result<FacetSearchResponse, Error> {
        self.client
            .http_client
            .request::<(), &FacetSearchQuery<Http>, FacetSearchResponse>(
                &format!("{}/indexes/{}/facet-search", self.client.host, self.uid),
                Method::Post { body, query: () },
                200,
            )
            .await
    }

    pub fn facet_search<'a>(&'a self, facet_name: &'a str) -> FacetSearchQuery<'a, Http> {
        FacetSearchQuery::new(self, facet_name)
    }

    /// Get one document using its unique id.
    ///
    /// Serde is needed. Add `serde = {version="1.0", features=["derive"]}` in the dependencies section of your Cargo.toml.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// #[derive(Serialize, Deserialize, Debug, PartialEq)]
    /// struct Movie {
    ///     name: String,
    ///     description: String
    /// }
    ///
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movies = client.index("get_document");
    /// # movies.add_or_replace(&[Movie{name:String::from("Interstellar"), description:String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.")}], Some("name")).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    ///
    /// // retrieve a document (you have to put the document in the index before)
    /// let interstellar = movies.get_document::<Movie>("Interstellar").await.unwrap();
    ///
    /// assert_eq!(interstellar, Movie {
    ///     name: String::from("Interstellar"),
    ///     description: String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage."),
    /// });
    /// # movies.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_document<T: 'static + DeserializeOwned + Send + Sync>(
        &self,
        document_id: &str,
    ) -> Result<T, Error> {
        let url = format!(
            "{}/indexes/{}/documents/{}",
            self.client.host, self.uid, document_id
        );
        self.client
            .http_client
            .request::<(), (), T>(&url, Method::Get { query: () }, 200)
            .await
    }

    /// Get one document with parameters.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, documents::*};
    /// # use serde::{Deserialize, Serialize};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// #[derive(Debug, Serialize, Deserialize, PartialEq)]
    /// struct MyObject {
    ///     id: String,
    ///     kind: String,
    /// }
    ///
    /// #[derive(Debug, Serialize, Deserialize, PartialEq)]
    /// struct MyObjectReduced {
    ///     id: String,
    /// }
    /// # let index = client.index("document_query_execute");
    /// # index.add_or_replace(&[MyObject{id:"1".to_string(), kind:String::from("a kind")},MyObject{id:"2".to_string(), kind:String::from("some kind")}], None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    ///
    /// let mut document_query = DocumentQuery::new(&index);
    /// document_query.with_fields(["id"]);
    ///
    /// let document = index.get_document_with::<MyObjectReduced>("1", &document_query).await.unwrap();
    ///
    /// assert_eq!(
    ///     document,
    ///     MyObjectReduced { id: "1".to_string() }
    /// );
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    pub async fn get_document_with<T: 'static + DeserializeOwned + Send + Sync>(
        &self,
        document_id: &str,
        document_query: &DocumentQuery<'_, Http>,
    ) -> Result<T, Error> {
        let url = format!(
            "{}/indexes/{}/documents/{}",
            self.client.host, self.uid, document_id
        );
        self.client
            .http_client
            .request::<&DocumentQuery<Http>, (), T>(
                &url,
                Method::Get {
                    query: document_query,
                },
                200,
            )
            .await
    }

    /// Get documents by batch.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// #[derive(Serialize, Deserialize, PartialEq, Debug)]
    /// struct Movie {
    ///     name: String,
    ///     description: String,
    /// }
    ///
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movie_index = client.index("get_documents");
    /// # movie_index.add_or_replace(&[Movie{name:String::from("Interstellar"), description:String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.")}], Some("name")).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    ///
    /// // retrieve movies (you have to put some movies in the index before)
    /// let movies = movie_index.get_documents::<Movie>().await.unwrap();
    ///
    /// assert!(movies.results.len() > 0);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_documents<T: DeserializeOwned + 'static + Send + Sync>(
        &self,
    ) -> Result<DocumentsResults<T>, Error> {
        let url = format!("{}/indexes/{}/documents", self.client.host, self.uid);
        self.client
            .http_client
            .request::<(), (), DocumentsResults<T>>(&url, Method::Get { query: () }, 200)
            .await
    }

    /// Get documents by batch with parameters.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*, documents::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// #[derive(Serialize, Deserialize, PartialEq, Debug)]
    /// struct Movie {
    ///     name: String,
    ///     description: String,
    /// }
    ///
    /// #[derive(Deserialize, Debug, PartialEq)]
    /// struct ReturnedMovie {
    ///     name: String,
    /// }
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    ///
    /// let movie_index = client.index("get_documents_with");
    /// # movie_index.add_or_replace(&[Movie{name:String::from("Interstellar"), description:String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.")}], Some("name")).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    ///
    /// let mut query = DocumentsQuery::new(&movie_index);
    /// query.with_limit(1);
    /// query.with_fields(["name"]);
    /// // retrieve movies (you have to put some movies in the index before)
    /// let movies = movie_index.get_documents_with::<ReturnedMovie>(&query).await.unwrap();
    ///
    /// assert_eq!(movies.results.len(), 1);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_documents_with<T: DeserializeOwned + 'static + Send + Sync>(
        &self,
        documents_query: &DocumentsQuery<'_, Http>,
    ) -> Result<DocumentsResults<T>, Error> {
        if documents_query.filter.is_some() || documents_query.ids.is_some() {
            let url = format!("{}/indexes/{}/documents/fetch", self.client.host, self.uid);
            return self
                .client
                .http_client
                .request::<(), &DocumentsQuery<Http>, DocumentsResults<T>>(
                    &url,
                    Method::Post {
                        body: documents_query,
                        query: (),
                    },
                    200,
                )
                .await
                .map_err(|err| match err {
                    Error::MeilisearchCommunication(error) => {
                        Error::MeilisearchCommunication(MeilisearchCommunicationError {
                            status_code: error.status_code,
                            url: error.url,
                            message: Some(format!("{MEILISEARCH_VERSION_HINT}.")),
                        })
                    }
                    Error::Meilisearch(error) => Error::Meilisearch(MeilisearchError {
                        error_code: error.error_code,
                        error_link: error.error_link,
                        error_type: error.error_type,
                        error_message: format!(
                            "{}\n{}.",
                            error.error_message, MEILISEARCH_VERSION_HINT
                        ),
                    }),
                    _ => err,
                });
        }

        let url = format!("{}/indexes/{}/documents", self.client.host, self.uid);
        self.client
            .http_client
            .request::<&DocumentsQuery<Http>, (), DocumentsResults<T>>(
                &url,
                Method::Get {
                    query: documents_query,
                },
                200,
            )
            .await
    }

    async fn fetch_server_primary_key(&self) -> Result<Option<String>, Error> {
        let raw_index = self.client.get_raw_index(&self.uid).await?;
        Ok(raw_index
            .get("primaryKey")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string))
    }

    async fn resolve_document_id_key(
        &self,
        documents: &[serde_json::Value],
        primary_key: Option<&str>,
    ) -> Result<Option<String>, Error> {
        let server_key = match self.fetch_server_primary_key().await {
            Ok(server_key) => server_key,
            Err(error) if is_index_not_found(&error) => None,
            Err(_) => return Ok(None),
        };
        if let (Some(server_key), Some(primary_key)) = (&server_key, primary_key) {
            if server_key != primary_key {
                return Ok(None);
            }
        }
        Ok(server_key
            .or_else(|| primary_key.map(str::to_string))
            .or_else(|| infer_primary_key(documents)))
    }

    async fn prepare_document_payloads<T: Serialize>(
        &self,
        documents: &[T],
        primary_key: Option<&str>,
        window_size: usize,
    ) -> Result<Vec<Vec<u8>>, Error> {
        let window_size = window_size.max(1);
        let mut resolved_key: Option<Option<String>> = None;
        let mut payloads = Vec::new();
        for window in documents.chunks(window_size) {
            let bytes = serde_json::to_vec(window)?;
            let window_documents: Vec<serde_json::Value> = serde_json::from_slice(&bytes)?;
            let key = match &resolved_key {
                Some(key) => key.clone(),
                None => {
                    let key = self
                        .resolve_document_id_key(&window_documents, primary_key)
                        .await?;
                    resolved_key = Some(key.clone());
                    key
                }
            };
            check_document_ids(&window_documents, key.as_deref())?;
            payloads.push(bytes);
        }
        if payloads.is_empty() {
            payloads.push(b"[]".to_vec());
        }
        Ok(payloads)
    }

    /// Add a list of documents or replace them if they already exist.
    ///
    /// If you send an already existing document (same id) the **whole existing document** will be overwritten by the new document.
    /// Fields previously in the document not present in the new document are removed.
    ///
    /// For a partial update of the document see [`Index::add_or_update`].
    ///
    /// You can use the alias [`Index::add_documents`] if you prefer.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// # use std::thread::sleep;
    /// # use std::time::Duration;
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
    /// let movie_index = client.index("add_or_replace");
    ///
    /// let task = movie_index.add_or_replace(&[
    ///     Movie{
    ///         name: String::from("Interstellar"),
    ///         description: String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.")
    ///     },
    ///     Movie{
    ///         // note that the id field can only take alphanumerics characters (and '-' and '/')
    ///         name: String::from("MrsDoubtfire"),
    ///         description: String::from("Loving but irresponsible dad Daniel Hillard, estranged from his exasperated spouse, is crushed by a court order allowing only weekly visits with his kids. When Daniel learns his ex needs a housekeeper, he gets the job -- disguised as an English nanny. Soon he becomes not only his children's best pal but the kind of parent he should have been from the start.")
    ///     },
    ///     Movie{
    ///         name: String::from("Apollo13"),
    ///         description: String::from("The true story of technical troubles that scuttle the Apollo 13 lunar mission in 1971, risking the lives of astronaut Jim Lovell and his crew, with the failed journey turning into a thrilling saga of heroism. Drifting more than 200,000 miles from Earth, the astronauts work furiously with the ground crew to avert tragedy.")
    ///     },
    /// ], Some("name")).await.unwrap();
    /// // Meilisearch may take some time to execute the request so we are going to wait till it's completed
    /// client.wait_for_task(task, None, None).await.unwrap();
    ///
    /// let movies = movie_index.get_documents::<Movie>().await.unwrap();
    /// assert!(movies.results.len() >= 3);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn add_or_replace<T: Serialize + Send + Sync>(
        &self,
        documents: &[T],
        primary_key: Option<&str>,
    ) -> Result<TaskInfo, Error> {
        let payload = self
            .prepare_document_payloads(documents, primary_key, documents.len().max(1))
            .await?
            .into_iter()
            .next()
            .unwrap_or_else(|| b"[]".to_vec());
        self.submit_add_or_replace_payload(payload, primary_key)
            .await
    }

    async fn submit_add_or_replace_payload(
        &self,
        payload: Vec<u8>,
        primary_key: Option<&str>,
    ) -> Result<TaskInfo, Error> {
        use futures_util::io::Cursor;
        let url = if let Some(primary_key) = primary_key {
            format!(
                "{}/indexes/{}/documents?primaryKey={}",
                self.client.host, self.uid, primary_key
            )
        } else {
            format!("{}/indexes/{}/documents", self.client.host, self.uid)
        };
        self.client
            .http_client
            .stream_request::<(), Cursor<Vec<u8>>, TaskInfo>(
                &url,
                Method::Post {
                    query: (),
                    body: Cursor::new(payload),
                },
                "application/json",
                202,
            )
            .await
    }

    /// Add a raw and unchecked payload to meilisearch.
    ///
    /// This can be useful if your application is only forwarding data from other sources.
    ///
    /// If you send an already existing document (same id) the **whole existing document** will be overwritten by the new document.
    /// Fields previously in the document not present in the new document are removed.
    ///
    /// For a partial update of the document see [`Index::add_or_update_unchecked_payload`].
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// # use std::thread::sleep;
    /// # use std::time::Duration;
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movie_index = client.index("add_or_replace_unchecked_payload");
    ///
    /// let task = movie_index.add_or_replace_unchecked_payload(
    ///     r#"{ "id": 1, "body": "doggo" }
    ///     { "id": 2, "body": "catto" }"#.as_bytes(),
    ///     "application/x-ndjson",
    ///     Some("id"),
    ///   ).await.unwrap();
    /// // Meilisearch may take some time to execute the request so we are going to wait till it's completed
    /// client.wait_for_task(task, None, None).await.unwrap();
    ///
    /// let movies = movie_index.get_documents::<serde_json::Value>().await.unwrap();
    /// assert_eq!(movies.results.len(), 2);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn add_or_replace_unchecked_payload<
        T: futures_io::AsyncRead + Send + Sync + 'static,
    >(
        &self,
        payload: T,
        content_type: &str,
        primary_key: Option<&str>,
    ) -> Result<TaskInfo, Error> {
        let url = if let Some(primary_key) = primary_key {
            format!(
                "{}/indexes/{}/documents?primaryKey={}",
                self.client.host, self.uid, primary_key
            )
        } else {
            format!("{}/indexes/{}/documents", self.client.host, self.uid)
        };
        self.client
            .http_client
            .stream_request::<(), T, TaskInfo>(
                &url,
                Method::Post {
                    query: (),
                    body: payload,
                },
                content_type,
                202,
            )
            .await
    }

    /// Alias for [`Index::add_or_replace`].
    pub async fn add_documents<T: Serialize + Send + Sync>(
        &self,
        documents: &[T],
        primary_key: Option<&str>,
    ) -> Result<TaskInfo, Error> {
        self.add_or_replace(documents, primary_key).await
    }

    /// Add a raw ndjson payload and update them if they already exist.
    ///
    /// It configures the correct content type for ndjson data.
    ///
    /// If you send an already existing document (same id) the old document will be only partially updated according to the fields of the new document.
    /// Thus, any fields not present in the new document are kept and remained unchanged.
    ///
    /// To completely overwrite a document, check out the [`Index::add_documents_ndjson`] documents method.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// # use std::thread::sleep;
    /// # use std::time::Duration;
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movie_index = client.index("update_documents_ndjson");
    ///
    /// let task = movie_index.update_documents_ndjson(
    ///     r#"{ "id": 1, "body": "doggo" }
    ///     { "id": 2, "body": "catto" }"#.as_bytes(),
    ///     Some("id"),
    ///   ).await.unwrap();
    /// // Meilisearch may take some time to execute the request so we are going to wait till it's completed
    /// client.wait_for_task(task, None, None).await.unwrap();
    ///
    /// let movies = movie_index.get_documents::<serde_json::Value>().await.unwrap();
    /// assert_eq!(movies.results.len(), 2);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn update_documents_ndjson<T: futures_io::AsyncRead + Send + Sync + 'static>(
        &self,
        payload: T,
        primary_key: Option<&str>,
    ) -> Result<TaskInfo, Error> {
        self.add_or_update_unchecked_payload(payload, "application/x-ndjson", primary_key)
            .await
    }

    /// Add a raw ndjson payload to meilisearch.
    ///
    /// It configures the correct content type for ndjson data.
    ///
    /// If you send an already existing document (same id) the **whole existing document** will be overwritten by the new document.
    /// Fields previously in the document not present in the new document are removed.
    ///
    /// For a partial update of the document see [`Index::update_documents_ndjson`].
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// # use std::thread::sleep;
    /// # use std::time::Duration;
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movie_index = client.index("add_documents_ndjson");
    ///
    /// let task = movie_index.add_documents_ndjson(
    ///     r#"{ "id": 1, "body": "doggo" }
    ///     { "id": 2, "body": "catto" }"#.as_bytes(),
    ///     Some("id"),
    ///   ).await.unwrap();
    /// // Meilisearch may take some time to execute the request so we are going to wait till it's completed
    /// client.wait_for_task(task, None, None).await.unwrap();
    ///
    /// let movies = movie_index.get_documents::<serde_json::Value>().await.unwrap();
    /// assert_eq!(movies.results.len(), 2);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn add_documents_ndjson<T: futures_io::AsyncRead + Send + Sync + 'static>(
        &self,
        payload: T,
        primary_key: Option<&str>,
    ) -> Result<TaskInfo, Error> {
        self.add_or_replace_unchecked_payload(payload, "application/x-ndjson", primary_key)
            .await
    }

    /// Add a raw csv payload and update them if they already exist.
    ///
    /// It configures the correct content type for csv data.
    ///
    /// If you send an already existing document (same id) the old document will be only partially updated according to the fields of the new document.
    /// Thus, any fields not present in the new document are kept and remained unchanged.
    ///
    /// To completely overwrite a document, check out the [`Index::add_documents_csv`] documents method.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// # use std::thread::sleep;
    /// # use std::time::Duration;
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movie_index = client.index("update_documents_csv");
    ///
    /// let task = movie_index.update_documents_csv(
    ///     "id,body\n1,\"doggo\"\n2,\"catto\"".as_bytes(),
    ///     Some("id"),
    ///   ).await.unwrap();
    /// // Meilisearch may take some time to execute the request so we are going to wait till it's completed
    /// client.wait_for_task(task, None, None).await.unwrap();
    ///
    /// let movies = movie_index.get_documents::<serde_json::Value>().await.unwrap();
    /// assert_eq!(movies.results.len(), 2);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn update_documents_csv<T: futures_io::AsyncRead + Send + Sync + 'static>(
        &self,
        payload: T,
        primary_key: Option<&str>,
    ) -> Result<TaskInfo, Error> {
        self.add_or_update_unchecked_payload(payload, "text/csv", primary_key)
            .await
    }

    /// Add a raw csv payload to meilisearch.
    ///
    /// It configures the correct content type for csv data.
    ///
    /// If you send an already existing document (same id) the **whole existing document** will be overwritten by the new document.
    /// Fields previously in the document not present in the new document are removed.
    ///
    /// For a partial update of the document see [`Index::update_documents_csv`].
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// # use std::thread::sleep;
    /// # use std::time::Duration;
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movie_index = client.index("add_documents_csv");
    ///
    /// let task = movie_index.add_documents_csv(
    ///     "id,body\n1,\"doggo\"\n2,\"catto\"".as_bytes(),
    ///     Some("id"),
    ///   ).await.unwrap();
    /// // Meilisearch may take some time to execute the request so we are going to wait till it's completed
    /// client.wait_for_task(task, None, None).await.unwrap();
    ///
    /// let movies = movie_index.get_documents::<serde_json::Value>().await.unwrap();
    /// assert_eq!(movies.results.len(), 2);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn add_documents_csv<T: futures_io::AsyncRead + Send + Sync + 'static>(
        &self,
        payload: T,
        primary_key: Option<&str>,
    ) -> Result<TaskInfo, Error> {
        self.add_or_replace_unchecked_payload(payload, "text/csv", primary_key)
            .await
    }

    /// Add a list of documents and update them if they already exist.
    ///
    /// If you send an already existing document (same id) the old document will be only partially updated according to the fields of the new document.
    /// Thus, any fields not present in the new document are kept and remained unchanged.
    ///
    /// To completely overwrite a document, check out the [`Index::add_or_replace`] documents method.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::client::*;
    /// # use std::thread::sleep;
    /// # use std::time::Duration;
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
    /// let movie_index = client.index("add_or_update");
    ///
    /// let task = movie_index.add_or_update(&[
    ///     Movie {
    ///         name: String::from("Interstellar"),
    ///         description: String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.")
    ///     },
    ///     Movie {
    ///         // note that the id field can only take alphanumerics characters (and '-' and '/')
    ///         name: String::from("MrsDoubtfire"),
    ///         description: String::from("Loving but irresponsible dad Daniel Hillard, estranged from his exasperated spouse, is crushed by a court order allowing only weekly visits with his kids. When Daniel learns his ex needs a housekeeper, he gets the job -- disguised as an English nanny. Soon he becomes not only his children's best pal but the kind of parent he should have been from the start.")
    ///     },
    ///     Movie {
    ///         name: String::from("Apollo13"),
    ///         description: String::from("The true story of technical troubles that scuttle the Apollo 13 lunar mission in 1971, risking the lives of astronaut Jim Lovell and his crew, with the failed journey turning into a thrilling saga of heroism. Drifting more than 200,000 miles from Earth, the astronauts work furiously with the ground crew to avert tragedy.")
    ///     },
    /// ], Some("name")).await.unwrap();
    ///
    /// // Meilisearch may take some time to execute the request so we are going to wait till it's completed
    /// client.wait_for_task(task, None, None).await.unwrap();
    ///
    /// let movies = movie_index.get_documents::<Movie>().await.unwrap();
    /// assert!(movies.results.len() >= 3);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn add_or_update<T: Serialize + Send + Sync>(
        &self,
        documents: &[T],
        primary_key: Option<&str>,
    ) -> Result<TaskInfo, Error> {
        let payload = self
            .prepare_document_payloads(documents, primary_key, documents.len().max(1))
            .await?
            .into_iter()
            .next()
            .unwrap_or_else(|| b"[]".to_vec());
        self.submit_add_or_update_payload(payload, primary_key)
            .await
    }

    async fn submit_add_or_update_payload(
        &self,
        payload: Vec<u8>,
        primary_key: Option<&str>,
    ) -> Result<TaskInfo, Error> {
        use futures_util::io::Cursor;
        let url = if let Some(primary_key) = primary_key {
            format!(
                "{}/indexes/{}/documents?primaryKey={}",
                self.client.host, self.uid, primary_key
            )
        } else {
            format!("{}/indexes/{}/documents", self.client.host, self.uid)
        };
        self.client
            .http_client
            .stream_request::<(), Cursor<Vec<u8>>, TaskInfo>(
                &url,
                Method::Put {
                    query: (),
                    body: Cursor::new(payload),
                },
                "application/json",
                202,
            )
            .await
    }

    /// Add a raw and unchecked payload to meilisearch.
    ///
    /// This can be useful if your application is only forwarding data from other sources.
    ///
    /// If you send an already existing document (same id) the old document will be only partially updated according to the fields of the new document.
    /// Thus, any fields not present in the new document are kept and remained unchanged.
    ///
    /// To completely overwrite a document, check out the [`Index::add_or_replace_unchecked_payload`] documents method.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// # use std::thread::sleep;
    /// # use std::time::Duration;
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movie_index = client.index("add_or_replace_unchecked_payload");
    ///
    /// let task = movie_index.add_or_update_unchecked_payload(
    ///     r#"{ "id": 1, "body": "doggo" }
    ///     { "id": 2, "body": "catto" }"#.as_bytes(),
    ///     "application/x-ndjson",
    ///     Some("id"),
    /// ).await.unwrap();
    /// // Meilisearch may take some time to execute the request so we are going to wait till it's completed
    /// client.wait_for_task(task, None, None).await.unwrap();
    ///
    /// let movies = movie_index.get_documents::<serde_json::Value>().await.unwrap();
    ///
    /// assert_eq!(movies.results.len(), 2);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn add_or_update_unchecked_payload<
        T: futures_io::AsyncRead + Send + Sync + 'static,
    >(
        &self,
        payload: T,
        content_type: &str,
        primary_key: Option<&str>,
    ) -> Result<TaskInfo, Error> {
        let url = if let Some(primary_key) = primary_key {
            format!(
                "{}/indexes/{}/documents?primaryKey={}",
                self.client.host, self.uid, primary_key
            )
        } else {
            format!("{}/indexes/{}/documents", self.client.host, self.uid)
        };
        self.client
            .http_client
            .stream_request::<(), T, TaskInfo>(
                &url,
                Method::Put {
                    query: (),
                    body: payload,
                },
                content_type,
                202,
            )
            .await
    }

    /// Delete all documents in the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # #[derive(Serialize, Deserialize, Debug)]
    /// # struct Movie {
    /// #    name: String,
    /// #    description: String,
    /// # }
    /// #
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// #
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movie_index = client.index("delete_all_documents");
    /// #
    /// # movie_index.add_or_replace(&[Movie{name:String::from("Interstellar"), description:String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.")}], Some("name")).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// #
    /// movie_index.delete_all_documents()
    ///     .await
    ///     .unwrap()
    ///     .wait_for_completion(&client, None, None)
    ///     .await
    ///     .unwrap();
    /// let movies = movie_index.get_documents::<Movie>().await.unwrap();
    /// assert_eq!(movies.results.len(), 0);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn delete_all_documents(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!("{}/indexes/{}/documents", self.client.host, self.uid),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Delete one document based on its unique id.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::client::*;
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # #[derive(Serialize, Deserialize, Debug)]
    /// # struct Movie {
    /// #    name: String,
    /// #    description: String,
    /// # }
    /// #
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// #
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let mut movies = client.index("delete_document");
    /// # movies.add_or_replace(&[Movie{name:String::from("Interstellar"), description:String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.")}], Some("name")).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// // add a document with id = Interstellar
    /// movies.delete_document("Interstellar")
    ///     .await
    ///     .unwrap()
    ///     .wait_for_completion(&client, None, None)
    ///     .await
    ///     .unwrap();
    /// # movies.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn delete_document<T: Display>(&self, uid: T) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/documents/{}",
                    self.client.host, self.uid, uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Delete a selection of documents based on array of document id's.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::client::*;
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # #[derive(Serialize, Deserialize, Debug)]
    /// # struct Movie {
    /// #    name: String,
    /// #    description: String,
    /// # }
    /// #
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// #
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movies = client.index("delete_documents");
    /// #
    /// # // add some documents
    /// # movies.add_or_replace(&[Movie{name:String::from("Interstellar"), description:String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.")},Movie{name:String::from("Unknown"), description:String::from("Unknown")}], Some("name")).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// #
    /// // delete some documents
    /// movies.delete_documents(&["Interstellar", "Unknown"])
    ///     .await
    ///     .unwrap()
    ///     .wait_for_completion(&client, None, None)
    ///     .await
    ///     .unwrap();
    /// # movies.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn delete_documents<T: Display + Serialize + std::fmt::Debug + Send + Sync>(
        &self,
        uids: &[T],
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &[T], TaskInfo>(
                &format!(
                    "{}/indexes/{}/documents/delete-batch",
                    self.client.host, self.uid
                ),
                Method::Post {
                    query: (),
                    body: uids,
                },
                202,
            )
            .await
    }

    /// Delete a selection of documents with filters.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, documents::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # #[derive(Serialize, Deserialize, Debug)]
    /// # struct Movie {
    /// #    name: String,
    /// #    id: String,
    /// # }
    /// #
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// #
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let index = client.index("delete_documents_with");
    /// #
    /// # index.set_filterable_attributes(["id"]);
    /// # // add some documents
    /// # index.add_or_replace(&[Movie{id:String::from("1"), name: String::from("First movie") }, Movie{id:String::from("1"), name: String::from("First movie") }], Some("id")).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    ///
    /// let mut query = DocumentDeletionQuery::new(&index);
    /// query.with_filter("id = 1");
    /// // delete some documents
    /// index.delete_documents_with(&query)
    ///     .await
    ///     .unwrap()
    ///     .wait_for_completion(&client, None, None)
    ///     .await
    ///     .unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn delete_documents_with(
        &self,
        query: &DocumentDeletionQuery<'_, Http>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &DocumentDeletionQuery<Http>, TaskInfo>(
                &format!("{}/indexes/{}/documents/delete", self.client.host, self.uid),
                Method::Post {
                    query: (),
                    body: query,
                },
                202,
            )
            .await
    }

    /// Alias for the [`Index::update`] method.
    pub async fn set_primary_key(
        &mut self,
        primary_key: impl AsRef<str>,
    ) -> Result<TaskInfo, Error> {
        let previous_primary_key = self.primary_key.take();
        self.primary_key = Some(primary_key.as_ref().to_string());

        match self.update().await {
            Ok(task) => {
                self.primary_key = None;
                Ok(task)
            }
            Err(error) => {
                self.primary_key = previous_primary_key;
                Err(error)
            }
        }
    }

    /// Fetch the information of the index as a raw JSON [Index], this index should already exist.
    ///
    /// If you use it directly from the [Client], you can use the method [`Client::get_raw_index`], which is the equivalent method from the client.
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
    /// # let index = client.create_index("fetch_info", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap().try_make_index(&client).unwrap();
    /// let mut idx = client.index("fetch_info");
    /// idx.fetch_info().await.unwrap();
    ///
    /// println!("{idx:?}");
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn fetch_info(&mut self) -> Result<(), Error> {
        let v = self.client.get_raw_index(&self.uid).await?;
        *self = Index::from_value(v, self.client.clone())?;
        Ok(())
    }

    /// Fetch the primary key of the index.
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
    /// # // create the client
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let mut index = client.create_index("get_primary_key", Some("id"))
    ///     .await
    ///     .unwrap()
    ///     .wait_for_completion(&client, None, None)
    ///     .await.unwrap()
    ///     .try_make_index(&client)
    ///     .unwrap();
    ///
    /// let primary_key = index.get_primary_key().await.unwrap();
    ///
    /// assert_eq!(primary_key, Some("id"));
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_primary_key(&mut self) -> Result<Option<&str>, Error> {
        self.fetch_info().await?;
        Ok(self.primary_key.as_deref())
    }

    /// Compact this index to reduce disk usage.
    ///
    /// Triggers a compaction task for the current index. Once completed, the
    /// index data is compacted on disk.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, tasks::Task};
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let index = client
    /// #   .create_index("compact_example", None)
    /// #   .await
    /// #   .unwrap()
    /// #   .wait_for_completion(&client, None, None)
    /// #   .await
    /// #   .unwrap()
    /// #   .try_make_index(&client)
    /// #   .unwrap();
    ///
    /// let task = index
    ///     .compact()
    ///     .await
    ///     .unwrap()
    ///     .wait_for_completion(&client, None, None)
    ///     .await
    ///     .unwrap();
    ///
    /// assert!(matches!(task, Task::Succeeded { .. }));
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn compact(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!("{}/indexes/{}/compact", self.client.host, self.uid),
                Method::Post {
                    query: (),
                    body: (),
                },
                202,
            )
            .await
    }

    /// Get a [Task] from a specific [Index] to keep track of [asynchronous operations](https://www.meilisearch.com/docs/learn/advanced/asynchronous_operations).
    ///
    /// `uid` = A task uid, or a value that holds one such as a [`TaskInfo`] or a [`Task`].
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use std::thread::sleep;
    /// # use std::time::Duration;
    /// # use meilisearch_sdk::{client::*, indexes::*, tasks::Task};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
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
    /// let movies = client.index("get_task");
    ///
    /// let task = movies.add_documents(&[
    ///     Document { id: 0, kind: "title".into(), value: "The Social Network".to_string() }
    /// ], None).await.unwrap();
    /// # task.clone().wait_for_completion(&client, None, None).await.unwrap();
    ///
    /// // Get task status from the index, using `uid`
    /// let status = movies.get_task(&task).await.unwrap();
    ///
    /// let from_index = match status {
    ///     Task::Enqueued { content } => content.uid,
    ///     Task::Processing { content } => content.uid,
    ///     Task::Failed { content } => content.task.uid,
    ///     Task::Succeeded { content } => content.uid,
    /// };
    ///
    /// assert_eq!(task.get_task_uid(), from_index);
    ///
    /// // Or with the task uid only
    /// let status = movies.get_task(task.get_task_uid()).await.unwrap();
    /// # movies.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_task(&self, uid: impl TaskUid) -> Result<Task, Error> {
        self.client
            .http_client
            .request::<(), (), Task>(
                &format!("{}/tasks/{}", self.client.host, uid.task_uid()),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get the status of all tasks in a given index.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let index = client.create_index("get_tasks", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap().try_make_index(&client).unwrap();
    /// let tasks = index.get_tasks().await.unwrap();
    ///
    /// assert!(tasks.results.len() > 0);
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_tasks(&self) -> Result<TasksResults, Error> {
        let mut query = TasksSearchQuery::new(&self.client);
        query.with_index_uids([self.uid.as_str()]);

        self.client.get_tasks_with(&query).await
    }

    /// Get the status of all tasks in a given index.
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*, tasks::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let index = client.create_index("get_tasks_with", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap().try_make_index(&client).unwrap();
    /// let mut query = TasksSearchQuery::new(&client);
    /// query.with_index_uids(["none_existant"]);
    ///
    /// let tasks = index.get_tasks_with(&query).await.unwrap();
    ///
    /// assert!(tasks.results.len() > 0);
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_tasks_with(
        &self,
        tasks_query: &TasksQuery<'_, TasksPaginationFilters, Http>,
    ) -> Result<TasksResults, Error> {
        let mut query = tasks_query.clone();
        query.with_index_uids([self.uid.as_str()]);

        self.client.get_tasks_with(&query).await
    }

    /// Get stats of an index.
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
    /// # let index = client.create_index("get_stats", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap().try_make_index(&client).unwrap();
    /// let stats = index.get_stats().await.unwrap();
    ///
    /// assert_eq!(stats.is_indexing, false);
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_stats(&self) -> Result<IndexStats, Error> {
        self.client
            .http_client
            .request::<(), (), IndexStats>(
                &format!("{}/indexes/{}/stats", self.client.host, self.uid),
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
    /// See also [`Client::wait_for_task`, `Task::wait_for_completion`].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, tasks::Task};
    /// # use serde::{Serialize, Deserialize};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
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
    /// let movies = client.index("movies_index_wait_for_task");
    ///
    /// let task = movies.add_documents(&[
    ///     Document { id: 0, kind: "title".into(), value: "The Social Network".to_string() },
    ///     Document { id: 1, kind: "title".into(), value: "Harry Potter and the Sorcerer's Stone".to_string() },
    /// ], None).await.unwrap();
    ///
    /// let task_uid = task.get_task_uid();
    /// let status = movies.wait_for_task(task, None, None).await.unwrap();
    ///
    /// assert!(matches!(status, Task::Succeeded { .. }));
    ///
    /// // Or with the task uid only
    /// let status = movies.wait_for_task(task_uid, None, None).await.unwrap();
    /// # movies.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn wait_for_task(
        &self,
        task_id: impl TaskUid,
        interval: Option<Duration>,
        timeout: Option<Duration>,
    ) -> Result<Task, Error> {
        self.client.wait_for_task(task_id, interval, timeout).await
    }

    /// Add documents to the index in batches.
    ///
    /// `documents` = A slice of documents
    ///
    /// `batch_size` = Optional parameter that allows you to specify the size of the batch
    ///
    /// **`batch_size` is 1000 by default**
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::client::*;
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
    /// let movie_index = client.index("add_documents_in_batches");
    ///
    /// let tasks = movie_index.add_documents_in_batches(&[
    ///  Movie {
    ///         name: String::from("Interstellar"),
    ///         description: String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.")
    ///  },
    ///  Movie {
    ///         // note that the id field can only take alphanumerics characters (and '-' and '/')
    ///         name: String::from("MrsDoubtfire"),
    ///         description: String::from("Loving but irresponsible dad Daniel Hillard, estranged from his exasperated spouse, is crushed by a court order allowing only weekly visits with his kids. When Daniel learns his ex needs a housekeeper, he gets the job -- disguised as an English nanny. Soon he becomes not only his children's best pal but the kind of parent he should have been from the start.")
    ///  },
    ///  Movie {
    ///         name: String::from("Apollo13"),
    ///         description: String::from("The true story of technical troubles that scuttle the Apollo 13 lunar mission in 1971, risking the lives of astronaut Jim Lovell and his crew, with the failed journey turning into a thrilling saga of heroism. Drifting more than 200,000 miles from Earth, the astronauts work furiously with the ground crew to avert tragedy.")
    ///     }],
    ///     Some(1),
    ///     Some("name")
    /// ).await.unwrap();
    ///
    /// client.wait_for_task(tasks.last().unwrap(), None, None).await.unwrap();
    ///
    /// let movies = movie_index.get_documents::<Movie>().await.unwrap();
    ///
    /// assert!(movies.results.len() >= 3);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None,
    /// # None).await.unwrap();
    /// # });
    /// ```
    pub async fn add_documents_in_batches<T: Serialize + Send + Sync>(
        &self,
        documents: &[T],
        batch_size: Option<usize>,
        primary_key: Option<&str>,
    ) -> Result<Vec<TaskInfo>, Error> {
        let batch_size = batch_size.unwrap_or(1000);
        let payloads = self
            .prepare_document_payloads(documents, primary_key, batch_size)
            .await?;
        let mut task = Vec::with_capacity(payloads.len());
        for payload in payloads {
            task.push(
                self.submit_add_or_replace_payload(payload, primary_key)
                    .await?,
            );
        }
        Ok(task)
    }

    /// Update documents to the index in batches.
    ///
    /// `documents` = A slice of documents
    ///
    /// `batch_size` = Optional parameter that allows you to specify the size of the batch
    ///
    /// **`batch_size` is 1000 by default**
    ///
    /// # Example
    ///
    /// ```
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::client::*;
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// #[derive(Serialize, Deserialize, Debug, Eq, PartialEq)]
    /// struct Movie {
    ///     name: String,
    ///     description: String,
    /// }
    ///
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// let movie_index = client.index("update_documents_in_batches");
    ///
    /// let tasks = movie_index.add_documents_in_batches(&[
    ///  Movie {
    ///         name: String::from("Interstellar"),
    ///         description: String::from("Interstellar chronicles the adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.")
    ///  },
    ///  Movie {
    ///         // note that the id field can only take alphanumerics characters (and '-' and '/')
    ///         name: String::from("MrsDoubtfire"),
    ///         description: String::from("Loving but irresponsible dad Daniel Hillard, estranged from his exasperated spouse, is crushed by a court order allowing only weekly visits with his kids. When Daniel learns his ex needs a housekeeper, he gets the job -- disguised as an English nanny. Soon he becomes not only his children's best pal but the kind of parent he should have been from the start.")
    ///  },
    ///  Movie {
    ///         name: String::from("Apollo13"),
    ///         description: String::from("The true story of technical troubles that scuttle the Apollo 13 lunar mission in 1971, risking the lives of astronaut Jim Lovell and his crew, with the failed journey turning into a thrilling saga of heroism. Drifting more than 200,000 miles from Earth, the astronauts work furiously with the ground crew to avert tragedy.")
    ///     }],
    ///     Some(1),
    ///     Some("name")
    /// ).await.unwrap();
    ///
    /// client.wait_for_task(tasks.last().unwrap(), None, None).await.unwrap();
    ///
    /// let movies = movie_index.get_documents::<Movie>().await.unwrap();
    /// assert!(movies.results.len() >= 3);
    ///
    /// let updated_movies = [
    ///  Movie {
    ///         name: String::from("Interstellar"),
    ///         description: String::from("Updated!")
    ///  },
    ///  Movie {
    ///         // note that the id field can only take alphanumerics characters (and '-' and '/')
    ///         name: String::from("MrsDoubtfire"),
    ///         description: String::from("Updated!")
    ///  },
    ///  Movie {
    ///         name: String::from("Apollo13"),
    ///         description: String::from("Updated!")
    /// }];
    ///
    /// let tasks = movie_index.update_documents_in_batches(&updated_movies, Some(1), None).await.unwrap();
    ///
    /// client.wait_for_task(tasks.last().unwrap(), None, None).await.unwrap();
    ///
    /// let movies_updated = movie_index.get_documents::<Movie>().await.unwrap();
    ///
    /// assert!(movies_updated.results.len() >= 3);
    /// # movie_index.delete().await.unwrap().wait_for_completion(&client, None,
    /// # None).await.unwrap();
    /// # });
    /// ```
    pub async fn update_documents_in_batches<T: Serialize + Send + Sync>(
        &self,
        documents: &[T],
        batch_size: Option<usize>,
        primary_key: Option<&str>,
    ) -> Result<Vec<TaskInfo>, Error> {
        let batch_size = batch_size.unwrap_or(1000);
        let payloads = self
            .prepare_document_payloads(documents, primary_key, batch_size)
            .await?;
        let mut task = Vec::with_capacity(payloads.len());
        for payload in payloads {
            task.push(
                self.submit_add_or_update_payload(payload, primary_key)
                    .await?,
            );
        }
        Ok(task)
    }

    /// Get similar documents in the index.
    ///
    /// # Example
    ///
    /// ```no_run
    /// # use serde::{Serialize, Deserialize};
    /// # use meilisearch_sdk::{client::*, indexes::*, similar::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # #[derive(Serialize, Deserialize, Debug)]
    /// # struct Movie {
    /// #    name: String,
    /// #    description: String,
    /// # }
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let movies = client.index("similar_query");
    /// #
    /// let query = SimilarQuery::new(&movies, "1", "default");
    /// let results = movies.execute_similar_query::<Movie>(&query).await.unwrap();
    ///
    /// assert!(results.hits.len() > 0);
    /// # movies.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn execute_similar_query<T: 'static + DeserializeOwned + Send + Sync>(
        &self,
        body: &SimilarQuery<'_, Http>,
    ) -> Result<SimilarResults<T>, Error> {
        self.client
            .http_client
            .request::<(), &SimilarQuery<Http>, SimilarResults<T>>(
                &format!("{}/indexes/{}/similar", self.client.host, self.uid),
                Method::Post { body, query: () },
                200,
            )
            .await
    }

    pub fn similar_search<'a>(
        &'a self,
        document_id: &'a str,
        index_name: &'a str,
    ) -> SimilarQuery<'a, Http> {
        SimilarQuery::new(self, document_id, index_name)
    }
}

impl<Http: HttpClient> AsRef<str> for Index<Http> {
    fn as_ref(&self) -> &str {
        &self.uid
    }
}

/// An [`IndexUpdater`] used to update the specifics of an index.
///
/// # Example
///
/// ```
/// # use meilisearch_sdk::{client::*, indexes::*, task_info::*, tasks::{Task, SucceededTask}};
/// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
/// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
/// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
/// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
/// # let index = client
/// #   .create_index("index_updater", None)
/// #   .await
/// #   .unwrap()
/// #   .wait_for_completion(&client, None, None)
/// #   .await
/// #   .unwrap()
/// # // Once the task finished, we try to create an `Index` out of it
/// #   .try_make_index(&client)
/// #   .unwrap();
/// let task = IndexUpdater::new("index_updater", &client)
///     .with_primary_key("special_id")
///     .execute()
///     .await
///     .unwrap()
///     .wait_for_completion(&client, None, None)
///     .await
///     .unwrap();
///
/// let index = client.get_index("index_updater").await.unwrap();
///
/// assert_eq!(index.primary_key, Some("special_id".to_string()));
/// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
/// # });
/// ```
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct IndexUpdater<'a, Http: HttpClient> {
    #[serde(skip)]
    pub client: &'a Client<Http>,
    #[serde(skip_serializing)]
    pub uid: String,
    /// New uid to rename the index to
    #[serde(rename = "uid", skip_serializing_if = "Option::is_none")]
    pub new_uid: Option<String>,
    pub primary_key: Option<String>,
}

impl<'a, Http: HttpClient> IndexUpdater<'a, Http> {
    pub fn new(uid: impl AsRef<str>, client: &Client<Http>) -> IndexUpdater<'_, Http> {
        IndexUpdater {
            client,
            primary_key: None,
            uid: uid.as_ref().to_string(),
            new_uid: None,
        }
    }
    /// Define the new `primary_key` to set on the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, task_info::*, tasks::{Task, SucceededTask}};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let index = client
    /// #   .create_index("index_updater_with_primary_key", None)
    /// #   .await
    /// #   .unwrap()
    /// #   .wait_for_completion(&client, None, None)
    /// #   .await
    /// #   .unwrap()
    /// # // Once the task finished, we try to create an `Index` out of it
    /// #   .try_make_index(&client)
    /// #   .unwrap();
    /// let task = IndexUpdater::new("index_updater_with_primary_key", &client)
    ///     .with_primary_key("special_id")
    ///     .execute()
    ///     .await
    ///     .unwrap()
    ///     .wait_for_completion(&client, None, None)
    ///     .await
    ///     .unwrap();
    ///
    /// let index = client.get_index("index_updater_with_primary_key").await.unwrap();
    ///
    /// assert_eq!(index.primary_key, Some("special_id".to_string()));
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub fn with_primary_key(
        &mut self,
        primary_key: impl AsRef<str>,
    ) -> &mut IndexUpdater<'a, Http> {
        self.primary_key = Some(primary_key.as_ref().to_string());
        self
    }

    /// Define a new `uid` to rename the index.
    pub fn with_uid(&mut self, new_uid: impl AsRef<str>) -> &mut IndexUpdater<'a, Http> {
        self.new_uid = Some(new_uid.as_ref().to_string());
        self
    }

    /// Alias for `with_uid` with clearer intent.
    pub fn with_new_uid(&mut self, new_uid: impl AsRef<str>) -> &mut IndexUpdater<'a, Http> {
        self.with_uid(new_uid)
    }

    /// Execute the update of an [Index] using the [`IndexUpdater`].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, task_info::*, tasks::{Task, SucceededTask}};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let index = client
    /// #   .create_index("index_updater_execute", None)
    /// #   .await
    /// #   .unwrap()
    /// #   .wait_for_completion(&client, None, None)
    /// #   .await
    /// #   .unwrap()
    /// # // Once the task finished, we try to create an `Index` out of it
    /// #   .try_make_index(&client)
    /// #   .unwrap();
    /// let task = IndexUpdater::new("index_updater_execute", &client)
    ///     .with_primary_key("special_id")
    ///     .execute()
    ///     .await
    ///     .unwrap()
    ///     .wait_for_completion(&client, None, None)
    ///     .await
    ///     .unwrap();
    ///
    /// let index = client.get_index("index_updater_execute").await.unwrap();
    ///
    /// assert_eq!(index.primary_key, Some("special_id".to_string()));
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn execute(&'a self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &IndexUpdater<Http>, TaskInfo>(
                &format!("{}/indexes/{}", self.client.host, self.uid),
                Method::Patch {
                    query: (),
                    body: self,
                },
                202,
            )
            .await
    }
}

impl<Http: HttpClient> AsRef<str> for IndexUpdater<'_, Http> {
    fn as_ref(&self) -> &str {
        &self.uid
    }
}

impl<'a, Http: HttpClient> AsRef<IndexUpdater<'a, Http>> for IndexUpdater<'a, Http> {
    fn as_ref(&self) -> &IndexUpdater<'a, Http> {
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexStats {
    /// Total number of documents in an index
    pub number_of_documents: usize,

    /// Total number of documents with at least one embedding
    pub number_of_embedded_documents: usize,

    /// Total number of embeddings in an index
    pub number_of_embeddings: usize,

    /// Storage space claimed by all documents in the index in bytes
    pub raw_document_db_size: usize,

    /// Total size of the documents stored in an index divided by the number of documents in that same index
    pub avg_document_size: usize,

    /// If `true`, the index is still processing documents and attempts to search will yield impredictable results
    pub is_indexing: bool,

    /// Shows every field in the index along with the total number of documents containing that field in said index
    pub field_distribution: HashMap<String, usize>,
}

/// An [`IndexesQuery`] containing filter and pagination parameters when searching for [Indexes](Index).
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
/// # let index = client
/// #   .create_index("index_query_builder", None)
/// #   .await
/// #   .unwrap()
/// #   .wait_for_completion(&client, None, None)
/// #   .await
/// #   .unwrap()
/// #   // Once the task finished, we try to create an `Index` out of it.
/// #   .try_make_index(&client)
/// #   .unwrap();
/// let mut indexes = IndexesQuery::new(&client)
///     .with_limit(1)
///     .execute().await.unwrap();
///
/// assert_eq!(indexes.results.len(), 1);
/// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
/// # });
/// ```
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct IndexesQuery<'a, Http: HttpClient> {
    #[serde(skip_serializing)]
    pub client: &'a Client<Http>,
    /// The number of [Indexes](Index) to skip.
    ///
    /// If the value of the parameter `offset` is `n`, the `n` first indexes will not be returned.
    /// This is helpful for pagination.
    ///
    /// Example: If you want to skip the first index, set offset to `1`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<usize>,

    /// The maximum number of [Indexes](Index) returned.
    ///
    /// If the value of the parameter `limit` is `n`, there will never be more than `n` indexes in the response.
    /// This is helpful for pagination.
    ///
    /// Example: If you don't want to get more than two indexes, set limit to `2`.
    ///
    /// **Default: `20`**
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

impl<'a, Http: HttpClient> IndexesQuery<'a, Http> {
    #[must_use]
    pub fn new(client: &Client<Http>) -> IndexesQuery<'_, Http> {
        IndexesQuery {
            client,
            offset: None,
            limit: None,
        }
    }

    /// Specify the offset.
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
    /// # let index = client
    /// #   .create_index("index_query_with_offset", None)
    /// #   .await
    /// #   .unwrap()
    /// #   .wait_for_completion(&client, None, None)
    /// #   .await
    /// #   .unwrap()
    /// #   // Once the task finished, we try to create an `Index` out of it
    /// #   .try_make_index(&client)
    /// #   .unwrap();
    /// let mut indexes = IndexesQuery::new(&client)
    ///     .with_offset(1)
    ///     .execute().await.unwrap();
    ///
    /// assert_eq!(indexes.offset, 1);
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub fn with_offset(&mut self, offset: usize) -> &mut IndexesQuery<'a, Http> {
        self.offset = Some(offset);
        self
    }

    /// Specify the maximum number of [Indexes](Index) to return.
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
    /// # let index = client
    /// #   .create_index("index_query_with_limit", None)
    /// #   .await
    /// #   .unwrap()
    /// #   .wait_for_completion(&client, None, None)
    /// #   .await
    /// #   .unwrap()
    /// #   // Once the task finished, we try to create an `Index` out of it
    /// #   .try_make_index(&client)
    /// #   .unwrap();
    /// let mut indexes = IndexesQuery::new(&client)
    ///     .with_limit(1)
    ///     .execute().await.unwrap();
    ///
    /// assert_eq!(indexes.results.len(), 1);
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub fn with_limit(&mut self, limit: usize) -> &mut IndexesQuery<'a, Http> {
        self.limit = Some(limit);
        self
    }
    /// Get [Indexes](Index).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{indexes::IndexesQuery, client::Client};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # let index = client
    /// #   .create_index("index_query_with_execute", None)
    /// #   .await
    /// #   .unwrap()
    /// #   .wait_for_completion(&client, None, None)
    /// #   .await
    /// #   .unwrap()
    /// #   // Once the task finished, we try to create an `Index` out of it
    /// #   .try_make_index(&client)
    /// #   .unwrap();
    /// let mut indexes = IndexesQuery::new(&client)
    ///     .with_limit(1)
    ///     .execute().await.unwrap();
    ///
    /// assert_eq!(indexes.results.len(), 1);
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn execute(&self) -> Result<IndexesResults<Http>, Error> {
        self.client.list_all_indexes_with(self).await
    }
}

#[derive(Debug, Clone)]
pub struct IndexesResults<Http: HttpClient = DefaultHttpClient> {
    pub results: Vec<Index<Http>>,
    pub limit: u32,
    pub offset: u32,
    pub total: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    use big_s::S;
    use meilisearch_test_macro::meilisearch_test;
    use serde_json::json;

    #[meilisearch_test]
    async fn test_from_value(client: Client) {
        let t = OffsetDateTime::now_utc();
        let trfc3339 = t
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap();

        let value = json!({
            "createdAt": &trfc3339,
            "primaryKey": null,
            "uid": "test_from_value",
            "updatedAt": &trfc3339,
        });

        let idx = Index {
            uid: S("test_from_value"),
            primary_key: None,
            created_at: Some(t),
            updated_at: Some(t),
            client: client.clone(),
        };

        let res = Index::from_value(value, client).unwrap();

        assert_eq!(res.updated_at, idx.updated_at);
        assert_eq!(res.created_at, idx.created_at);
        assert_eq!(res.uid, idx.uid);
        assert_eq!(res.primary_key, idx.primary_key);
        assert_eq!(res.client.host, idx.client.host);
        assert_eq!(res.client.api_key, idx.client.api_key);
    }

    #[meilisearch_test]
    async fn test_fetch_info(mut index: Index) {
        let res = index.fetch_info().await;
        assert!(res.is_ok());
        assert!(index.updated_at.is_some());
        assert!(index.created_at.is_some());
        assert!(index.primary_key.is_none());
    }

    #[meilisearch_test]
    async fn test_get_documents(index: Index) {
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct Object {
            id: usize,
            value: String,
            kind: String,
        }
        let res = index.get_documents::<Object>().await.unwrap();

        assert_eq!(res.limit, 20);
    }

    #[meilisearch_test]
    async fn test_get_documents_with(index: Index) {
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct Object {
            id: usize,
            value: String,
            kind: String,
        }

        let mut documents_query = DocumentsQuery::new(&index);
        documents_query.with_limit(1).with_offset(2);

        let res = index
            .get_documents_with::<Object>(&documents_query)
            .await
            .unwrap();

        assert_eq!(res.limit, 1);
        assert_eq!(res.offset, 2);
    }

    #[meilisearch_test]
    async fn test_update_document_json(client: Client, index: Index) -> Result<(), Error> {
        let old_json = [
            json!({ "id": 1, "body": "doggo" }),
            json!({ "id": 2, "body": "catto" }),
        ];
        let updated_json = [
            json!({ "id": 1, "second_body": "second_doggo" }),
            json!({ "id": 2, "second_body": "second_catto" }),
        ];

        let task = index
            .add_documents(&old_json, Some("id"))
            .await
            .unwrap()
            .wait_for_completion(&client, None, None)
            .await
            .unwrap();
        let _ = index.get_task(task).await?;

        let task = index
            .add_or_update(&updated_json, None)
            .await
            .unwrap()
            .wait_for_completion(&client, None, None)
            .await
            .unwrap();

        let status = index.get_task(task).await?;
        let elements = index.get_documents::<serde_json::Value>().await.unwrap();

        assert!(matches!(status, Task::Succeeded { .. }));
        assert_eq!(elements.results.len(), 2);

        let expected_result = vec![
            json!( {"body": "doggo", "id": 1, "second_body": "second_doggo"}),
            json!( {"body": "catto", "id": 2, "second_body": "second_catto"}),
        ];

        assert_eq!(elements.results, expected_result);

        Ok(())
    }

    #[meilisearch_test]
    async fn test_rename_index_via_update(client: Client, name: String) -> Result<(), Error> {
        let from = format!("{name}_from");
        let to = format!("{name}_to");

        // Create source index
        client
            .create_index(&from, None)
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        // Rename using index update
        IndexUpdater::new(&from, &client)
            .with_uid(&to)
            .execute()
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        // New index should exist
        let new_index = client.get_index(&to).await?;
        assert_eq!(new_index.uid, to);

        // Old index should no longer exist
        let old_index = client.get_index(&from).await;
        assert!(old_index.is_err(), "old uid still resolves after rename");

        // cleanup
        new_index
            .delete()
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        // defensive cleanup if rename semantics change
        if let Ok(idx) = client.get_index(&from).await {
            idx.delete()
                .await?
                .wait_for_completion(&client, None, None)
                .await?;
        }

        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_ndjson(client: Client, index: Index) -> Result<(), Error> {
        let ndjson = r#"{ "id": 1, "body": "doggo" }{ "id": 2, "body": "catto" }"#.as_bytes();

        let task = index
            .add_documents_ndjson(ndjson, Some("id"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        let status = index.get_task(task).await?;
        let elements = index.get_documents::<serde_json::Value>().await.unwrap();
        assert!(matches!(status, Task::Succeeded { .. }));
        assert_eq!(elements.results.len(), 2);

        Ok(())
    }

    #[meilisearch_test]
    async fn test_update_documents_ndjson(client: Client, index: Index) -> Result<(), Error> {
        let old_ndjson = r#"{ "id": 1, "body": "doggo" }{ "id": 2, "body": "catto" }"#.as_bytes();
        let updated_ndjson =
            r#"{ "id": 1, "second_body": "second_doggo" }{ "id": 2, "second_body": "second_catto" }"#.as_bytes();
        // Add first njdson document
        let task = index
            .add_documents_ndjson(old_ndjson, Some("id"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        let _ = index.get_task(task).await?;

        // Update via njdson document
        let task = index
            .update_documents_ndjson(updated_ndjson, Some("id"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        let status = index.get_task(task).await?;
        let elements = index.get_documents::<serde_json::Value>().await.unwrap();

        assert!(matches!(status, Task::Succeeded { .. }));
        assert_eq!(elements.results.len(), 2);

        let expected_result = vec![
            json!( {"body": "doggo", "id": 1, "second_body": "second_doggo"}),
            json!( {"body": "catto", "id": 2, "second_body": "second_catto"}),
        ];

        assert_eq!(elements.results, expected_result);

        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_csv(client: Client, index: Index) -> Result<(), Error> {
        let csv_input = "id,body\n1,\"doggo\"\n2,\"catto\"".as_bytes();

        let task = index
            .add_documents_csv(csv_input, Some("id"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        let status = index.get_task(task).await?;
        let elements = index.get_documents::<serde_json::Value>().await.unwrap();
        assert!(matches!(status, Task::Succeeded { .. }));
        assert_eq!(elements.results.len(), 2);

        Ok(())
    }

    #[meilisearch_test]
    async fn test_update_documents_csv(client: Client, index: Index) -> Result<(), Error> {
        let old_csv = "id,body\n1,\"doggo\"\n2,\"catto\"".as_bytes();
        let updated_csv = "id,body\n1,\"new_doggo\"\n2,\"new_catto\"".as_bytes();
        // Add first njdson document
        let task = index
            .add_documents_csv(old_csv, Some("id"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        let _ = index.get_task(task).await?;

        // Update via njdson document
        let task = index
            .update_documents_csv(updated_csv, Some("id"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        let status = index.get_task(task).await?;
        let elements = index.get_documents::<serde_json::Value>().await.unwrap();

        assert!(matches!(status, Task::Succeeded { .. }));
        assert_eq!(elements.results.len(), 2);

        let expected_result = vec![
            json!( {"body": "new_doggo", "id": "1"}),
            json!( {"body": "new_catto", "id": "2"}),
        ];

        assert_eq!(elements.results, expected_result);

        Ok(())
    }
    #[meilisearch_test]
    async fn test_get_task_and_wait_for_task_with_uid(index: Index) -> Result<(), Error> {
        let task_info = index.delete_all_documents().await?;
        let uid = task_info.get_task_uid();

        let task = index.wait_for_task(uid, None, None).await?;
        assert_eq!(task.get_uid(), uid);
        assert!(matches!(task, Task::Succeeded { .. }));

        let task = index.get_task(uid).await?;
        assert_eq!(task.get_uid(), uid);
        Ok(())
    }

    #[meilisearch_test]

    async fn test_get_one_task(client: Client, index: Index) -> Result<(), Error> {
        let task = index
            .delete_all_documents()
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        let status = index.get_task(task).await?;

        match status {
            Task::Enqueued {
                content:
                    EnqueuedTask {
                        index_uid: Some(index_uid),
                        ..
                    },
            }
            | Task::Processing {
                content:
                    ProcessingTask {
                        index_uid: Some(index_uid),
                        ..
                    },
            }
            | Task::Failed {
                content:
                    FailedTask {
                        task:
                            SucceededTask {
                                index_uid: Some(index_uid),
                                ..
                            },
                        ..
                    },
            }
            | Task::Succeeded {
                content:
                    SucceededTask {
                        index_uid: Some(index_uid),
                        ..
                    },
            } => assert_eq!(index_uid, *index.uid),
            task => panic!(
                "The task should have an index_uid that is not null {:?}",
                task
            ),
        }
        Ok(())
    }

    #[meilisearch_test]
    async fn test_compact_index_succeeds(client: Client, index: Index) -> Result<(), Error> {
        let task = index
            .compact()
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        assert!(task.is_success());
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_with_invalid_document_id(index: Index) -> Result<(), Error> {
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct SimpleStruct<'a> {
            id: &'a str,
            value: usize,
        }

        let error = index
            .add_documents(
                &[SimpleStruct {
                    id: "te'st",
                    value: 2,
                }],
                None,
            )
            .await
            .unwrap_err();

        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: crate::errors::ErrorCode::InvalidDocumentId,
                error_type: crate::errors::ErrorType::InvalidRequest,
                ..
            })
        ));

        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_with_invalid_document_id_explicit_primary_key(
        index: Index,
    ) -> Result<(), Error> {
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct SimpleStruct<'a> {
            id: &'a str,
            value: usize,
        }

        let error = index
            .add_documents(
                &[
                    SimpleStruct {
                        id: "test",
                        value: 1,
                    },
                    SimpleStruct {
                        id: "te'st",
                        value: 2,
                    },
                ],
                Some("id"),
            )
            .await
            .unwrap_err();

        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: crate::errors::ErrorCode::InvalidDocumentId,
                error_type: crate::errors::ErrorType::InvalidRequest,
                ..
            })
        ));

        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_or_update_with_invalid_document_id(index: Index) -> Result<(), Error> {
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct SimpleStruct<'a> {
            id: &'a str,
            value: usize,
        }

        let error = index
            .add_or_update(
                &[SimpleStruct {
                    id: "te'st",
                    value: 2,
                }],
                None,
            )
            .await
            .unwrap_err();

        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: crate::errors::ErrorCode::InvalidDocumentId,
                error_type: crate::errors::ErrorType::InvalidRequest,
                ..
            })
        ));

        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_with_valid_document_id(
        client: Client,
        index: Index,
    ) -> Result<(), Error> {
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct SimpleStruct<'a> {
            id: &'a str,
            value: usize,
            title: &'a str,
        }

        let task = index
            .add_documents(
                &[
                    SimpleStruct {
                        id: "test",
                        value: 1,
                        title: "it's fine",
                    },
                    SimpleStruct {
                        id: "te-st_1",
                        value: 2,
                        title: "plain",
                    },
                ],
                None,
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        assert!(task.is_success());
        assert_eq!(index.get_stats().await?.number_of_documents, 2);

        Ok(())
    }

    #[test]
    fn test_wide_integer_serialization() {
        #[derive(Serialize)]
        struct WideDocument {
            id: String,
            wide: u128,
        }
        let document = WideDocument {
            id: "good".to_string(),
            wide: 18446744073709551616,
        };
        assert!(serde_json::to_value(&document).is_err());
        assert!(serde_json::to_vec(&document).is_ok());
        assert_eq!(
            serde_json::to_vec(&document).unwrap(),
            b"{\"id\":\"good\",\"wide\":18446744073709551616}".to_vec()
        );
    }

    #[test]
    fn test_is_valid_document_id() {
        assert!(is_valid_document_id("test"));
        assert!(is_valid_document_id("te-st_1"));
        assert!(is_valid_document_id("a"));
        assert!(is_valid_document_id(&"a".repeat(511)));
        assert!(!is_valid_document_id(""));
        assert!(!is_valid_document_id("te'st"));
        assert!(!is_valid_document_id("a/b"));
        assert!(!is_valid_document_id("a b"));
        assert!(!is_valid_document_id("a.b"));
        assert!(!is_valid_document_id("café"));
        assert!(!is_valid_document_id(&"a".repeat(512)));
    }

    #[meilisearch_test]
    async fn test_set_primary_key_failure_restores_cached_key(client: Client) -> Result<(), Error> {
        let unreachable_client = Client::new("http://127.0.0.1:9", Some("masterKey")).unwrap();
        let mut unreachable_index = unreachable_client.index("set_primary_key_unreachable");
        unreachable_index.primary_key = Some("old_key".to_string());

        let error = unreachable_index
            .set_primary_key("new_key")
            .await
            .unwrap_err();
        assert!(matches!(error, Error::HttpError(_)));
        assert_eq!(unreachable_index.primary_key, Some("old_key".to_string()));

        let uid = "set_primary_key_failure_restores_cached_key";
        if let Ok(task) = client.delete_index(uid).await {
            let _ = task.wait_for_completion(&client, None, None).await;
        }
        client
            .create_index(uid, None)
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        let mut index = client.index(uid);
        index.primary_key = Some("old_key".to_string());
        let task = index.set_primary_key("new_key").await?;
        assert_eq!(index.primary_key, None);
        let task = task.wait_for_completion(&client, None, None).await?;
        assert!(task.is_success());
        assert_eq!(
            client.get_index(uid).await?.primary_key,
            Some("new_key".to_string())
        );

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct KeyedDocument<'a> {
            new_key: &'a str,
        }

        let error = index
            .add_documents(&[KeyedDocument { new_key: "bad'" }], None)
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: crate::errors::ErrorCode::InvalidDocumentId,
                error_type: crate::errors::ErrorType::InvalidRequest,
                ..
            })
        ));
        let task = index
            .add_documents(&[KeyedDocument { new_key: "good" }], None)
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_success());

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_metadata_lookup_failure_sends_unchanged() -> Result<(), Error> {
        let unreachable_client = Client::new("http://127.0.0.1:9", Some("masterKey")).unwrap();
        let unreachable_index = unreachable_client.index("metadata_lookup_failure");

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct KeyedDocument<'a> {
            id: &'a str,
        }

        let error = unreachable_index
            .add_documents(&[KeyedDocument { id: "bad'" }], Some("id"))
            .await
            .unwrap_err();
        assert!(matches!(error, Error::HttpError(_)));

        let mut cached_index = unreachable_client.index("metadata_lookup_failure");
        cached_index.primary_key = Some("id".to_string());
        let error = cached_index
            .add_documents(&[KeyedDocument { id: "bad'" }], None)
            .await
            .unwrap_err();
        assert!(matches!(error, Error::HttpError(_)));

        Ok(())
    }

    #[meilisearch_test]
    async fn test_set_primary_key_task_failure_keeps_server_key(
        client: Client,
    ) -> Result<(), Error> {
        let uid = "set_primary_key_task_failure_keeps_server_key";
        if let Ok(task) = client.delete_index(uid).await {
            let _ = task.wait_for_completion(&client, None, None).await;
        }
        client
            .create_index(uid, Some("sku"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct KeyedDocument<'a> {
            sku: &'a str,
            external_id: &'a str,
        }

        let mut index = client.index(uid);
        index
            .add_documents(
                &[KeyedDocument {
                    sku: "A1",
                    external_id: "ok",
                }],
                Some("sku"),
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        let task = index.set_primary_key("external_id").await?;
        let task = task.wait_for_completion(&client, None, None).await?;
        assert!(task.is_failure());
        assert_eq!(
            client.get_index(uid).await?.primary_key,
            Some("sku".to_string())
        );

        let task = index
            .add_documents(
                &[KeyedDocument {
                    sku: "A2",
                    external_id: "customer@example.com",
                }],
                None,
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_success());

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_uses_server_primary_key(client: Client) -> Result<(), Error> {
        let uid = "add_documents_uses_server_primary_key";
        if let Ok(task) = client.delete_index(uid).await {
            let _ = task.wait_for_completion(&client, None, None).await;
        }
        client
            .create_index(uid, Some("sku"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct KeyedDocument<'a> {
            external_id: &'a str,
            sku: &'a str,
        }

        let index = client.index(uid);
        assert_eq!(index.primary_key, None);
        let task = index
            .add_documents(
                &[KeyedDocument {
                    external_id: "supplier/42",
                    sku: "good",
                }],
                None,
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_success());
        assert_eq!(index.get_stats().await?.number_of_documents, 1);

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_explicit_primary_key_mismatch_skips_validation(
        client: Client,
    ) -> Result<(), Error> {
        let uid = "explicit_primary_key_uses_server_key";
        if let Ok(task) = client.delete_index(uid).await {
            let _ = task.wait_for_completion(&client, None, None).await;
        }
        client
            .create_index(uid, Some("sku"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct KeyedDocument<'a> {
            sku: &'a str,
            external_id: &'a str,
        }

        let index = client.index(uid);
        let task = index
            .add_documents(
                &[KeyedDocument {
                    sku: "A1",
                    external_id: "supplier/42",
                }],
                Some("external_id"),
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_failure());
        let task = index
            .add_or_update(
                &[KeyedDocument {
                    sku: "A2",
                    external_id: "supplier/43",
                }],
                Some("external_id"),
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_failure());

        let task = index
            .add_documents(
                &[KeyedDocument {
                    sku: "A3",
                    external_id: "ok",
                }],
                Some("sku"),
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_success());
        assert_eq!(index.get_stats().await?.number_of_documents, 1);

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_mismatch_invalid_server_key_skips_validation(
        client: Client,
    ) -> Result<(), Error> {
        let uid = "mismatch_invalid_server_key_skips_validation";
        if let Ok(task) = client.delete_index(uid).await {
            let _ = task.wait_for_completion(&client, None, None).await;
        }
        client
            .create_index(uid, Some("sku"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct KeyedDocument<'a> {
            sku: &'a str,
            external_id: &'a str,
        }

        let index = client.index(uid);
        let task = index
            .add_documents(
                &[KeyedDocument {
                    sku: "bad/",
                    external_id: "A1",
                }],
                Some("external_id"),
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_failure());
        let task = index
            .add_or_update(
                &[KeyedDocument {
                    sku: "bad/",
                    external_id: "A2",
                }],
                Some("external_id"),
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_failure());
        assert_eq!(index.get_stats().await?.number_of_documents, 0);

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_pending_primary_key_change_not_rejected(
        client: Client,
    ) -> Result<(), Error> {
        let uid = "pending_primary_key_change_not_rejected";
        if let Ok(task) = client.delete_index(uid).await {
            let _ = task.wait_for_completion(&client, None, None).await;
        }
        client
            .create_index(uid, Some("sku"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct KeyedDocument<'a> {
            sku: &'a str,
            external_id: &'a str,
        }

        let mut index = client.index(uid);
        let key_task = index.set_primary_key("external_id").await?;
        let task = index
            .add_documents(
                &[KeyedDocument {
                    sku: "bad/",
                    external_id: "A1",
                }],
                Some("external_id"),
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_success());
        let key_task = key_task.wait_for_completion(&client, None, None).await?;
        assert!(key_task.is_success());
        assert_eq!(
            client.get_index(uid).await?.primary_key,
            Some("external_id".to_string())
        );
        assert_eq!(index.get_stats().await?.number_of_documents, 1);

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_stale_cached_key_after_index_recreate(
        client: Client,
    ) -> Result<(), Error> {
        let uid = "stale_cached_key_after_index_recreate";
        if let Ok(task) = client.delete_index(uid).await {
            let _ = task.wait_for_completion(&client, None, None).await;
        }
        client
            .create_index(uid, Some("sku"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct KeyedDocument<'a> {
            sku: &'a str,
            external_id: &'a str,
        }

        let index = client.get_index(uid).await?;
        assert_eq!(index.primary_key, Some("sku".to_string()));

        client
            .delete_index(uid)
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        client
            .create_index(uid, Some("external_id"))
            .await?
            .wait_for_completion(&client, None, None)
            .await?;

        let task = index
            .add_documents(
                &[KeyedDocument {
                    sku: "supplier/42",
                    external_id: "A1",
                }],
                None,
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_success());
        assert_eq!(index.get_stats().await?.number_of_documents, 1);

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_without_server_index_validates_inferred_key(
        client: Client,
    ) -> Result<(), Error> {
        let uid = "add_documents_without_server_index";
        if let Ok(task) = client.delete_index(uid).await {
            let _ = task.wait_for_completion(&client, None, None).await;
        }

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct SimpleStruct<'a> {
            id: &'a str,
            value: usize,
        }

        let index = client.index(uid);
        let error = index
            .add_documents(
                &[
                    SimpleStruct {
                        id: "test",
                        value: 1,
                    },
                    SimpleStruct {
                        id: "te'st",
                        value: 2,
                    },
                ],
                None,
            )
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: crate::errors::ErrorCode::InvalidDocumentId,
                error_type: crate::errors::ErrorType::InvalidRequest,
                ..
            })
        ));
        assert!(client.get_index(uid).await.is_err());

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_without_server_index_valid_id_succeeds(
        client: Client,
    ) -> Result<(), Error> {
        let uid = "add_documents_without_server_index_valid_id";
        if let Ok(task) = client.delete_index(uid).await {
            let _ = task.wait_for_completion(&client, None, None).await;
        }

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct SimpleStruct<'a> {
            id: &'a str,
            value: usize,
        }

        let index = client.index(uid);
        let task = index
            .add_documents(
                &[SimpleStruct {
                    id: "test",
                    value: 1,
                }],
                None,
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_success());
        assert_eq!(index.get_stats().await?.number_of_documents, 1);
        assert_eq!(
            client.get_index(uid).await?.primary_key,
            Some("id".to_string())
        );

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_in_batches_preflight_rejects_before_submission(
        client: Client,
    ) -> Result<(), Error> {
        let uid = format!(
            "batch_preflight_add_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        client
            .create_index(&uid, None)
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        let index = client.index(&uid);

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct SimpleStruct<'a> {
            id: &'a str,
            value: usize,
        }

        let error = index
            .add_documents_in_batches(
                &[
                    SimpleStruct {
                        id: "good",
                        value: 1,
                    },
                    SimpleStruct {
                        id: "bad'",
                        value: 2,
                    },
                    SimpleStruct {
                        id: "later",
                        value: 3,
                    },
                ],
                Some(1),
                None,
            )
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: crate::errors::ErrorCode::InvalidDocumentId,
                error_type: crate::errors::ErrorType::InvalidRequest,
                ..
            })
        ));

        let mut query = TasksSearchQuery::new(&index.client);
        query.with_types(["documentAdditionOrUpdate"]);
        let tasks = index.get_tasks_with(&query).await?;
        assert!(tasks.results.is_empty());
        assert_eq!(index.get_stats().await?.number_of_documents, 0);

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_update_documents_in_batches_preflight_rejects_before_submission(
        client: Client,
    ) -> Result<(), Error> {
        let uid = format!(
            "batch_preflight_update_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        client
            .create_index(&uid, None)
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        let index = client.index(&uid);

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct SimpleStruct<'a> {
            id: &'a str,
            value: usize,
        }

        let error = index
            .update_documents_in_batches(
                &[
                    SimpleStruct {
                        id: "good",
                        value: 1,
                    },
                    SimpleStruct {
                        id: "bad'",
                        value: 2,
                    },
                    SimpleStruct {
                        id: "later",
                        value: 3,
                    },
                ],
                Some(1),
                None,
            )
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: crate::errors::ErrorCode::InvalidDocumentId,
                error_type: crate::errors::ErrorType::InvalidRequest,
                ..
            })
        ));

        let mut query = TasksSearchQuery::new(&index.client);
        query.with_types(["documentAdditionOrUpdate"]);
        let tasks = index.get_tasks_with(&query).await?;
        assert!(tasks.results.is_empty());
        assert_eq!(index.get_stats().await?.number_of_documents, 0);

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_in_batches_rejects_invalid_id_on_new_index(
        client: Client,
    ) -> Result<(), Error> {
        let uid = format!(
            "batch_rejects_invalid_id_new_index_add_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let index = client.index(&uid);

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct SimpleStruct {
            id: String,
            value: usize,
        }

        let mut documents: Vec<SimpleStruct> = (0..19)
            .map(|i| SimpleStruct {
                id: format!("good-{i}"),
                value: i,
            })
            .collect();
        documents.push(SimpleStruct {
            id: "bad'".to_string(),
            value: 19,
        });

        let error = index
            .add_documents_in_batches(&documents, Some(1), None)
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: crate::errors::ErrorCode::InvalidDocumentId,
                error_type: crate::errors::ErrorType::InvalidRequest,
                ..
            })
        ));
        assert!(client.get_index(&uid).await.is_err());

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_update_documents_in_batches_rejects_invalid_id_on_new_index(
        client: Client,
    ) -> Result<(), Error> {
        let uid = format!(
            "batch_rejects_invalid_id_new_index_update_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let index = client.index(&uid);

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct SimpleStruct {
            id: String,
            value: usize,
        }

        let mut documents: Vec<SimpleStruct> = (0..19)
            .map(|i| SimpleStruct {
                id: format!("good-{i}"),
                value: i,
            })
            .collect();
        documents.push(SimpleStruct {
            id: "bad'".to_string(),
            value: 19,
        });

        let error = index
            .update_documents_in_batches(&documents, Some(1), None)
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: crate::errors::ErrorCode::InvalidDocumentId,
                error_type: crate::errors::ErrorType::InvalidRequest,
                ..
            })
        ));
        assert!(client.get_index(&uid).await.is_err());

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_in_batches_validates_all_windows_before_submission(
        client: Client,
    ) -> Result<(), Error> {
        let uid = format!(
            "batch_validates_all_windows_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        client
            .create_index(&uid, None)
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        let index = client.index(&uid);

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct SimpleStruct {
            id: String,
            value: usize,
        }

        let mut documents: Vec<SimpleStruct> = (0..2004)
            .map(|i| SimpleStruct {
                id: format!("good-{i}"),
                value: i,
            })
            .collect();
        documents.push(SimpleStruct {
            id: "bad'".to_string(),
            value: 2004,
        });

        let error = index
            .add_documents_in_batches(&documents, Some(1000), None)
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: crate::errors::ErrorCode::InvalidDocumentId,
                error_type: crate::errors::ErrorType::InvalidRequest,
                ..
            })
        ));

        let mut query = TasksSearchQuery::new(&index.client);
        query.with_types(["documentAdditionOrUpdate"]);
        let tasks = index.get_tasks_with(&query).await?;
        assert!(tasks.results.is_empty());
        assert_eq!(index.get_stats().await?.number_of_documents, 0);

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_in_batches_keeps_tasks_when_documents_change(
        client: Client,
    ) -> Result<(), Error> {
        use serde::ser::{SerializeMap, Serializer};
        use std::sync::atomic::{AtomicUsize, Ordering};

        static SERIALIZATION_COUNT: AtomicUsize = AtomicUsize::new(0);
        const VALID_SERIALIZATION_LIMIT: usize = 2;

        struct ChangingDocument {
            value: usize,
        }

        impl Serialize for ChangingDocument {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let count = SERIALIZATION_COUNT.fetch_add(1, Ordering::SeqCst) + 1;
                let id = if count <= VALID_SERIALIZATION_LIMIT {
                    format!("good-{}", self.value)
                } else {
                    "bad'".to_string()
                };
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("id", &id)?;
                map.serialize_entry("value", &self.value)?;
                map.end()
            }
        }

        let uid = format!(
            "batch_keeps_tasks_when_documents_change_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let index = client.index(&uid);

        let documents = [ChangingDocument { value: 1 }, ChangingDocument { value: 2 }];
        let tasks = index
            .add_documents_in_batches(&documents, Some(1), None)
            .await?;
        assert_eq!(tasks.len(), 2);
        for task in tasks {
            let task = task.wait_for_completion(&client, None, None).await?;
            assert!(task.is_success());
        }
        assert_eq!(index.get_stats().await?.number_of_documents, 2);

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_submits_validated_serialization(
        client: Client,
    ) -> Result<(), Error> {
        use serde::ser::{SerializeMap, Serializer};
        use std::sync::atomic::{AtomicUsize, Ordering};

        static SERIALIZATION_COUNT: AtomicUsize = AtomicUsize::new(0);

        struct ChangingDocument {
            value: usize,
        }

        impl Serialize for ChangingDocument {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let count = SERIALIZATION_COUNT.fetch_add(1, Ordering::SeqCst) + 1;
                let id = if count == 1 {
                    format!("good-{}", self.value)
                } else {
                    "bad'".to_string()
                };
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("id", &id)?;
                map.serialize_entry("value", &self.value)?;
                map.end()
            }
        }

        let uid = format!(
            "submits_validated_serialization_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let index = client.index(&uid);

        let task = index
            .add_documents(&[ChangingDocument { value: 1 }], None)
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_success());
        assert_eq!(index.get_stats().await?.number_of_documents, 1);

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_with_wide_integer_and_invalid_document_id(
        client: Client,
    ) -> Result<(), Error> {
        let uid = format!(
            "wide_integer_invalid_document_id_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        client
            .create_index(&uid, None)
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        let index = client.index(&uid);

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct WideDocument<'a> {
            id: &'a str,
            wide: u128,
        }

        let error = index
            .add_documents(
                &[WideDocument {
                    id: "bad'",
                    wide: 18446744073709551616,
                }],
                None,
            )
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: crate::errors::ErrorCode::InvalidDocumentId,
                error_type: crate::errors::ErrorType::InvalidRequest,
                ..
            })
        ));
        assert_eq!(index.get_stats().await?.number_of_documents, 0);

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_with_wide_integer_and_valid_document_id(
        client: Client,
    ) -> Result<(), Error> {
        let uid = format!(
            "wide_integer_valid_document_id_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        client
            .create_index(&uid, None)
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        let index = client.index(&uid);

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct WideDocument<'a> {
            id: &'a str,
            wide: u128,
        }

        let task = index
            .add_documents(
                &[WideDocument {
                    id: "good",
                    wide: 18446744073709551616,
                }],
                None,
            )
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        assert!(task.is_success());
        assert_eq!(index.get_stats().await?.number_of_documents, 1);

        index.delete().await?;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_add_documents_in_batches_wide_integer_does_not_skip_windows(
        client: Client,
    ) -> Result<(), Error> {
        let uid = format!(
            "wide_integer_does_not_skip_windows_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        client
            .create_index(&uid, None)
            .await?
            .wait_for_completion(&client, None, None)
            .await?;
        let index = client.index(&uid);

        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct WideDocument<'a> {
            id: &'a str,
            wide: u128,
        }

        let error = index
            .add_documents_in_batches(
                &[
                    WideDocument {
                        id: "good",
                        wide: 18446744073709551616,
                    },
                    WideDocument {
                        id: "bad'",
                        wide: 18446744073709551616,
                    },
                ],
                Some(1),
                None,
            )
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::Meilisearch(MeilisearchError {
                error_code: crate::errors::ErrorCode::InvalidDocumentId,
                error_type: crate::errors::ErrorType::InvalidRequest,
                ..
            })
        ));

        let mut query = TasksSearchQuery::new(&index.client);
        query.with_types(["documentAdditionOrUpdate"]);
        let tasks = index.get_tasks_with(&query).await?;
        assert!(tasks.results.is_empty());
        assert_eq!(index.get_stats().await?.number_of_documents, 0);

        index.delete().await?;
        Ok(())
    }
}
