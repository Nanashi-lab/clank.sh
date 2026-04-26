use crate::types::ApiError;
use async_trait::async_trait;
use bytes::Bytes;
use futures::Stream;
use std::collections::HashMap;
use std::pin::Pin;

cfg_if::cfg_if! {
    if #[cfg(not(target_family = "wasm"))] {
        pub mod native;
    } else {
        pub mod wasm;
    }
}

/// An HTTP request to send to an AI provider API.
#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub url: String,
    pub method: String,
    pub headers: HashMap<String, String>,
    pub body: Option<Vec<u8>>,
}

/// A streaming HTTP response from an AI provider API.
pub struct HttpResponse {
    pub status: u16,
    pub body: Pin<Box<dyn Stream<Item = Result<Bytes, ApiError>> + Send>>,
}

/// Platform-abstracted HTTP client for AI API communication.
#[async_trait]
pub trait HttpClient: Send + Sync {
    /// Send a request and return a streaming response.
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ApiError>;
}

/// Create a platform-appropriate HTTP client.
///
/// On native targets, returns a reqwest-backed client.
/// On wasm32 targets, returns a wasi:http-backed client.
pub fn create_http_client() -> Box<dyn HttpClient> {
    cfg_if::cfg_if! {
        if #[cfg(not(target_family = "wasm"))] {
            Box::new(native::ReqwestHttpClient::new())
        } else {
            Box::new(wasm::WasiHttpClient::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_request_construction() {
        let mut headers = HashMap::new();
        headers.insert("content-type".to_string(), "application/json".to_string());

        let req = HttpRequest {
            url: "https://api.anthropic.com/v1/messages".to_string(),
            method: "POST".to_string(),
            headers,
            body: Some(b"{}".to_vec()),
        };

        assert_eq!(req.method, "POST");
        assert_eq!(req.headers["content-type"], "application/json");
        assert!(req.body.is_some());
    }

    #[test]
    fn create_http_client_returns_client() {
        let client = create_http_client();
        // Just verify it compiles and doesn't panic.
        let _ = client;
    }
}
