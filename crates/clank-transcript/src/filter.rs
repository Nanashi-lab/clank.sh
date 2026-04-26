/// Trait for redacting content before it enters the transcript.
///
/// Applied on every append -- redacted content never enters the transcript.
/// Phase 4 ships with a no-op filter; Phase 5 registers real filters.
pub trait RedactionFilter: Send + Sync {
    fn filter(&self, content: &str) -> String;
}

/// Default filter that passes content through unchanged.
pub struct NoOpFilter;

impl RedactionFilter for NoOpFilter {
    fn filter(&self, content: &str) -> String {
        content.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noop_filter_returns_content_unchanged() {
        let filter = NoOpFilter;
        assert_eq!(filter.filter("hello world"), "hello world");
        assert_eq!(filter.filter(""), "");
        assert_eq!(filter.filter("secret data"), "secret data");
    }
}
