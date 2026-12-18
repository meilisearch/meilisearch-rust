use crate::{
    errors::Error,
    indexes::Index,
    request::{HttpClient, Method},
    task_info::TaskInfo,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq, Eq, Copy)]
#[serde(rename_all = "camelCase")]
pub struct PaginationSetting {
    pub max_total_hits: usize,
}

#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MinWordSizeForTypos {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub one_typo: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub two_typos: Option<u8>,
}

#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct TypoToleranceSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_on_attributes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_on_words: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_word_size_for_typos: Option<MinWordSizeForTypos>,
    /// Deactivate typo tolerance on high entropy words such as numbers
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_on_numbers: Option<bool>,
}

#[derive(Debug, Deserialize, Clone, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FacetSortValue {
    Alpha,
    Count,
}

#[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum PrefixSearchSettings {
    /// Calculate prefix search during indexing.
    /// This is the default behavior
    IndexingTime,

    /// Do not calculate prefix search.
    /// May speed up indexing, but will severely impact search result relevancy
    Disabled,

    /// Any other value that might be added to Meilisearch in the future but that is not supported by this SDK.
    /// If you see one, please open a PR
    #[serde(untagged)]
    Unknown(String),
}

#[derive(Serialize, Deserialize, Default, Debug, Clone, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FacetingSettings {
    /// Maximum number of facet values returned for each facet. Values are sorted in ascending lexicographical order
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_values_per_facet: Option<usize>,
    /// Customize facet order to sort by descending value count (count) or ascending alphanumeric order (alpha)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_facet_values_by: Option<BTreeMap<String, FacetSortValue>>,
}

/// Word position settings.
#[derive(Serialize, Deserialize, Default, Debug, Clone, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WordPositionSettings {
    /// Whether word positions are computed at indexing time. Defaults to `true`.
    ///
    /// Disabling it speeds up indexing, but skips the `wordPosition` ranking rule (also inside
    /// the `attribute` ranking rule) and degrades `exactness`. `None` is sent as `null`, which
    /// resets the value to its default.
    pub enabled: Option<bool>,
}

/// Filterable attribute settings.
///
/// Meilisearch supports a mixed syntax: either a plain attribute name
/// (string) or an object describing patterns and feature flags. This SDK
/// models it with `FilterableAttribute` (untagged enum) and associated
/// settings structs.
#[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FilterFeatureModes {
    pub equality: bool,
    pub comparison: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FilterFeatures {
    pub facet_search: bool,
    pub filter: FilterFeatureModes,
}

#[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FilterableAttributesSettings {
    #[serde(rename = "attributePatterns")]
    pub attribute_patterns: Vec<String>,
    pub features: FilterFeatures,
}

/// A filterable attribute definition, either a plain attribute name or a
/// settings object.
#[derive(Debug, Serialize, Deserialize, Clone, Eq, PartialEq)]
#[serde(untagged)]
pub enum FilterableAttribute {
    Attribute(String),
    Settings(FilterableAttributesSettings),
}

impl From<String> for FilterableAttribute {
    fn from(value: String) -> Self {
        FilterableAttribute::Attribute(value)
    }
}

impl From<&str> for FilterableAttribute {
    fn from(value: &str) -> Self {
        FilterableAttribute::Attribute(value.to_string())
    }
}

#[derive(Serialize, Deserialize, Default, Debug, Clone, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum EmbedderSource {
    #[default]
    UserProvided,
    HuggingFace,
    OpenAi,
    Ollama,
    Rest,
    Composite,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EmbedderDistribution {
    pub mean: f64,
    pub sigma: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Embedder {
    /// The third-party tool that will generate embeddings from documents.
    /// Required when creating an embedder, optional when updating one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<EmbedderSource>,

    /// The URL Meilisearch contacts when querying the embedder
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,

    /// Authentication token Meilisearch should send with each request to the embedder.
    /// If not present, Meilisearch will attempt to read it from environment variables
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,

    /// The model your embedder uses when generating vectors
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,

    /// Model revision hash
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,

    /// Pooling method for Hugging Face embedders
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pooling: Option<String>,

    /// Template defining the data Meilisearch sends to the embedder
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_template: Option<String>,

    /// Maximum allowed size of rendered document template
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_template_max_bytes: Option<usize>,

    /// Number of dimensions in the chosen model.
    /// If not supplied, Meilisearch tries to infer this value
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dimensions: Option<usize>,

    /// Describes the natural distribution of search results.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distribution: Option<EmbedderDistribution>,

    /// A JSON value representing the request Meilisearch makes to the remote embedder
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<serde_json::Value>,

    /// A JSON value representing the response Meilisearch expects from the remote embedder
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response: Option<serde_json::Value>,

    /// Once set to true, irreversibly converts all vector dimensions to 1-bit values
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binary_quantized: Option<bool>,

    /// Configures embedder to vectorize documents during indexing (composite embedders only)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indexing_embedder: Option<Box<Embedder>>,

    /// Configures embedder to vectorize search queries (composite embedders only)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_embedder: Option<Box<Embedder>>,

    /// Configures multimodal embedding generation at indexing time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indexing_fragments: Option<HashMap<String, EmbedderFragment>>,

    /// Configures incoming media fragments for multimodal search queries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_fragments: Option<HashMap<String, EmbedderFragment>>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct EmbedderFragment {
    pub value: serde_json::Value,
}

#[derive(Serialize, Deserialize, Default, Debug, Clone, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LocalizedAttributes {
    pub locales: Vec<String>,
    pub attribute_patterns: Vec<String>,
}

/// Struct representing a set of settings.
///
/// You can build this struct using the builder syntax.
///
/// # Example
///
/// ```
/// # use meilisearch_sdk::settings::Settings;
/// let settings = Settings::new()
///     .with_stop_words(["a", "the", "of"]);
///
/// // OR
///
/// let stop_words: Vec<String> = vec!["a".to_string(), "the".to_string(), "of".to_string()];
/// let mut settings = Settings::new();
/// settings.stop_words = Some(stop_words);
///
/// // OR
///
/// let stop_words: Vec<String> = vec!["a".to_string(), "the".to_string(), "of".to_string()];
/// let settings = Settings {
///     stop_words: Some(stop_words),
///     ..Settings::new()
/// };
/// ```
#[derive(Serialize, Deserialize, Default, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// List of associated words treated similarly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synonyms: Option<HashMap<String, Vec<String>>>,
    /// List of words ignored by Meilisearch when present in search queries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_words: Option<Vec<String>>,
    /// List of [ranking rules](https://www.meilisearch.com/docs/learn/core_concepts/relevancy#order-of-the-rules) sorted by order of importance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ranking_rules: Option<Vec<String>>,
    /// Attributes to use for [filtering](https://www.meilisearch.com/docs/learn/advanced/filtering).
    ///
    /// Supports both plain attribute names and settings objects.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filterable_attributes: Option<Vec<FilterableAttribute>>,
    /// Attributes to sort.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sortable_attributes: Option<Vec<String>>,
    /// Search returns documents with distinct (different) values of the given field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distinct_attribute: Option<Option<String>>,
    /// Fields in which to search for matching query words sorted by order of importance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub searchable_attributes: Option<Vec<String>>,
    /// Fields displayed in the returned documents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub displayed_attributes: Option<Vec<String>>,
    /// Pagination settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pagination: Option<PaginationSetting>,
    /// Faceting settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faceting: Option<FacetingSettings>,
    /// TypoTolerance settings
    #[serde(skip_serializing_if = "Option::is_none")]
    pub typo_tolerance: Option<TypoToleranceSettings>,
    /// Dictionary settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dictionary: Option<Vec<String>>,
    /// Proximity precision settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proximity_precision: Option<String>,
    /// Word position settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_position: Option<WordPositionSettings>,
    /// Embedders translate documents and queries into vector embeddings
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embedders: Option<HashMap<String, Embedder>>,
    /// SearchCutoffMs settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_cutoff_ms: Option<u64>,
    /// Configure strings as custom separator tokens indicating where a word ends and begins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub separator_tokens: Option<Vec<String>>,
    /// Remove tokens from Meilisearch's default [list of word separators](https://www.meilisearch.com/docs/learn/engine/datatypes#string).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub non_separator_tokens: Option<Vec<String>>,
    /// LocalizedAttributes settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub localized_attributes: Option<Vec<LocalizedAttributes>>,
}

#[allow(missing_docs)]
impl Settings {
    /// Create undefined settings.
    #[must_use]
    pub fn new() -> Settings {
        Self::default()
    }

    #[must_use]
    pub fn with_synonyms<S, U, V>(self, synonyms: HashMap<S, U>) -> Settings
    where
        S: AsRef<str>,
        V: AsRef<str>,
        U: IntoIterator<Item = V>,
    {
        Settings {
            synonyms: Some(
                synonyms
                    .into_iter()
                    .map(|(key, value)| {
                        (
                            key.as_ref().to_string(),
                            value.into_iter().map(|v| v.as_ref().to_string()).collect(),
                        )
                    })
                    .collect(),
            ),
            ..self
        }
    }

    #[must_use]
    pub fn with_stop_words(
        self,
        stop_words: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Settings {
        Settings {
            stop_words: Some(
                stop_words
                    .into_iter()
                    .map(|v| v.as_ref().to_string())
                    .collect(),
            ),
            ..self
        }
    }

    #[must_use]
    pub fn with_pagination(self, pagination_settings: PaginationSetting) -> Settings {
        Settings {
            pagination: Some(pagination_settings),
            ..self
        }
    }

    #[must_use]
    pub fn with_typo_tolerance(self, typo_tolerance_settings: TypoToleranceSettings) -> Settings {
        Settings {
            typo_tolerance: Some(typo_tolerance_settings),
            ..self
        }
    }

    #[must_use]
    pub fn with_ranking_rules(
        self,
        ranking_rules: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Settings {
        Settings {
            ranking_rules: Some(
                ranking_rules
                    .into_iter()
                    .map(|v| v.as_ref().to_string())
                    .collect(),
            ),
            ..self
        }
    }

    #[must_use]
    pub fn with_filterable_attributes(
        self,
        filterable_attributes: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Settings {
        Settings {
            // Legacy helper accepting a list of attribute names.
            filterable_attributes: Some(
                filterable_attributes
                    .into_iter()
                    .map(|v| FilterableAttribute::Attribute(v.as_ref().to_string()))
                    .collect(),
            ),
            ..self
        }
    }

    /// Set filterable attributes using mixed syntax.
    #[must_use]
    pub fn with_filterable_attributes_advanced(
        self,
        filterable_attributes: impl IntoIterator<Item = FilterableAttribute>,
    ) -> Settings {
        Settings {
            filterable_attributes: Some(filterable_attributes.into_iter().collect()),
            ..self
        }
    }

    #[must_use]
    pub fn with_sortable_attributes(
        self,
        sortable_attributes: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Settings {
        Settings {
            sortable_attributes: Some(
                sortable_attributes
                    .into_iter()
                    .map(|v| v.as_ref().to_string())
                    .collect(),
            ),
            ..self
        }
    }

    #[must_use]
    pub fn with_distinct_attribute(self, distinct_attribute: Option<impl AsRef<str>>) -> Settings {
        Settings {
            distinct_attribute: Some(
                distinct_attribute.map(|distinct| distinct.as_ref().to_string()),
            ),
            ..self
        }
    }

    #[must_use]
    pub fn with_searchable_attributes(
        self,
        searchable_attributes: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Settings {
        Settings {
            searchable_attributes: Some(
                searchable_attributes
                    .into_iter()
                    .map(|v| v.as_ref().to_string())
                    .collect(),
            ),
            ..self
        }
    }

    #[must_use]
    pub fn with_displayed_attributes(
        self,
        displayed_attributes: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Settings {
        Settings {
            displayed_attributes: Some(
                displayed_attributes
                    .into_iter()
                    .map(|v| v.as_ref().to_string())
                    .collect(),
            ),
            ..self
        }
    }

    #[must_use]
    pub fn with_faceting(self, faceting: FacetingSettings) -> Settings {
        Settings {
            faceting: Some(faceting),
            ..self
        }
    }

    #[must_use]
    pub fn with_max_values_per_facet(mut self, max_values_per_facet: usize) -> Settings {
        let mut faceting = self.faceting.take().unwrap_or_default();
        faceting.max_values_per_facet = Some(max_values_per_facet);
        Settings {
            faceting: Some(faceting),
            ..self
        }
    }

    #[must_use]
    pub fn with_sort_facet_values_by(
        mut self,
        sort_facet_values_by: BTreeMap<String, FacetSortValue>,
    ) -> Settings {
        let mut faceting = self.faceting.take().unwrap_or_default();
        faceting.sort_facet_values_by = Some(sort_facet_values_by);
        Settings {
            faceting: Some(faceting),
            ..self
        }
    }

    #[must_use]
    pub fn with_dictionary(
        self,
        dictionary: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Settings {
        Settings {
            dictionary: Some(
                dictionary
                    .into_iter()
                    .map(|v| v.as_ref().to_string())
                    .collect(),
            ),
            ..self
        }
    }

    pub fn with_proximity_precision(self, proximity_precision: impl AsRef<str>) -> Settings {
        Settings {
            proximity_precision: Some(proximity_precision.as_ref().to_string()),
            ..self
        }
    }

    /// Set the word position settings of the [Index].
    #[must_use]
    pub fn with_word_position(self, word_position: WordPositionSettings) -> Settings {
        Settings {
            word_position: Some(word_position),
            ..self
        }
    }

    /// Set the [embedders](https://www.meilisearch.com/docs/learn/vector_search) of the [Index].
    #[must_use]
    pub fn with_embedders<S>(self, embedders: HashMap<S, Embedder>) -> Settings
    where
        S: Into<String>,
    {
        Settings {
            embedders: Some(
                embedders
                    .into_iter()
                    .map(|(key, value)| (key.into(), value))
                    .collect(),
            ),
            ..self
        }
    }

    pub fn with_search_cutoff(self, search_cutoff_ms: u64) -> Settings {
        Settings {
            search_cutoff_ms: Some(search_cutoff_ms),
            ..self
        }
    }

    #[must_use]
    pub fn with_separation_tokens(
        self,
        separator_tokens: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Settings {
        Settings {
            separator_tokens: Some(
                separator_tokens
                    .into_iter()
                    .map(|v| v.as_ref().to_string())
                    .collect(),
            ),
            ..self
        }
    }

    #[must_use]
    pub fn with_non_separation_tokens(
        self,
        non_separator_tokens: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Settings {
        Settings {
            non_separator_tokens: Some(
                non_separator_tokens
                    .into_iter()
                    .map(|v| v.as_ref().to_string())
                    .collect(),
            ),
            ..self
        }
    }

    #[must_use]
    pub fn with_localized_attributes(
        self,
        localized_attributes: impl IntoIterator<Item = LocalizedAttributes>,
    ) -> Settings {
        Settings {
            localized_attributes: Some(localized_attributes.into_iter().collect()),
            ..self
        }
    }
}

impl<Http: HttpClient> Index<Http> {
    /// Get [Settings] of the [Index].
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
    /// # client.create_index("get_settings", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_settings");
    ///
    /// let settings = index.get_settings().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_settings(&self) -> Result<Settings, Error> {
        self.client
            .http_client
            .request::<(), (), Settings>(
                &format!("{}/indexes/{}/settings", self.client.host, self.uid),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [synonyms](https://www.meilisearch.com/docs/reference/api/settings#get-synonyms) of the [Index].
    ///
    /// # Example
    ///
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_synonyms", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_synonyms");
    ///
    /// let synonyms = index.get_synonyms().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_synonyms(&self) -> Result<HashMap<String, Vec<String>>, Error> {
        self.client
            .http_client
            .request::<(), (), HashMap<String, Vec<String>>>(
                &format!(
                    "{}/indexes/{}/settings/synonyms",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [pagination](https://www.meilisearch.com/docs/reference/api/settings#pagination) of the [Index].
    ///
    /// # Example
    ///
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_pagination", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_pagination");
    ///
    /// let pagination = index.get_pagination().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_pagination(&self) -> Result<PaginationSetting, Error> {
        self.client
            .http_client
            .request::<(), (), PaginationSetting>(
                &format!(
                    "{}/indexes/{}/settings/pagination",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [stop-words](https://www.meilisearch.com/docs/reference/api/settings#stop-words) of the [Index].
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
    /// # client.create_index("get_stop_words", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_stop_words");
    ///
    /// let stop_words = index.get_stop_words().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_stop_words(&self) -> Result<Vec<String>, Error> {
        self.client
            .http_client
            .request::<(), (), Vec<String>>(
                &format!(
                    "{}/indexes/{}/settings/stop-words",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [ranking rules](https://www.meilisearch.com/docs/reference/api/settings#ranking-rules) of the [Index].
    ///
    /// # Example
    ///
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_ranking_rules", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_ranking_rules");
    ///
    /// let ranking_rules = index.get_ranking_rules().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_ranking_rules(&self) -> Result<Vec<String>, Error> {
        self.client
            .http_client
            .request::<(), (), Vec<String>>(
                &format!(
                    "{}/indexes/{}/settings/ranking-rules",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [filterable attributes](https://www.meilisearch.com/docs/reference/api/settings#filterable-attributes) of the [Index].
    ///
    /// # Example
    ///
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_filterable_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_filterable_attributes");
    ///
    /// let filterable_attributes = index.get_filterable_attributes().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_filterable_attributes(&self) -> Result<Vec<String>, Error> {
        self.client
            .http_client
            .request::<(), (), Vec<String>>(
                &format!(
                    "{}/indexes/{}/settings/filterable-attributes",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get filterable attributes using mixed syntax.
    ///
    /// Returns a list that can contain plain attribute names (strings) and/or
    /// settings objects.
    pub async fn get_filterable_attributes_advanced(
        &self,
    ) -> Result<Vec<FilterableAttribute>, Error> {
        self.client
            .http_client
            .request::<(), (), Vec<FilterableAttribute>>(
                &format!(
                    "{}/indexes/{}/settings/filterable-attributes",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [sortable attributes](https://www.meilisearch.com/docs/reference/api/settings#sortable-attributes) of the [Index].
    ///
    /// # Example
    ///
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_sortable_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_sortable_attributes");
    ///
    /// let sortable_attributes = index.get_sortable_attributes().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_sortable_attributes(&self) -> Result<Vec<String>, Error> {
        self.client
            .http_client
            .request::<(), (), Vec<String>>(
                &format!(
                    "{}/indexes/{}/settings/sortable-attributes",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get the [distinct attribute](https://www.meilisearch.com/docs/reference/api/settings#distinct-attribute) of the [Index].
    ///
    /// # Example
    ///
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_distinct_attribute", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_distinct_attribute");
    ///
    /// let distinct_attribute = index.get_distinct_attribute().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_distinct_attribute(&self) -> Result<Option<String>, Error> {
        self.client
            .http_client
            .request::<(), (), Option<String>>(
                &format!(
                    "{}/indexes/{}/settings/distinct-attribute",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [searchable attributes](https://www.meilisearch.com/docs/reference/api/settings#searchable-attributes) of the [Index].
    ///
    /// # Example
    ///
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_searchable_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_searchable_attributes");
    ///
    /// let searchable_attributes = index.get_searchable_attributes().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_searchable_attributes(&self) -> Result<Vec<String>, Error> {
        self.client
            .http_client
            .request::<(), (), Vec<String>>(
                &format!(
                    "{}/indexes/{}/settings/searchable-attributes",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [displayed attributes](https://www.meilisearch.com/docs/reference/api/settings#displayed-attributes) of the [Index].
    ///
    /// # Example
    ///
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_displayed_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_displayed_attributes");
    ///
    /// let displayed_attributes = index.get_displayed_attributes().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_displayed_attributes(&self) -> Result<Vec<String>, Error> {
        self.client
            .http_client
            .request::<(), (), Vec<String>>(
                &format!(
                    "{}/indexes/{}/settings/displayed-attributes",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [faceting](https://www.meilisearch.com/docs/reference/api/settings#faceting) settings of the [Index].
    ///
    /// # Example
    ///
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_faceting", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_faceting");
    ///
    /// let faceting = index.get_faceting().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_faceting(&self) -> Result<FacetingSettings, Error> {
        self.client
            .http_client
            .request::<(), (), FacetingSettings>(
                &format!(
                    "{}/indexes/{}/settings/faceting",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [dictionary](https://www.meilisearch.com/docs/reference/api/settings#dictionary) of the [Index].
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
    /// # client.create_index("get_dictionary", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_dictionary");
    ///
    /// let dictionary = index.get_dictionary().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_dictionary(&self) -> Result<Vec<String>, Error> {
        self.client
            .http_client
            .request::<(), (), Vec<String>>(
                &format!(
                    "{}/indexes/{}/settings/dictionary",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [proximity_precision](https://www.meilisearch.com/docs/reference/api/settings#proximity-precision) of the [Index].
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
    /// # client.create_index("get_proximity_precision", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_proximity_precision");
    ///
    /// let proximity_precision = index.get_proximity_precision().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_proximity_precision(&self) -> Result<String, Error> {
        self.client
            .http_client
            .request::<(), (), String>(
                &format!(
                    "{}/indexes/{}/settings/proximity-precision",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [word position settings](https://www.meilisearch.com/docs/reference/api/settings/update-wordposition) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::WordPositionSettings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_word_position", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_word_position");
    ///
    /// let word_position = index.get_word_position().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_word_position(&self) -> Result<WordPositionSettings, Error> {
        self.client
            .http_client
            .request::<(), (), WordPositionSettings>(
                &format!(
                    "{}/indexes/{}/settings/word-position",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [facet-search settings](https://www.meilisearch.com/docs/reference/api/settings#facet-search) of the [Index].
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
    /// # client.create_index("get_facet_search", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_facet_search");
    ///
    /// let facet_search = index.get_facet_search().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_facet_search(&self) -> Result<bool, Error> {
        self.client
            .http_client
            .request::<(), (), bool>(
                &format!(
                    "{}/indexes/{}/settings/facet-search",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [prefix-search settings](https://www.meilisearch.com/docs/reference/api/settings#prefix-search) of the [Index].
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
    /// # client.create_index("get_prefix_search", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_prefix_search");
    ///
    /// let prefix_search = index.get_prefix_search().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_prefix_search(&self) -> Result<PrefixSearchSettings, Error> {
        self.client
            .http_client
            .request::<(), (), PrefixSearchSettings>(
                &format!(
                    "{}/indexes/{}/settings/prefix-search",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [typo tolerance](https://www.meilisearch.com/docs/reference/api/settings#typo-tolerance) of the [Index].
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_typo_tolerance", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_typo_tolerance");
    ///
    /// let typo_tolerance = index.get_typo_tolerance().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_typo_tolerance(&self) -> Result<TypoToleranceSettings, Error> {
        self.client
            .http_client
            .request::<(), (), TypoToleranceSettings>(
                &format!(
                    "{}/indexes/{}/settings/typo-tolerance",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [embedders](https://www.meilisearch.com/docs/learn/vector_search) of the [Index].
    ///
    /// ```
    /// # use std::collections::HashMap;
    /// # use std::string::String;
    /// # use meilisearch_sdk::{indexes::*,settings::Embedder,settings::EmbedderSource,settings::Settings,client::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_embedders", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_embedders");
    /// #
    /// # let t = index.set_embedders(&HashMap::from([(
    /// #         String::from("default"),
    /// #         Embedder {
    /// #             source: Some(EmbedderSource::UserProvided),
    /// #             dimensions: Some(1),
    /// #             ..Embedder::default()
    /// #         }
    /// #     )])).await.unwrap();
    /// # t.wait_for_completion(&client, None, None).await.unwrap();
    /// let embedders = index.get_embedders().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_embedders(&self) -> Result<HashMap<String, Embedder>, Error> {
        self.client
            .http_client
            .request::<(), (), Option<HashMap<String, Embedder>>>(
                &format!(
                    "{}/indexes/{}/settings/embedders",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
            .map(|r| r.unwrap_or_default())
    }

    /// Set [embedders](https://www.meilisearch.com/docs/learn/vector_search) of the [Index].
    ///
    /// ```
    /// # use std::collections::HashMap;
    /// # use std::string::String;
    /// # use meilisearch_sdk::{indexes::*,settings::Embedder,settings::EmbedderSource,settings::Settings,client::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_embedders", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("set_embedders");
    /// #
    /// let t = index.set_embedders(&HashMap::from([(
    ///         String::from("default"),
    ///         Embedder {
    ///             source: Some(EmbedderSource::UserProvided),
    ///             dimensions: Some(1),
    ///             ..Embedder::default()
    ///         }
    ///     )])).await.unwrap();
    /// # t.wait_for_completion(&client, None, None).await.unwrap();
    /// # let embedders = index.get_embedders().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_embedders(
        &self,
        embedders: &HashMap<String, Embedder>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &HashMap<String, Embedder>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/embedders",
                    self.client.host, self.uid
                ),
                Method::Patch {
                    query: (),
                    body: embedders,
                },
                202,
            )
            .await
    }

    /// Get [search cutoff](https://www.meilisearch.com/docs/reference/api/settings#search-cutoff) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_search_cutoff_ms", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("get_search_cutoff_ms");
    ///
    /// let task = index.get_search_cutoff_ms().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_search_cutoff_ms(&self) -> Result<Option<u64>, Error> {
        self.client
            .http_client
            .request::<(), (), Option<u64>>(
                &format!(
                    "{}/indexes/{}/settings/search-cutoff-ms",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [separator token](https://www.meilisearch.com/docs/reference/api/settings#separator-tokens) of the [Index].
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_separator_tokens", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_separator_tokens");
    ///
    /// let separator_tokens = index.get_separator_tokens().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_separator_tokens(&self) -> Result<Vec<String>, Error> {
        self.client
            .http_client
            .request::<(), (), Vec<String>>(
                &format!(
                    "{}/indexes/{}/settings/separator-tokens",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [non separator token](https://www.meilisearch.com/docs/reference/api/settings#non-separator-tokens) of the [Index].
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_non_separator_tokens", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_non_separator_tokens");
    ///
    /// let non_separator_tokens = index.get_non_separator_tokens().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_non_separator_tokens(&self) -> Result<Vec<String>, Error> {
        self.client
            .http_client
            .request::<(), (), Vec<String>>(
                &format!(
                    "{}/indexes/{}/settings/non-separator-tokens",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Get [localized attributes](https://www.meilisearch.com/docs/reference/api/settings#localized-attributes-object) settings of the [Index].
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::LocalizedAttributes};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("get_localized_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("get_localized_attributes");
    ///
    /// let localized_attributes = index.get_localized_attributes().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn get_localized_attributes(
        &self,
    ) -> Result<Option<Vec<LocalizedAttributes>>, Error> {
        self.client
            .http_client
            .request::<(), (), Option<Vec<LocalizedAttributes>>>(
                &format!(
                    "{}/indexes/{}/settings/localized-attributes",
                    self.client.host, self.uid
                ),
                Method::Get { query: () },
                200,
            )
            .await
    }

    /// Update [settings](../settings/struct.Settings) of the [Index].
    ///
    /// Updates in the settings are partial. This means that any parameters corresponding to a `None` value will be left unchanged.
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_settings", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_settings");
    ///
    /// let stop_words = vec![String::from("a"), String::from("the"), String::from("of")];
    /// let settings = Settings::new()
    ///     .with_stop_words(stop_words.clone())
    ///     .with_pagination(PaginationSetting {max_total_hits: 100}
    /// );
    ///
    /// let task = index.set_settings(&settings).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_settings(&self, settings: &Settings) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &Settings, TaskInfo>(
                &format!("{}/indexes/{}/settings", self.client.host, self.uid),
                Method::Patch {
                    query: (),
                    body: settings,
                },
                202,
            )
            .await
    }

    /// Update [synonyms](https://www.meilisearch.com/docs/reference/api/settings#synonyms) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_synonyms", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_synonyms");
    ///
    /// let mut synonyms = std::collections::HashMap::new();
    /// synonyms.insert(String::from("wolverine"), vec![String::from("xmen"), String::from("logan")]);
    /// synonyms.insert(String::from("logan"), vec![String::from("xmen"), String::from("wolverine")]);
    /// synonyms.insert(String::from("wow"), vec![String::from("world of warcraft")]);
    ///
    /// let task = index.set_synonyms(&synonyms).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_synonyms(
        &self,
        synonyms: &HashMap<String, Vec<String>>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &HashMap<String, Vec<String>>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/synonyms",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: synonyms,
                },
                202,
            )
            .await
    }

    /// Update [pagination](https://www.meilisearch.com/docs/reference/api/settings#pagination) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::*};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_pagination", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_pagination");
    ///
    /// let pagination = PaginationSetting {max_total_hits:100};
    /// let task = index.set_pagination(pagination).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_pagination(&self, pagination: PaginationSetting) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &PaginationSetting, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/pagination",
                    self.client.host, self.uid
                ),
                Method::Patch {
                    query: (),
                    body: &pagination,
                },
                202,
            )
            .await
    }

    /// Update [stop-words](https://www.meilisearch.com/docs/reference/api/settings#stop-words) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_stop_words", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_stop_words");
    ///
    /// let stop_words = ["the", "of", "to"];
    /// let task = index.set_stop_words(&stop_words).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_stop_words(
        &self,
        stop_words: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), Vec<String>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/stop-words",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: stop_words
                        .into_iter()
                        .map(|v| v.as_ref().to_string())
                        .collect(),
                },
                202,
            )
            .await
    }

    /// Update [ranking rules](https://www.meilisearch.com/docs/reference/api/settings#ranking-rules) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_ranking_rules", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_ranking_rules");
    ///
    /// let ranking_rules = [
    ///     "words",
    ///     "typo",
    ///     "proximity",
    ///     "attribute",
    ///     "sort",
    ///     "exactness",
    ///     "release_date:asc",
    ///     "rank:desc",
    /// ];
    /// let task = index.set_ranking_rules(ranking_rules).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_ranking_rules(
        &self,
        ranking_rules: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), Vec<String>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/ranking-rules",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: ranking_rules
                        .into_iter()
                        .map(|v| v.as_ref().to_string())
                        .collect(),
                },
                202,
            )
            .await
    }

    /// Update [filterable attributes](https://www.meilisearch.com/docs/reference/api/settings#filterable-attributes) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_filterable_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_filterable_attributes");
    ///
    /// let filterable_attributes = ["genre", "director"];
    /// let task = index.set_filterable_attributes(&filterable_attributes).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_filterable_attributes(
        &self,
        filterable_attributes: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<TaskInfo, Error> {
        // Backward-compatible helper: accept a list of attribute names.
        self.client
            .http_client
            .request::<(), Vec<FilterableAttribute>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/filterable-attributes",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: filterable_attributes
                        .into_iter()
                        .map(|v| FilterableAttribute::Attribute(v.as_ref().to_string()))
                        .collect(),
                },
                202,
            )
            .await
    }

    /// Update filterable attributes using mixed syntax.
    pub async fn set_filterable_attributes_advanced(
        &self,
        filterable_attributes: impl IntoIterator<Item = FilterableAttribute>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), Vec<FilterableAttribute>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/filterable-attributes",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: filterable_attributes.into_iter().collect(),
                },
                202,
            )
            .await
    }

    /// Update [sortable attributes](https://www.meilisearch.com/docs/reference/api/settings#sortable-attributes) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_sortable_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_sortable_attributes");
    ///
    /// let sortable_attributes = ["genre", "director"];
    /// let task = index.set_sortable_attributes(&sortable_attributes).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_sortable_attributes(
        &self,
        sortable_attributes: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), Vec<String>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/sortable-attributes",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: sortable_attributes
                        .into_iter()
                        .map(|v| v.as_ref().to_string())
                        .collect(),
                },
                202,
            )
            .await
    }

    /// Update the [distinct attribute](https://www.meilisearch.com/docs/reference/api/settings#distinct-attribute) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_distinct_attribute", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_distinct_attribute");
    ///
    /// let task = index.set_distinct_attribute("movie_id").await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_distinct_attribute(
        &self,
        distinct_attribute: impl AsRef<str>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), String, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/distinct-attribute",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: distinct_attribute.as_ref().to_string(),
                },
                202,
            )
            .await
    }

    /// Update [searchable attributes](https://www.meilisearch.com/docs/reference/api/settings#searchable-attributes) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_searchable_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_searchable_attributes");
    ///
    /// let task = index.set_searchable_attributes(["title", "description", "uid"]).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_searchable_attributes(
        &self,
        searchable_attributes: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), Vec<String>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/searchable-attributes",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: searchable_attributes
                        .into_iter()
                        .map(|v| v.as_ref().to_string())
                        .collect(),
                },
                202,
            )
            .await
    }

    /// Update [displayed attributes](https://www.meilisearch.com/docs/reference/api/settings#displayed-attributes) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_displayed_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_displayed_attributes");
    ///
    /// let task = index.set_displayed_attributes(["title", "description", "release_date", "rank", "poster"]).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_displayed_attributes(
        &self,
        displayed_attributes: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), Vec<String>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/displayed-attributes",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: displayed_attributes
                        .into_iter()
                        .map(|v| v.as_ref().to_string())
                        .collect(),
                },
                202,
            )
            .await
    }

    /// Update [faceting](https://www.meilisearch.com/docs/reference/api/settings#faceting) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings, settings::FacetingSettings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_faceting", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_faceting");
    ///
    /// let mut faceting = FacetingSettings {
    ///     max_values_per_facet: Some(12),
    ///     sort_facet_values_by: None,
    /// };
    ///
    /// let task = index.set_faceting(&faceting).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_faceting(&self, faceting: &FacetingSettings) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &FacetingSettings, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/faceting",
                    self.client.host, self.uid
                ),
                Method::Patch {
                    query: (),
                    body: faceting,
                },
                202,
            )
            .await
    }

    /// Update [dictionary](https://www.meilisearch.com/docs/reference/api/settings#dictionary) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_dictionary", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_dictionary");
    ///
    /// let task = index.set_dictionary(["J. K.", "J. R. R."]).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_dictionary(
        &self,
        dictionary: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), Vec<String>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/dictionary",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: dictionary
                        .into_iter()
                        .map(|v| v.as_ref().to_string())
                        .collect(),
                },
                202,
            )
            .await
    }

    /// Update [typo tolerance](https://www.meilisearch.com/docs/reference/api/settings#typo-tolerance) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings, settings::{TypoToleranceSettings, MinWordSizeForTypos}};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_typo_tolerance", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_typo_tolerance");
    ///
    /// let typo_tolerance = TypoToleranceSettings{
    ///     enabled: Some(true),
    ///     disable_on_attributes: Some(vec!["title".to_string()]),
    ///     disable_on_words: Some(vec![]),
    ///     min_word_size_for_typos: Some(MinWordSizeForTypos::default()),
    ///     ..Default::default()
    /// };
    ///
    /// let task = index.set_typo_tolerance(&typo_tolerance).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_typo_tolerance(
        &self,
        typo_tolerance: &TypoToleranceSettings,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &TypoToleranceSettings, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/typo-tolerance",
                    self.client.host, self.uid
                ),
                Method::Patch {
                    query: (),
                    body: typo_tolerance,
                },
                202,
            )
            .await
    }

    /// Update [separator tokens](https://www.meilisearch.com/docs/reference/api/settings#separator-tokens) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings, settings::{TypoToleranceSettings, MinWordSizeForTypos}};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_separator_tokens", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_separator_tokens");
    ///
    /// let separator_token: Vec<String> = vec!["@".to_string(), "#".to_string()];
    ///
    /// let task = index.set_separator_tokens(&separator_token).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_separator_tokens(
        &self,
        separator_token: &Vec<String>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &Vec<String>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/separator-tokens",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: separator_token,
                },
                202,
            )
            .await
    }

    /// Update [non separator tokens](https://www.meilisearch.com/docs/reference/api/settings#non-separator-tokens) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings, settings::{TypoToleranceSettings, MinWordSizeForTypos}};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_non_separator_tokens", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_non_separator_tokens");
    ///
    /// let non_separator_token: Vec<String> = vec!["@".to_string(), "#".to_string()];
    ///
    /// let task = index.set_non_separator_tokens(&non_separator_token).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_non_separator_tokens(
        &self,
        non_separator_token: &Vec<String>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &Vec<String>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/non-separator-tokens",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: non_separator_token,
                },
                202,
            )
            .await
    }

    /// Update [proximity-precision](https://www.meilisearch.com/docs/reference/api/settings#proximity-precision) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_proximity_precision", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_proximity_precision");
    ///
    /// let task = index.set_proximity_precision("byWord".to_string()).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_proximity_precision(
        &self,
        proximity_precision: String,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), String, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/proximity-precision",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: proximity_precision,
                },
                202,
            )
            .await
    }

    /// Update [word position settings](https://www.meilisearch.com/docs/reference/api/settings/update-wordposition) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::WordPositionSettings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_word_position", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("set_word_position");
    ///
    /// let word_position = WordPositionSettings {
    ///     enabled: Some(false),
    /// };
    /// let task = index.set_word_position(&word_position).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_word_position(
        &self,
        word_position: &WordPositionSettings,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &WordPositionSettings, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/word-position",
                    self.client.host, self.uid
                ),
                Method::Patch {
                    query: (),
                    body: word_position,
                },
                202,
            )
            .await
    }

    /// Update [facet-search settings](https://www.meilisearch.com/docs/reference/api/settings#facet-search) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_facet_search", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_facet_search");
    ///
    /// let task = index.set_facet_search(false).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_facet_search(&self, facet_search: bool) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), bool, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/facet-search",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: facet_search,
                },
                202,
            )
            .await
    }

    /// update [prefix-search settings](https://www.meilisearch.com/docs/reference/api/settings#prefix-search) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::{Settings, PrefixSearchSettings}};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_prefix_search", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_prefix_search");
    ///
    /// let task = index.set_prefix_search(PrefixSearchSettings::Disabled).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_prefix_search(
        &self,
        prefix_search: PrefixSearchSettings,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), PrefixSearchSettings, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/prefix-search",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: prefix_search,
                },
                202,
            )
            .await
    }

    /// Update [search cutoff](https://www.meilisearch.com/docs/reference/api/settings#search-cutoff) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("update_search_cutoff_ms", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("update_search_cutoff_ms");
    ///
    /// let task = index.set_search_cutoff_ms(Some(150)).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_search_cutoff_ms(&self, ms: Option<u64>) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), Option<u64>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/search-cutoff-ms",
                    self.client.host, self.uid
                ),
                Method::Put {
                    body: ms,
                    query: (),
                },
                202,
            )
            .await
    }

    /// Update [localized attributes](https://www.meilisearch.com/docs/reference/api/settings#localized-attributes-object) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings, settings::{LocalizedAttributes}};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("set_localized_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("set_localized_attributes");
    ///
    /// let localized_attributes = vec![LocalizedAttributes {
    ///     locales: vec!["jpn".to_string()],
    ///     attribute_patterns: vec!["*_ja".to_string()],
    /// }];
    ///
    /// let task = index.set_localized_attributes(&localized_attributes).await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn set_localized_attributes(
        &self,
        localized_attributes: &Vec<LocalizedAttributes>,
    ) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), &Vec<LocalizedAttributes>, TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/localized-attributes",
                    self.client.host, self.uid
                ),
                Method::Put {
                    query: (),
                    body: localized_attributes,
                },
                202,
            )
            .await
    }

    /// Reset [Settings] of the [Index].
    ///
    /// All settings will be reset to their [default value](https://www.meilisearch.com/docs/reference/api/settings#reset-settings).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_settings", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_settings");
    ///
    /// let task = index.reset_settings().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_settings(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!("{}/indexes/{}/settings", self.client.host, self.uid),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [synonyms](https://www.meilisearch.com/docs/reference/api/settings#synonyms) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_synonyms", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_synonyms");
    ///
    /// let task = index.reset_synonyms().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_synonyms(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/synonyms",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [pagination](https://www.meilisearch.com/docs/learn/configuration/settings#pagination) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_pagination", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_pagination");
    ///
    /// let task = index.reset_pagination().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_pagination(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/pagination",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }
    /// Reset [stop-words](https://www.meilisearch.com/docs/reference/api/settings#stop-words) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_stop_words", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_stop_words");
    ///
    /// let task = index.reset_stop_words().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_stop_words(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/stop-words",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [ranking rules](https://www.meilisearch.com/docs/learn/core_concepts/relevancy#ranking-rules) of the [Index] to default value.
    ///
    /// **Default value: `["words", "typo", "proximity", "attribute", "sort", "exactness"]`.**
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_ranking_rules", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_ranking_rules");
    ///
    /// let task = index.reset_ranking_rules().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_ranking_rules(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/ranking-rules",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [filterable attributes](https://www.meilisearch.com/docs/reference/api/settings#filterable-attributes) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_filterable_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_filterable_attributes");
    ///
    /// let task = index.reset_filterable_attributes().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_filterable_attributes(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/filterable-attributes",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [sortable attributes](https://www.meilisearch.com/docs/reference/api/settings#sortable-attributes) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_sortable_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_sortable_attributes");
    ///
    /// let task = index.reset_sortable_attributes().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_sortable_attributes(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/sortable-attributes",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset the [distinct attribute](https://www.meilisearch.com/docs/reference/api/settings#distinct-attribute) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_distinct_attribute", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_distinct_attribute");
    ///
    /// let task = index.reset_distinct_attribute().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_distinct_attribute(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/distinct-attribute",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [searchable attributes](https://www.meilisearch.com/docs/reference/api/settings#searchable-attributes) of
    /// the [Index] (enable all attributes).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_searchable_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_searchable_attributes");
    ///
    /// let task = index.reset_searchable_attributes().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_searchable_attributes(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/searchable-attributes",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [displayed attributes](https://www.meilisearch.com/docs/reference/api/settings#displayed-attributes) of the [Index] (enable all attributes).
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_displayed_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_displayed_attributes");
    ///
    /// let task = index.reset_displayed_attributes().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_displayed_attributes(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/displayed-attributes",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [faceting](https://www.meilisearch.com/docs/reference/api/settings#faceting) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_faceting", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_faceting");
    ///
    /// let task = index.reset_faceting().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_faceting(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/faceting",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [dictionary](https://www.meilisearch.com/docs/reference/api/settings#dictionary) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_dictionary", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_dictionary");
    ///
    /// let task = index.reset_dictionary().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_dictionary(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/dictionary",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [typo tolerance](https://www.meilisearch.com/docs/reference/api/settings#typo-tolerance) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_typo_tolerance", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_typo_tolerance");
    ///
    /// let task = index.reset_typo_tolerance().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_typo_tolerance(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/typo-tolerance",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [proximity precision](https://www.meilisearch.com/docs/reference/api/settings#proximity-precision) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_proximity_precision", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_proximity_precision");
    ///
    /// let task = index.reset_proximity_precision().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_proximity_precision(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/proximity-precision",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [word position settings](https://www.meilisearch.com/docs/reference/api/settings/update-wordposition) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::WordPositionSettings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_word_position", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("reset_word_position");
    ///
    /// let task = index.reset_word_position().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_word_position(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/word-position",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [embedders](https://www.meilisearch.com/docs/learn/vector_search) of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// # let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_embedders", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_embedders");
    ///
    /// let task = index.reset_embedders().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_embedders(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/embedders",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [facet-search settings](https://www.meilisearch.com/docs/reference/api/settings#facet-search) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_facet_search", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_facet_search");
    ///
    /// let task = index.reset_facet_search().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_facet_search(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/facet-search",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [prefix-search settings](https://www.meilisearch.com/docs/reference/api/settings#prefix-search) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_prefix_search", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_prefix_search");
    ///
    /// let task = index.reset_prefix_search().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_prefix_search(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/prefix-search",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [search cutoff](https://www.meilisearch.com/docs/reference/api/settings#search-cutoff) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_search_cutoff_ms", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_search_cutoff_ms");
    ///
    /// let task = index.reset_search_cutoff_ms().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_search_cutoff_ms(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/search-cutoff-ms",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [search cutoff](https://www.meilisearch.com/docs/reference/api/settings#search-cutoff) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_separator_tokens", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_separator_tokens");
    ///
    /// let task = index.reset_separator_tokens().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_separator_tokens(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/separator-tokens",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [non separator tokens](https://www.meilisearch.com/docs/reference/api/settings#non-separator-tokens) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_non_separator_tokens", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let mut index = client.index("reset_non_separator_tokens");
    ///
    /// let task = index.reset_non_separator_tokens().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_non_separator_tokens(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/non-separator-tokens",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }

    /// Reset [localized attributes](https://www.meilisearch.com/docs/reference/api/settings#localized-attributes-object) settings of the [Index].
    ///
    /// # Example
    ///
    /// ```
    /// # use meilisearch_sdk::{client::*, indexes::*, settings::Settings};
    /// #
    /// # let MEILISEARCH_URL = option_env!("MEILISEARCH_URL").unwrap_or("http://localhost:7700");
    /// # let MEILISEARCH_API_KEY = option_env!("MEILISEARCH_API_KEY").unwrap_or("masterKey");
    /// #
    /// # tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
    /// let client = Client::new(MEILISEARCH_URL, Some(MEILISEARCH_API_KEY)).unwrap();
    /// # client.create_index("reset_localized_attributes", None).await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// let index = client.index("reset_localized_attributes");
    ///
    /// let task = index.reset_localized_attributes().await.unwrap();
    /// # index.delete().await.unwrap().wait_for_completion(&client, None, None).await.unwrap();
    /// # });
    /// ```
    pub async fn reset_localized_attributes(&self) -> Result<TaskInfo, Error> {
        self.client
            .http_client
            .request::<(), (), TaskInfo>(
                &format!(
                    "{}/indexes/{}/settings/localized-attributes",
                    self.client.host, self.uid
                ),
                Method::Delete { query: () },
                202,
            )
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::client::*;
    use meilisearch_test_macro::meilisearch_test;
    use serde_json::{json, to_string};

    #[test]
    fn test_settings_with_filterable_attributes_advanced_builder() {
        let attrs = vec![
            FilterableAttribute::from("author"),
            FilterableAttribute::Settings(FilterableAttributesSettings {
                attribute_patterns: vec!["genre".to_string()],
                features: FilterFeatures {
                    facet_search: true,
                    filter: FilterFeatureModes {
                        equality: true,
                        comparison: false,
                    },
                },
            }),
        ];

        let settings = Settings::new().with_filterable_attributes_advanced(attrs.clone());
        assert_eq!(settings.filterable_attributes, Some(attrs));
    }

    #[meilisearch_test]
    async fn test_set_filterable_attributes_advanced_request_body() -> Result<(), Error> {
        let mut s = mockito::Server::new_async().await;
        let mock_server_url = s.url();
        let client = Client::new(mock_server_url, Some("masterKey")).unwrap();

        let index = client.index("test_filterable");

        let payload = vec![
            FilterableAttribute::from("author"),
            FilterableAttribute::Settings(FilterableAttributesSettings {
                attribute_patterns: vec!["genre".to_string()],
                features: FilterFeatures {
                    facet_search: true,
                    filter: FilterFeatureModes {
                        equality: true,
                        comparison: false,
                    },
                },
            }),
        ];

        let expected_body = to_string(&payload).unwrap();
        let path = "/indexes/test_filterable/settings/filterable-attributes";
        let mock_res = s
            .mock("PUT", path)
            .match_header("content-type", "application/json")
            .match_body(expected_body.as_str())
            .with_status(202)
            .create_async()
            .await;

        let _ = index.set_filterable_attributes_advanced(payload).await;
        mock_res.assert_async().await;
        Ok(())
    }

    #[meilisearch_test]
    async fn test_get_filterable_attributes_advanced_response() -> Result<(), Error> {
        let mut s = mockito::Server::new_async().await;
        let mock_server_url = s.url();
        let client = Client::new(mock_server_url, Some("masterKey")).unwrap();
        let index = client.index("test_filterable");

        let body = json!([
            "author",
            {
                "attributePatterns": ["genre"],
                "features": {
                    "facetSearch": true,
                    "filter": { "equality": true, "comparison": false }
                }
            }
        ]);

        let path = "/indexes/test_filterable/settings/filterable-attributes";
        let mock_res = s
            .mock("GET", path)
            .with_status(200)
            .with_body(body.to_string())
            .create_async()
            .await;

        let attrs = index.get_filterable_attributes_advanced().await.unwrap();
        mock_res.assert_async().await;

        assert_eq!(
            attrs,
            vec![
                FilterableAttribute::Attribute("author".to_string()),
                FilterableAttribute::Settings(FilterableAttributesSettings {
                    attribute_patterns: vec!["genre".to_string()],
                    features: FilterFeatures {
                        facet_search: true,
                        filter: FilterFeatureModes {
                            equality: true,
                            comparison: false,
                        },
                    },
                }),
            ]
        );

        Ok(())
    }

    #[meilisearch_test]
    async fn test_set_faceting_settings(client: Client, index: Index) {
        let settings = Settings::new().with_max_values_per_facet(5);

        let task_info = index.set_settings(&settings).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_faceting().await.unwrap();

        let mut expected_facet_sort_setting = BTreeMap::new();
        expected_facet_sort_setting.insert("*".to_string(), FacetSortValue::Alpha);
        let expected_faceting = FacetingSettings {
            max_values_per_facet: Some(5),
            sort_facet_values_by: Some(expected_facet_sort_setting),
        };

        assert_eq!(expected_faceting, res);
    }

    #[meilisearch_test]
    async fn test_set_faceting_settings_with_sort_values(client: Client, index: Index) {
        let mut req_facet_sort_setting = BTreeMap::new();
        req_facet_sort_setting.insert("genres".to_string(), FacetSortValue::Count);
        let req_faceting = FacetingSettings {
            max_values_per_facet: Some(5),
            sort_facet_values_by: Some(req_facet_sort_setting),
        };
        let settings = Settings::new().with_faceting(req_faceting.clone());

        let task_info = index.set_settings(&settings).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_faceting().await.unwrap();

        let mut expected_facet_sort_setting = BTreeMap::new();
        expected_facet_sort_setting.insert("*".to_string(), FacetSortValue::Alpha);
        expected_facet_sort_setting.insert("genres".to_string(), FacetSortValue::Count);
        let expected_faceting = FacetingSettings {
            max_values_per_facet: req_faceting.max_values_per_facet,
            sort_facet_values_by: Some(expected_facet_sort_setting),
        };

        assert_eq!(expected_faceting, res);
    }

    #[meilisearch_test]
    async fn test_get_faceting(index: Index) {
        let req_faceting = FacetingSettings {
            max_values_per_facet: Some(100),
            sort_facet_values_by: None,
        };

        let res = index.get_faceting().await.unwrap();

        let mut expected_facet_sort_setting = BTreeMap::new();
        expected_facet_sort_setting.insert("*".to_string(), FacetSortValue::Alpha);
        let expected_faceting = FacetingSettings {
            max_values_per_facet: req_faceting.max_values_per_facet,
            sort_facet_values_by: Some(expected_facet_sort_setting),
        };

        assert_eq!(expected_faceting, res);
    }

    #[meilisearch_test]
    async fn test_get_embedders(index: Index) {
        let res = index.get_embedders().await.unwrap();

        assert_eq!(HashMap::new(), res);
    }

    #[meilisearch_test]
    async fn test_set_faceting(client: Client, index: Index) {
        let req_faceting = FacetingSettings {
            max_values_per_facet: Some(5),
            sort_facet_values_by: None,
        };
        let task_info = index.set_faceting(&req_faceting).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_faceting().await.unwrap();

        let mut expected_facet_sort_setting = BTreeMap::new();
        expected_facet_sort_setting.insert("*".to_string(), FacetSortValue::Alpha);
        let expected_faceting = FacetingSettings {
            max_values_per_facet: req_faceting.max_values_per_facet,
            sort_facet_values_by: Some(expected_facet_sort_setting),
        };

        assert_eq!(expected_faceting, res);
    }

    #[meilisearch_test]
    async fn test_set_faceting_with_sort_values(client: Client, index: Index) {
        let mut req_facet_sort_setting = BTreeMap::new();
        req_facet_sort_setting.insert("genres".to_string(), FacetSortValue::Count);
        let req_faceting = FacetingSettings {
            max_values_per_facet: Some(5),
            sort_facet_values_by: Some(req_facet_sort_setting),
        };
        let task_info = index.set_faceting(&req_faceting).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_faceting().await.unwrap();

        let mut expected_facet_sort_setting = BTreeMap::new();
        expected_facet_sort_setting.insert("*".to_string(), FacetSortValue::Alpha);
        expected_facet_sort_setting.insert("genres".to_string(), FacetSortValue::Count);
        let expected_faceting = FacetingSettings {
            max_values_per_facet: req_faceting.max_values_per_facet,
            sort_facet_values_by: Some(expected_facet_sort_setting),
        };

        assert_eq!(expected_faceting, res);
    }

    #[meilisearch_test]
    async fn test_reset_faceting(client: Client, index: Index) {
        let task_info = index.reset_faceting().await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();
        let req_faceting = FacetingSettings {
            max_values_per_facet: Some(100),
            sort_facet_values_by: None,
        };

        let res = index.get_faceting().await.unwrap();

        let mut expected_facet_sort_setting = BTreeMap::new();
        expected_facet_sort_setting.insert("*".to_string(), FacetSortValue::Alpha);
        let expected_faceting = FacetingSettings {
            max_values_per_facet: req_faceting.max_values_per_facet,
            sort_facet_values_by: Some(expected_facet_sort_setting),
        };

        assert_eq!(expected_faceting, res);
    }

    #[meilisearch_test]
    async fn test_reset_embedders(client: Client, index: Index) {
        let task_info = index.reset_embedders().await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_embedders().await.unwrap();

        assert_eq!(HashMap::new(), res);
    }

    #[meilisearch_test]
    async fn test_get_dictionary(index: Index) {
        let dictionary: Vec<String> = vec![];

        let res = index.get_dictionary().await.unwrap();

        assert_eq!(dictionary, res);
    }

    #[meilisearch_test]
    async fn test_set_dictionary(client: Client, index: Index) {
        let dictionary: Vec<&str> = vec!["J. K.", "J. R. R."];
        let task_info = index.set_dictionary(&dictionary).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_dictionary().await.unwrap();

        assert_eq!(dictionary, res);
    }

    #[meilisearch_test]
    async fn test_set_empty_dictionary(client: Client, index: Index) {
        let dictionary: Vec<&str> = vec![];
        let task_info = index.set_dictionary(&dictionary).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_dictionary().await.unwrap();

        assert_eq!(dictionary, res);
    }

    #[meilisearch_test]
    async fn test_reset_dictionary(client: Client, index: Index) {
        let dictionary: Vec<&str> = vec![];
        let task_info = index.reset_dictionary().await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_dictionary().await.unwrap();

        assert_eq!(dictionary, res);
    }

    #[meilisearch_test]
    async fn test_get_pagination(index: Index) {
        let pagination = PaginationSetting {
            max_total_hits: 1000,
        };

        let res = index.get_pagination().await.unwrap();

        assert_eq!(pagination, res);
    }

    #[meilisearch_test]
    async fn test_set_pagination(index: Index) {
        let pagination = PaginationSetting { max_total_hits: 11 };
        let task = index.set_pagination(pagination).await.unwrap();
        index.wait_for_task(task, None, None).await.unwrap();

        let res = index.get_pagination().await.unwrap();

        assert_eq!(pagination, res);
    }

    #[meilisearch_test]
    async fn test_reset_pagination(index: Index) {
        let pagination = PaginationSetting { max_total_hits: 10 };
        let default = PaginationSetting {
            max_total_hits: 1000,
        };

        let task = index.set_pagination(pagination).await.unwrap();
        index.wait_for_task(task, None, None).await.unwrap();

        let reset_task = index.reset_pagination().await.unwrap();
        index.wait_for_task(reset_task, None, None).await.unwrap();

        let res = index.get_pagination().await.unwrap();

        assert_eq!(default, res);
    }

    #[meilisearch_test]
    async fn test_get_typo_tolerance(index: Index) {
        let expected = TypoToleranceSettings {
            enabled: Some(true),
            disable_on_attributes: Some(vec![]),
            disable_on_words: Some(vec![]),
            min_word_size_for_typos: Some(MinWordSizeForTypos {
                one_typo: Some(5),
                two_typos: Some(9),
            }),
            // The server may return `false` explicitly for this new setting
            disable_on_numbers: Some(false),
        };

        let res = index.get_typo_tolerance().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_set_typo_tolerance(client: Client, index: Index) {
        let expected = TypoToleranceSettings {
            enabled: Some(true),
            disable_on_attributes: Some(vec!["title".to_string()]),
            disable_on_words: Some(vec![]),
            min_word_size_for_typos: Some(MinWordSizeForTypos {
                one_typo: Some(5),
                two_typos: Some(9),
            }),
            disable_on_numbers: Some(false),
        };

        let typo_tolerance = TypoToleranceSettings {
            disable_on_attributes: Some(vec!["title".to_string()]),
            ..Default::default()
        };

        let task_info = index.set_typo_tolerance(&typo_tolerance).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_typo_tolerance().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_reset_typo_tolerance(index: Index) {
        let expected = TypoToleranceSettings {
            enabled: Some(true),
            disable_on_attributes: Some(vec![]),
            disable_on_words: Some(vec![]),
            min_word_size_for_typos: Some(MinWordSizeForTypos {
                one_typo: Some(5),
                two_typos: Some(9),
            }),
            disable_on_numbers: Some(false),
        };

        let typo_tolerance = TypoToleranceSettings {
            disable_on_attributes: Some(vec!["title".to_string()]),
            ..Default::default()
        };

        let task = index.set_typo_tolerance(&typo_tolerance).await.unwrap();
        index.wait_for_task(task, None, None).await.unwrap();

        let reset_task = index.reset_typo_tolerance().await.unwrap();
        index.wait_for_task(reset_task, None, None).await.unwrap();

        let default = index.get_typo_tolerance().await.unwrap();

        assert_eq!(expected, default);
    }

    #[meilisearch_test]
    async fn test_set_disable_on_numbers(client: Client, index: Index) {
        // Set disable_on_numbers to true
        let typo_tolerance = TypoToleranceSettings {
            disable_on_numbers: Some(true),
            ..Default::default()
        };

        let task_info = index.set_typo_tolerance(&typo_tolerance).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        // Fetch and assert it is set
        let res = index.get_typo_tolerance().await.unwrap();
        assert_eq!(res.disable_on_numbers, Some(true));

        // Reset and ensure it goes back to default false
        let reset_task = index.reset_typo_tolerance().await.unwrap();
        client.wait_for_task(reset_task, None, None).await.unwrap();
        let default = index.get_typo_tolerance().await.unwrap();
        assert_eq!(default.disable_on_numbers, Some(false));
    }

    #[test]
    fn typo_tolerance_does_not_serialize_unset_fields() {
        let typo_tolerance = TypoToleranceSettings {
            disable_on_attributes: Some(vec!["title".to_string()]),
            min_word_size_for_typos: Some(MinWordSizeForTypos {
                one_typo: Some(4),
                two_typos: None,
            }),
            ..Default::default()
        };

        assert_eq!(
            serde_json::to_value(&typo_tolerance).unwrap(),
            json!({ "disableOnAttributes": ["title"], "minWordSizeForTypos": { "oneTypo": 4 } })
        );
    }

    #[meilisearch_test]
    async fn test_set_typo_tolerance_keeps_unset_fields(client: Client, index: Index) {
        let typo_tolerance = TypoToleranceSettings {
            disable_on_words: Some(vec!["shrek".to_string()]),
            min_word_size_for_typos: Some(MinWordSizeForTypos {
                one_typo: Some(4),
                two_typos: Some(10),
            }),
            ..Default::default()
        };
        let task_info = index.set_typo_tolerance(&typo_tolerance).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let typo_tolerance = TypoToleranceSettings {
            disable_on_attributes: Some(vec!["title".to_string()]),
            min_word_size_for_typos: Some(MinWordSizeForTypos {
                one_typo: Some(3),
                two_typos: None,
            }),
            ..Default::default()
        };
        let task_info = index.set_typo_tolerance(&typo_tolerance).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_typo_tolerance().await.unwrap();
        assert_eq!(res.disable_on_attributes, Some(vec!["title".to_string()]));
        assert_eq!(res.disable_on_words, Some(vec!["shrek".to_string()]));
        assert_eq!(
            res.min_word_size_for_typos,
            Some(MinWordSizeForTypos {
                one_typo: Some(3),
                two_typos: Some(10),
            })
        );
    }

    #[test]
    fn sort_facet_values_by_does_not_serialize_max_values_per_facet() {
        let settings = Settings::new().with_sort_facet_values_by(BTreeMap::from([(
            "genres".to_string(),
            FacetSortValue::Count,
        )]));

        assert_eq!(
            serde_json::to_value(&settings).unwrap(),
            json!({ "faceting": { "sortFacetValuesBy": { "genres": "count" } } })
        );
    }

    #[meilisearch_test]
    async fn test_set_sort_facet_values_by_keeps_max_values_per_facet(
        client: Client,
        index: Index,
    ) {
        let task_info = index
            .set_settings(&Settings::new().with_max_values_per_facet(5))
            .await
            .unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let settings = Settings::new().with_sort_facet_values_by(BTreeMap::from([(
            "genres".to_string(),
            FacetSortValue::Count,
        )]));
        let task_info = index.set_settings(&settings).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_faceting().await.unwrap();
        assert_eq!(res.max_values_per_facet, Some(5));
        assert_eq!(
            res.sort_facet_values_by,
            Some(BTreeMap::from([
                ("*".to_string(), FacetSortValue::Alpha),
                ("genres".to_string(), FacetSortValue::Count),
            ]))
        );
    }

    #[meilisearch_test]
    async fn test_get_proximity_precision(index: Index) {
        let expected = "byWord".to_string();

        let res = index.get_proximity_precision().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_set_proximity_precision(client: Client, index: Index) {
        let expected = "byAttribute".to_string();

        let task_info = index
            .set_proximity_precision("byAttribute".to_string())
            .await
            .unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_proximity_precision().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_set_embedder_settings(client: Client, index: Index) {
        let custom_embedder = Embedder {
            source: Some(EmbedderSource::UserProvided),
            dimensions: Some(2),
            ..Default::default()
        };
        let embedders = HashMap::from([("default".into(), custom_embedder)]);

        let task_info = index.set_embedders(&embedders).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_embedders().await.unwrap();

        assert_eq!(embedders, res);
    }

    #[test]
    fn embedder_without_source_serializes() {
        let embedder = Embedder {
            binary_quantized: Some(true),
            ..Default::default()
        };

        assert_eq!(
            serde_json::to_value(&embedder).unwrap(),
            json!({ "binaryQuantized": true })
        );
    }

    #[meilisearch_test]
    async fn test_update_embedder_without_source(client: Client, index: Index) {
        let embedder = Embedder {
            source: Some(EmbedderSource::UserProvided),
            dimensions: Some(2),
            ..Default::default()
        };
        let task_info = index
            .set_embedders(&HashMap::from([("default".to_string(), embedder)]))
            .await
            .unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let update = Embedder {
            binary_quantized: Some(true),
            ..Default::default()
        };
        let task_info = index
            .set_embedders(&HashMap::from([("default".to_string(), update)]))
            .await
            .unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_embedders().await.unwrap();
        let embedder = &res["default"];
        assert_eq!(embedder.source, Some(EmbedderSource::UserProvided));
        assert_eq!(embedder.dimensions, Some(2));
        assert_eq!(embedder.binary_quantized, Some(true));
    }

    #[test]
    fn embedder_with_fragments_serializes() {
        let embedder = Embedder {
            source: Some(EmbedderSource::Rest),
            url: Some(String::from("https://example.com/embeddings")),
            indexing_fragments: Some(HashMap::from([(
                String::from("default"),
                EmbedderFragment {
                    value: json!({
                        "content": [
                            { "type": "text", "text": "{{ doc.description }}" }
                        ]
                    }),
                },
            )])),
            search_fragments: Some(HashMap::from([(
                String::from("default"),
                EmbedderFragment {
                    value: json!({
                        "content": [
                            { "type": "text", "text": "{{ query.q }}" }
                        ]
                    }),
                },
            )])),
            request: Some(json!({
                "input": [
                    "{{fragment}}",
                    "{{..}}"
                ],
                "model": "example-model"
            })),
            response: Some(json!({
                "data": [
                    {
                        "embedding": "{{embedding}}"
                    },
                    "{{..}}"
                ]
            })),
            ..Default::default()
        };

        let serialized = serde_json::to_value(&embedder).unwrap();

        assert_eq!(
            serialized
                .get("indexingFragments")
                .and_then(|value| value.get("default"))
                .and_then(|value| value.get("value"))
                .and_then(|value| value.get("content"))
                .and_then(|value| value.get(0))
                .and_then(|value| value.get("text")),
            Some(&json!("{{ doc.description }}"))
        );

        assert_eq!(
            serialized
                .get("searchFragments")
                .and_then(|value| value.get("default"))
                .and_then(|value| value.get("value"))
                .and_then(|value| value.get("content"))
                .and_then(|value| value.get(0))
                .and_then(|value| value.get("text")),
            Some(&json!("{{ query.q }}"))
        );

        assert_eq!(
            serialized.get("request"),
            Some(&json!({
                "input": ["{{fragment}}", "{{..}}"],
                "model": "example-model"
            }))
        );

        assert_eq!(
            serialized.get("response"),
            Some(&json!({
                "data": [
                    { "embedding": "{{embedding}}" },
                    "{{..}}"
                ]
            }))
        );
    }

    #[meilisearch_test]
    async fn test_reset_proximity_precision(index: Index) {
        let expected = "byWord".to_string();

        let task = index
            .set_proximity_precision("byAttribute".to_string())
            .await
            .unwrap();
        index.wait_for_task(task, None, None).await.unwrap();

        let reset_task = index.reset_proximity_precision().await.unwrap();
        index.wait_for_task(reset_task, None, None).await.unwrap();

        let default = index.get_proximity_precision().await.unwrap();

        assert_eq!(expected, default);
    }

    #[meilisearch_test]
    async fn test_get_word_position(index: Index) {
        let expected = WordPositionSettings {
            enabled: Some(true),
        };

        let res = index.get_word_position().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_set_and_reset_word_position(client: Client, index: Index) {
        let disabled = WordPositionSettings {
            enabled: Some(false),
        };

        let task_info = index.set_word_position(&disabled).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();
        assert_eq!(disabled, index.get_word_position().await.unwrap());

        let task_info = index.reset_word_position().await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();
        let res = index.get_word_position().await.unwrap();
        assert_eq!(Some(true), res.enabled);
    }

    #[meilisearch_test]
    async fn test_set_and_reset_word_position_in_settings(client: Client, index: Index) {
        let disabled = WordPositionSettings {
            enabled: Some(false),
        };
        let settings = Settings::new().with_word_position(disabled.clone());

        let task_info = index.set_settings(&settings).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();
        let res = index.get_settings().await.unwrap();
        assert_eq!(Some(disabled), res.word_position);

        let task_info = index.reset_settings().await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();
        let res = index.get_settings().await.unwrap();
        assert_eq!(
            Some(true),
            res.word_position.and_then(|setting| setting.enabled)
        );
    }

    #[meilisearch_test]
    async fn test_get_facet_search(index: Index) {
        let expected = true;

        let res = index.get_facet_search().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_set_facet_search(client: Client, index: Index) {
        let expected = false;

        let task_info = index.set_facet_search(false).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_facet_search().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_reset_facet_search(index: Index) {
        let expected = true;

        let task = index.set_facet_search(false).await.unwrap();
        index.wait_for_task(task, None, None).await.unwrap();

        let reset_task = index.reset_facet_search().await.unwrap();
        index.wait_for_task(reset_task, None, None).await.unwrap();

        let default = index.get_facet_search().await.unwrap();

        assert_eq!(expected, default);
    }

    #[meilisearch_test]
    async fn test_get_prefix_search(index: Index) {
        let expected = PrefixSearchSettings::IndexingTime;

        let res = index.get_prefix_search().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_set_prefix_search(client: Client, index: Index) {
        let expected = PrefixSearchSettings::Disabled;

        let task_info = index
            .set_prefix_search(PrefixSearchSettings::Disabled)
            .await
            .unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_prefix_search().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_reset_prefix_search(index: Index) {
        let expected = PrefixSearchSettings::IndexingTime;

        let task = index
            .set_prefix_search(PrefixSearchSettings::Disabled)
            .await
            .unwrap();
        index.wait_for_task(task, None, None).await.unwrap();

        let reset_task = index.reset_prefix_search().await.unwrap();
        index.wait_for_task(reset_task, None, None).await.unwrap();

        let default = index.get_prefix_search().await.unwrap();

        assert_eq!(expected, default);
    }

    #[meilisearch_test]
    async fn test_get_search_cutoff_ms(index: Index) {
        let expected = None;

        let res = index.get_search_cutoff_ms().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_set_search_cutoff_ms(client: Client, index: Index) {
        let expected = Some(150);

        let task_info = index.set_search_cutoff_ms(Some(150)).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_search_cutoff_ms().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_get_separator_tokens(index: Index) {
        let separator: Vec<&str> = vec![];
        let res = index.get_separator_tokens().await.unwrap();

        assert_eq!(separator, res);
    }

    #[meilisearch_test]
    async fn test_set_separator_tokens(client: Client, index: Index) {
        let expected: Vec<String> = vec!["#".to_string(), "@".to_string()];

        let task_info = index.set_separator_tokens(&expected).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_separator_tokens().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_reset_search_cutoff_ms(index: Index) {
        let expected = None;

        let task = index.set_search_cutoff_ms(Some(150)).await.unwrap();
        index.wait_for_task(task, None, None).await.unwrap();

        let reset_task = index.reset_search_cutoff_ms().await.unwrap();
        index.wait_for_task(reset_task, None, None).await.unwrap();

        let default = index.get_search_cutoff_ms().await.unwrap();

        assert_eq!(expected, default);
    }

    #[meilisearch_test]
    async fn test_reset_separator_tokens(client: Client, index: Index) {
        let separator: Vec<&str> = vec![];
        let task_info = index.reset_separator_tokens().await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_dictionary().await.unwrap();
        assert_eq!(separator, res);
    }

    #[meilisearch_test]
    async fn test_get_non_separator_tokens(index: Index) {
        let separator: Vec<&str> = vec![];
        let res = index.get_non_separator_tokens().await.unwrap();

        assert_eq!(separator, res);
    }

    #[meilisearch_test]
    async fn test_set_non_separator_tokens(client: Client, index: Index) {
        let expected: Vec<String> = vec!["#".to_string(), "@".to_string()];

        let task_info = index.set_non_separator_tokens(&expected).await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_non_separator_tokens().await.unwrap();

        assert_eq!(expected, res);
    }

    #[meilisearch_test]
    async fn test_reset_non_separator_tokens(client: Client, index: Index) {
        let separator: Vec<&str> = vec![];
        let task_info = index.reset_non_separator_tokens().await.unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_dictionary().await.unwrap();
        assert_eq!(separator, res);
    }

    #[meilisearch_test]
    async fn test_get_localized_attributes(index: Index) {
        let res = index.get_localized_attributes().await.unwrap();
        assert_eq!(None, res);
    }

    #[meilisearch_test]
    async fn test_set_localized_attributes(client: Client, index: Index) {
        let localized_attributes = vec![LocalizedAttributes {
            locales: vec!["jpn".to_string()],
            attribute_patterns: vec!["*_ja".to_string()],
        }];
        let task_info = index
            .set_localized_attributes(&localized_attributes)
            .await
            .unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let res = index.get_localized_attributes().await.unwrap();
        assert_eq!(Some(localized_attributes), res);
    }

    #[meilisearch_test]
    async fn test_reset_localized_attributes(client: Client, index: Index) {
        let localized_attributes = vec![LocalizedAttributes {
            locales: vec!["jpn".to_string()],
            attribute_patterns: vec!["*_ja".to_string()],
        }];
        let task_info = index
            .set_localized_attributes(&localized_attributes)
            .await
            .unwrap();
        client.wait_for_task(task_info, None, None).await.unwrap();

        let reset_task = index.reset_localized_attributes().await.unwrap();
        client.wait_for_task(reset_task, None, None).await.unwrap();

        let res = index.get_localized_attributes().await.unwrap();
        assert_eq!(None, res);
    }
}
