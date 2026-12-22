#![cfg(target_arch = "wasm32")]

use std::{
    io,
    pin::Pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    task::{Context, Poll},
};

use futures_io::AsyncRead;
use meilisearch_sdk::{client::Client, reqwest::WasmStreamingClient};
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use web_sys::js_sys::Function;

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen(inline_js = r#"
export function observeUpload(release) {
    const fetch = globalThis.fetch;
    globalThis.fetch = async request => {
        const reader = request.body.getReader();
        const first = await reader.read();
        if (new TextDecoder().decode(first.value) !== '{"id":1}\n') {
            throw new Error('wrong first chunk');
        }
        release();
        const second = await reader.read();
        if (new TextDecoder().decode(second.value) !== '{"id":2}\n' || !(await reader.read()).done) {
            throw new Error('wrong remaining body');
        }
        if (request.headers.get('content-type') !== 'application/x-ndjson') {
            throw new Error('wrong content type');
        }
        return new Response(JSON.stringify({ taskUid: 42, status: 'enqueued',
            indexUid: 'test', type: 'documentAdditionOrUpdate', enqueuedAt: '2026-01-01T00:00:00Z' }),
            { status: 202 });
    };
    return () => { globalThis.fetch = fetch; };
}
"#)]
extern "C" {
    #[wasm_bindgen(js_name = observeUpload)]
    fn observe_upload(release: &Function) -> Function;
}

struct Upload {
    offset: usize,
    first_received: Arc<AtomicBool>,
}

impl AsyncRead for Upload {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        let first = b"{\"id\":1}\n";
        let second = b"{\"id\":2}\n";
        let remaining = if self.offset < first.len() {
            &first[self.offset..]
        } else if self.first_received.load(Ordering::Relaxed) {
            &second[self.offset - first.len()..]
        } else {
            return Poll::Ready(Err(io::Error::other(
                "body was buffered before Fetch consumed it",
            )));
        };
        let len = remaining.len().min(buf.len());
        buf[..len].copy_from_slice(&remaining[..len]);
        self.offset += len;
        Poll::Ready(Ok(len))
    }
}

#[wasm_bindgen_test]
async fn sends_the_first_chunk_before_reading_the_rest() {
    let first_received = Arc::new(AtomicBool::new(false));
    let signal = first_received.clone();
    let release = Closure::<dyn Fn()>::new(move || signal.store(true, Ordering::Relaxed));
    let restore = observe_upload(release.as_ref().unchecked_ref());
    let transport = WasmStreamingClient::new(None).unwrap();
    let client = Client::new_with_client("https://example.invalid", None::<&str>, transport);
    let body = Upload {
        offset: 0,
        first_received,
    };
    let result = client
        .index("test")
        .add_or_replace_unchecked_payload(body, "application/x-ndjson", None)
        .await;
    restore.call0(&JsValue::UNDEFINED).unwrap();
    assert_eq!(result.unwrap().get_task_uid(), 42);
}
