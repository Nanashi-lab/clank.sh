use std::collections::HashMap;

/// Stores secret variables in a separate map from regular environment.
///
/// Secret values are accessible via `get()` but never appear in env enumeration,
/// process listings, transcript, or audit logs. The `redact()` method replaces
/// any occurrence of a secret value with `[REDACTED:secret:KEY]`.
pub struct SecretStore {
    secrets: HashMap<String, String>,
}

impl SecretStore {
    pub fn new() -> Self {
        Self {
            secrets: HashMap::new(),
        }
    }

    pub fn set(&mut self, key: String, value: String) {
        self.secrets.insert(key, value);
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.secrets.get(key).map(|s| s.as_str())
    }

    pub fn remove(&mut self, key: &str) -> bool {
        self.secrets.remove(key).is_some()
    }

    pub fn count(&self) -> usize {
        self.secrets.len()
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.secrets.contains_key(key)
    }

    /// Iterator over secret variable names (not values).
    pub fn secret_names(&self) -> impl Iterator<Item = &str> {
        self.secrets.keys().map(|k| k.as_str())
    }

    /// Redact all known secret values in the given content.
    ///
    /// Replaces longest matches first to avoid partial redaction.
    /// For example, if secret A="sk-1" and B="sk-1234", B is replaced first
    /// so that "sk-1234" becomes `[REDACTED:secret:B]` rather than
    /// `[REDACTED:secret:A]234`.
    pub fn redact(&self, content: &str) -> String {
        if self.secrets.is_empty() {
            return content.to_string();
        }

        // Sort by value length (longest first) to prevent partial matches
        let mut sorted_secrets: Vec<(&String, &String)> = self.secrets.iter().collect();
        sorted_secrets.sort_by(|a, b| b.1.len().cmp(&a.1.len()));

        let mut result = content.to_string();
        for (key, value) in sorted_secrets {
            if !value.is_empty() {
                result = result.replace(value.as_str(), &format!("[REDACTED:secret:{key}]"));
            }
        }
        result
    }
}

impl Default for SecretStore {
    fn default() -> Self {
        Self::new()
    }
}

/// A redaction filter that delegates to the global auth state's SecretStore.
///
/// Implements `clank_transcript::RedactionFilter` so it can be registered
/// on the transcript via `Transcript::set_filter()`. If auth state is not
/// initialized, content passes through unchanged.
pub struct SecretRedactionFilter;

impl clank_transcript::RedactionFilter for SecretRedactionFilter {
    fn filter(&self, content: &str) -> String {
        if let Some(auth) = crate::global::try_auth() {
            let guard = auth.read().unwrap_or_else(|p| p.into_inner());
            guard.secrets.redact(content)
        } else {
            content.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_get() {
        let mut store = SecretStore::new();
        store.set("KEY".to_string(), "val".to_string());
        assert_eq!(store.get("KEY"), Some("val"));
    }

    #[test]
    fn get_missing_returns_none() {
        let store = SecretStore::new();
        assert_eq!(store.get("MISSING"), None);
    }

    #[test]
    fn remove_returns_true_and_clears() {
        let mut store = SecretStore::new();
        store.set("KEY".to_string(), "val".to_string());
        assert!(store.remove("KEY"));
        assert_eq!(store.get("KEY"), None);
    }

    #[test]
    fn remove_missing_returns_false() {
        let mut store = SecretStore::new();
        assert!(!store.remove("MISSING"));
    }

    #[test]
    fn count_tracks_entries() {
        let mut store = SecretStore::new();
        assert_eq!(store.count(), 0);
        store.set("A".to_string(), "1".to_string());
        assert_eq!(store.count(), 1);
        store.set("B".to_string(), "2".to_string());
        assert_eq!(store.count(), 2);
    }

    #[test]
    fn redact_replaces_secret_values() {
        let mut store = SecretStore::new();
        store.set("KEY".to_string(), "sk-123".to_string());
        assert_eq!(
            store.redact("token is sk-123"),
            "token is [REDACTED:secret:KEY]"
        );
    }

    #[test]
    fn redact_longest_first() {
        let mut store = SecretStore::new();
        store.set("A".to_string(), "sk-1".to_string());
        store.set("B".to_string(), "sk-1234".to_string());
        let result = store.redact("value is sk-1234");
        assert_eq!(result, "value is [REDACTED:secret:B]");
    }

    #[test]
    fn redact_no_secrets_returns_unchanged() {
        let store = SecretStore::new();
        assert_eq!(store.redact("no secrets here"), "no secrets here");
    }

    #[test]
    fn redact_no_match_returns_unchanged() {
        let mut store = SecretStore::new();
        store.set("KEY".to_string(), "secret-val".to_string());
        assert_eq!(store.redact("no match"), "no match");
    }

    #[test]
    fn contains_key_works() {
        let mut store = SecretStore::new();
        store.set("KEY".to_string(), "val".to_string());
        assert!(store.contains_key("KEY"));
        assert!(!store.contains_key("OTHER"));
    }

    #[test]
    fn secret_names_iterates() {
        let mut store = SecretStore::new();
        store.set("A".to_string(), "1".to_string());
        store.set("B".to_string(), "2".to_string());
        let mut names: Vec<&str> = store.secret_names().collect();
        names.sort();
        assert_eq!(names, vec!["A", "B"]);
    }

    #[test]
    fn redaction_filter_delegates_to_global() {
        use clank_transcript::RedactionFilter;
        let _lock = crate::global::TEST_MUTEX.lock().unwrap();

        // Reset global state for test isolation
        crate::global::reset_auth_for_testing();
        crate::global::init_auth();

        // Set a secret
        {
            let auth = crate::global::auth_state();
            let mut guard = auth.write().unwrap();
            guard.secrets.set("TOKEN".to_string(), "abc123".to_string());
        }

        let filter = SecretRedactionFilter;
        assert_eq!(
            filter.filter("my token is abc123"),
            "my token is [REDACTED:secret:TOKEN]"
        );

        crate::global::reset_auth_for_testing();
    }

    #[test]
    fn redaction_filter_without_auth_passes_through() {
        use clank_transcript::RedactionFilter;
        let _lock = crate::global::TEST_MUTEX.lock().unwrap();

        crate::global::reset_auth_for_testing();

        let filter = SecretRedactionFilter;
        assert_eq!(filter.filter("content"), "content");

        crate::global::reset_auth_for_testing();
    }
}
