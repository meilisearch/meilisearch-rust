use std::io;

use async_trait::async_trait;
use futures_io::AsyncRead;
use serde::{de::DeserializeOwned, Serialize};
use wasm_bindgen_futures::JsFuture;
use wasm_streams::ReadableStream;
use web_sys::{
    js_sys::{self, Function, JsString, Promise, Reflect},
    wasm_bindgen::{JsCast, JsValue},
    AbortController, Request, RequestInit, Response,
};

use super::{client_headers, request_url, verb, HeaderMap, ReqwestClient};
use crate::{
    errors::Error,
    request::{parse_response, HttpClient, Method},
};

/// A WebAssembly HTTP client that streams raw uploads through the browser's Fetch API.
///
/// Pass this to [`Client::new_with_client`](crate::client::Client::new_with_client) and
/// upload with [`Index::add_or_replace_unchecked_payload`](crate::indexes::Index::add_or_replace_unchecked_payload).
/// This client needs a browser with request streaming and readable byte streams, plus
/// an HTTPS upload endpoint that speaks HTTP/2 or HTTP/3. Cross-origin uploads require
/// CORS preflight support. The browser cannot replay a streaming body on redirects.
/// [`ReqwestClient`] can buffer uploads for other endpoints and browsers.
///
/// ```no_run
/// use meilisearch_sdk::{client::Client, reqwest::WasmStreamingClient};
///
/// # async fn upload() -> Result<(), meilisearch_sdk::errors::Error> {
/// let api_key = Some("your-api-key");
/// let transport = WasmStreamingClient::new(api_key)?;
/// let client = Client::new_with_client("https://search.example.com", api_key, transport);
/// client.index("movies")
///     .add_or_replace_unchecked_payload(b"{\"id\":1}\n".as_slice(), "application/x-ndjson", Some("id"))
///     .await?;
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct WasmStreamingClient {
    buffered: ReqwestClient,
    headers: HeaderMap,
}

impl WasmStreamingClient {
    /// Create a client that opts into browser streaming for raw uploads.
    pub fn new(api_key: Option<&str>) -> Result<Self, Error> {
        let headers = client_headers(api_key);
        let buffered = ReqwestClient::with_headers(headers.clone())?;
        Ok(Self { buffered, headers })
    }
}

#[async_trait(?Send)]
impl HttpClient for WasmStreamingClient {
    async fn request<Query, Body, Output>(
        &self,
        url: &str,
        method: Method<Query, Body>,
        expected_status_code: u16,
    ) -> Result<Output, Error>
    where
        Query: Serialize + Send + Sync,
        Body: Serialize + Send + Sync,
        Output: DeserializeOwned + 'static + Send,
    {
        self.buffered
            .request(url, method, expected_status_code)
            .await
    }

    async fn stream_request<
        Query: Serialize + Send + Sync,
        Body: AsyncRead + Send + Sync + 'static,
        Output: DeserializeOwned + 'static,
    >(
        &self,
        url: &str,
        method: Method<Query, Body>,
        content_type: &str,
        expected_status_code: u16,
    ) -> Result<Output, Error> {
        let verb = verb(&method);
        let (query, body) = match method {
            Method::Post { query, body }
            | Method::Patch { query, body }
            | Method::Put { query, body } => (query, body),
            method => {
                return self
                    .buffered
                    .stream_request(url, method, content_type, expected_status_code)
                    .await;
            }
        };
        let url = request_url(url, &query)?;
        let source = js_sys::Object::new();
        Reflect::set(&source, &"type".into(), &"bytes".into()).map_err(fetch_error)?;
        web_sys::ReadableStream::new_with_underlying_source(&source)
            .map_err(|_| unsupported("This browser does not support readable byte streams"))?;

        let stream = ReadableStream::from_async_read(body, 8 * 1024).into_raw();
        let controller = AbortController::new().map_err(fetch_error)?;
        let init = RequestInit::new();
        init.set_method(verb.as_str());
        init.set_body_opt_readable_stream(Some(&stream));
        init.set_signal(Some(&controller.signal()));
        Reflect::set(&init, &"duplex".into(), &"half".into()).map_err(fetch_error)?;
        let request = Request::new_with_str_and_init(&url, &init).map_err(fetch_error)?;
        let headers = request.headers();
        // A browser that coerces the stream to a string assigns a text content type.
        if headers.has("content-type").map_err(fetch_error)? {
            return Err(unsupported(
                "This browser does not support streaming request bodies",
            ));
        }
        for (name, value) in &self.headers {
            let value = value.to_str().map_err(|_| Error::InvalidRequest)?;
            headers.append(name.as_str(), value).map_err(fetch_error)?;
        }
        headers
            .set("content-type", content_type)
            .map_err(fetch_error)?;

        let mut abort_on_drop = AbortOnDrop(Some(controller));
        let (status, text) = fetch(request).await.map_err(fetch_error)?;
        abort_on_drop.0.take();
        let text = if text.is_empty() { "null" } else { &text };
        parse_response(status, expected_status_code, text, url)
    }

    fn is_tokio(&self) -> bool {
        self.buffered.is_tokio()
    }
}

struct AbortOnDrop(Option<AbortController>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        if let Some(controller) = &self.0 {
            controller.abort();
        }
    }
}

async fn fetch(request: Request) -> Result<(u16, String), JsValue> {
    let global = js_sys::global();
    let fetch = Reflect::get(&global, &"fetch".into())?.dyn_into::<Function>()?;
    let pending = fetch.call1(&global, &request)?.dyn_into::<Promise>()?;
    let response = JsFuture::from(pending).await?.dyn_into::<Response>()?;
    let text = JsFuture::from(response.text()?)
        .await?
        .dyn_into::<JsString>()?;
    Ok((response.status(), text.into()))
}

fn unsupported(message: &'static str) -> Error {
    Error::Other(io::Error::new(io::ErrorKind::Unsupported, message).into())
}

fn fetch_error(cause: JsValue) -> Error {
    let message = cause
        .dyn_ref::<js_sys::Error>()
        .map(|error| String::from(error.message()))
        .or_else(|| cause.as_string())
        .unwrap_or_else(|| "Browser Fetch failed".to_string());
    Error::Other(io::Error::other(message).into())
}
