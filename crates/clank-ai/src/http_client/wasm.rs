use async_trait::async_trait;
use bytes::Bytes;
use futures::stream;

use super::{HttpClient, HttpRequest, HttpResponse};
use crate::types::ApiError;

/// HTTP client backed by wasi-http-client for wasm32-wasip2 targets.
///
/// Note: wasi:http streaming body support varies by runtime (wasmtime).
/// This implementation reads the response body and streams it as chunks.
/// If the runtime supports true incremental streaming, the data will arrive
/// progressively. Otherwise, it may buffer the entire response first.
pub struct WasiHttpClient;

impl WasiHttpClient {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl HttpClient for WasiHttpClient {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ApiError> {
        let method = match request.method.as_str() {
            "GET" => wasi_http_client::Method::Get,
            "POST" => wasi_http_client::Method::Post,
            "PUT" => wasi_http_client::Method::Put,
            "DELETE" => wasi_http_client::Method::Delete,
            "PATCH" => wasi_http_client::Method::Patch,
            "HEAD" => wasi_http_client::Method::Head,
            "OPTIONS" => wasi_http_client::Method::Options,
            other => wasi_http_client::Method::Other(other.to_string()),
        };

        let mut builder = wasi_http_client::Client::new().request(method, &request.url);

        for (key, value) in &request.headers {
            builder = builder.header(key.as_str(), value.as_str());
        }

        if let Some(body) = &request.body {
            builder = builder.body(body);
        }

        let response = builder.send().map_err(|e| ApiError::HttpError {
            status: 0,
            message: format!("wasi:http error: {e}"),
        })?;

        let status = response.status();
        let body_bytes = response
            .body()
            .map_err(|e| ApiError::StreamError(format!("wasi:http body error: {e}")))?;

        // Stream the response body as a single chunk.
        // wasi:http may not support true incremental streaming.
        let chunk = Bytes::from(body_bytes);
        let body_stream = stream::once(async move { Ok(chunk) });

        Ok(HttpResponse {
            status,
            body: Box::pin(body_stream),
        })
    }
}

impl Default for WasiHttpClient {
    fn default() -> Self {
        Self::new()
    }
}
