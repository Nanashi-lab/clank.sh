/// Position specifier for which argument(s) a redaction rule applies to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ArgPosition {
    /// Match the argument at a specific index (0-based).
    ByIndex(usize),
    /// Match the argument immediately after the given flag.
    AfterFlag(String),
    /// Match a KEY=VALUE argument where KEY matches, returning the VALUE part.
    ValueOf(String),
}

/// A rule for redacting sensitive parameters in command arguments.
///
/// Phase 5 implements for builtins only (e.g., `export --secret KEY=VAL`).
/// Phase 6 extends with per-command manifest-declared redaction rules.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RedactionRule {
    pub param_name: String,
    pub position: ArgPosition,
}

impl RedactionRule {
    /// Check if this rule matches in the given argument list.
    ///
    /// Returns the matched value if the rule matches, or `None` if it doesn't.
    pub fn matches_in(&self, args: &[&str]) -> Option<String> {
        match &self.position {
            ArgPosition::ByIndex(n) => args.get(*n).map(|s| s.to_string()),
            ArgPosition::AfterFlag(flag) => {
                for (i, arg) in args.iter().enumerate() {
                    if *arg == flag.as_str() {
                        return args.get(i + 1).map(|s| s.to_string());
                    }
                }
                None
            }
            ArgPosition::ValueOf(key) => {
                let prefix = format!("{key}=");
                for arg in args {
                    if let Some(value) = arg.strip_prefix(&prefix) {
                        return Some(value.to_string());
                    }
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_index_matches_correct_arg() {
        let rule = RedactionRule {
            param_name: "arg2".to_string(),
            position: ArgPosition::ByIndex(2),
        };
        let args = vec!["cmd", "flag", "secret-value"];
        assert_eq!(rule.matches_in(&args), Some("secret-value".to_string()));
    }

    #[test]
    fn by_index_out_of_bounds_returns_none() {
        let rule = RedactionRule {
            param_name: "arg5".to_string(),
            position: ArgPosition::ByIndex(5),
        };
        let args = vec!["cmd", "flag"];
        assert_eq!(rule.matches_in(&args), None);
    }

    #[test]
    fn after_flag_matches_value_after_flag() {
        let rule = RedactionRule {
            param_name: "secret".to_string(),
            position: ArgPosition::AfterFlag("--secret".to_string()),
        };
        let args = vec!["export", "--secret", "KEY=VALUE"];
        assert_eq!(rule.matches_in(&args), Some("KEY=VALUE".to_string()));
    }

    #[test]
    fn after_flag_no_flag_returns_none() {
        let rule = RedactionRule {
            param_name: "secret".to_string(),
            position: ArgPosition::AfterFlag("--secret".to_string()),
        };
        let args = vec!["export", "KEY=VALUE"];
        assert_eq!(rule.matches_in(&args), None);
    }

    #[test]
    fn after_flag_flag_at_end_returns_none() {
        let rule = RedactionRule {
            param_name: "secret".to_string(),
            position: ArgPosition::AfterFlag("--secret".to_string()),
        };
        let args = vec!["export", "--secret"];
        assert_eq!(rule.matches_in(&args), None);
    }

    #[test]
    fn value_of_matches_key_equals_value() {
        let rule = RedactionRule {
            param_name: "api_key".to_string(),
            position: ArgPosition::ValueOf("KEY".to_string()),
        };
        let args = vec!["export", "KEY=my-secret-value"];
        assert_eq!(rule.matches_in(&args), Some("my-secret-value".to_string()));
    }

    #[test]
    fn value_of_no_match_returns_none() {
        let rule = RedactionRule {
            param_name: "api_key".to_string(),
            position: ArgPosition::ValueOf("KEY".to_string()),
        };
        let args = vec!["export", "OTHER=value"];
        assert_eq!(rule.matches_in(&args), None);
    }
}
