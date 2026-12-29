use crate::errors::Error;
use std::time::Duration;

#[derive(Debug, Copy, Clone)]
pub(crate) enum SleepBackend {
    #[cfg(all(not(target_arch = "wasm32"), feature = "reqwest"))]
    Tokio,
    #[cfg(not(target_arch = "wasm32"))]
    Thread,
    #[cfg(target_arch = "wasm32")]
    Javascript,
}

impl SleepBackend {
    pub(crate) fn infer(is_tokio: bool) -> Self {
        #[cfg(all(not(target_arch = "wasm32"), feature = "reqwest"))]
        if is_tokio {
            return Self::Tokio;
        }
        #[cfg(any(target_arch = "wasm32", not(feature = "reqwest")))]
        let _ = is_tokio;

        #[cfg(not(target_arch = "wasm32"))]
        return Self::Thread;

        #[cfg(target_arch = "wasm32")]
        return Self::Javascript;
    }

    pub(crate) async fn sleep(self, interval: Duration) {
        match self {
            #[cfg(all(not(target_arch = "wasm32"), feature = "reqwest"))]
            Self::Tokio => {
                tokio::time::sleep(interval).await;
            }
            #[cfg(not(target_arch = "wasm32"))]
            Self::Thread => {
                let (sender, receiver) = futures_channel::oneshot::channel::<()>();
                std::thread::spawn(move || {
                    std::thread::sleep(interval);
                    let _ = sender.send(());
                });
                let _ = receiver.await;
            }
            #[cfg(target_arch = "wasm32")]
            Self::Javascript => {
                use std::convert::TryInto;
                use wasm_bindgen_futures::JsFuture;

                JsFuture::from(web_sys::js_sys::Promise::new(&mut |yes, _| {
                    web_sys::window()
                        .unwrap()
                        .set_timeout_with_callback_and_timeout_and_arguments_0(
                            &yes,
                            interval.as_millis().try_into().unwrap(),
                        )
                        .unwrap();
                }))
                .await
                .unwrap();
            }
        }
    }
}

/// Percent-encodes a value used as one URL path segment or one query value.
///
/// An identifier that contains `/`, `?`, `#` or `%` must not change the route of the request.
/// `.` and `..` are rejected: URL parsers resolve them as dot segments, also when they are encoded.
pub(crate) fn encode_path(segment: &str) -> Result<String, Error> {
    if segment == "." || segment == ".." {
        return Err(Error::Other(
            format!("`{segment}` is not a valid identifier").into(),
        ));
    }
    let mut encoded = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    Ok(encoded)
}

#[cfg(test)]
mod test {
    use super::*;
    use meilisearch_test_macro::meilisearch_test;

    #[cfg(all(not(target_arch = "wasm32"), feature = "reqwest"))]
    #[meilisearch_test]
    async fn sleep_tokio() {
        let sleep_duration = Duration::from_millis(10);
        let now = std::time::Instant::now();

        SleepBackend::Tokio.sleep(sleep_duration).await;

        assert!(now.elapsed() >= sleep_duration);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[meilisearch_test]
    async fn sleep_thread() {
        let sleep_duration = Duration::from_millis(10);
        let now = std::time::Instant::now();

        SleepBackend::Thread.sleep(sleep_duration).await;

        assert!(now.elapsed() >= sleep_duration);
    }

    #[cfg(target_arch = "wasm32")]
    #[meilisearch_test]
    async fn sleep_javascript() {
        let sleep_duration = Duration::from_millis(10);
        let now = std::time::Instant::now();

        SleepBackend::Javascript.sleep(sleep_duration).await;

        assert!(now.elapsed() >= sleep_duration);
    }

    #[test]
    fn encode_path_keeps_identifier_in_one_segment() {
        assert_eq!(encode_path("movies_1-a.b~").unwrap(), "movies_1-a.b~");
        assert_eq!(encode_path("../../keys/x").unwrap(), "..%2F..%2Fkeys%2Fx");
        assert_eq!(
            encode_path("a?b#c%d\\e é").unwrap(),
            "a%3Fb%23c%25d%5Ce%20%C3%A9"
        );
        assert!(encode_path(".").is_err());
        assert!(encode_path("..").is_err());
    }
}
