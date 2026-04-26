use async_trait::async_trait;
use futures::StreamExt;

use super::{HttpClient, HttpRequest, HttpResponse};
use crate::types::ApiError;

/// HTTP client backed by reqwest for native targets.
pub struct ReqwestHttpClient {
    client: reqwest::Client,
}

impl ReqwestHttpClient {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl HttpClient for ReqwestHttpClient {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ApiError> {
        let method =
            request
                .method
                .parse::<reqwest::Method>()
                .map_err(|e| ApiError::HttpError {
                    status: 0,
                    message: format!("invalid method: {e}"),
                })?;

        let mut builder = self.client.request(method, &request.url);

        for (key, value) in &request.headers {
            builder = builder.header(key, value);
        }

        if let Some(body) = request.body {
            builder = builder.body(body);
        }

        let response = builder.send().await.map_err(|e| {
            if e.is_timeout() {
                ApiError::HttpError {
                    status: 408,
                    message: "request timed out".to_string(),
                }
            } else if e.is_connect() {
                ApiError::HttpError {
                    status: 0,
                    message: format!("connection error: {e}"),
                }
            } else {
                ApiError::HttpError {
                    status: e.status().map(|s| s.as_u16()).unwrap_or(0),
                    message: e.to_string(),
                }
            }
        })?;

        let status = response.status().as_u16();

        // Map the response body stream to our ApiError type.
        let body_stream = response
            .bytes_stream()
            .map(|result| result.map_err(|e| ApiError::StreamError(e.to_string())));

        Ok(HttpResponse {
            status,
            body: Box::pin(body_stream),
        })
    }
}

impl Default for ReqwestHttpClient {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reqwest_client_creates() {
        let client = ReqwestHttpClient::new();
        let _ = client;
    }

    #[tokio::test]
    async fn send_to_invalid_url_returns_error() {
        let client = ReqwestHttpClient::new();
        let request = HttpRequest {
            url: "http://127.0.0.1:1/nonexistent".to_string(),
            method: "GET".to_string(),
            headers: std::collections::HashMap::new(),
            body: None,
        };
        let result = client.send(request).await;
        assert!(result.is_err());
    }

    #[test]
    fn default_impl() {
        let _client = ReqwestHttpClient::default();
    }
}
