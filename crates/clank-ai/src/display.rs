use std::io::{self, Write};

/// Response display formatter managing output state for AI responses.
///
/// Handles model prefix in interactive mode, raw text in piped mode,
/// spinner display, tool call formatting, and stats footer.
pub struct ResponseDisplay {
    model_alias: String,
    is_interactive: bool,
    first_token: bool,
    spinner_active: bool,
}

impl ResponseDisplay {
    /// Create a new display for the given model alias.
    ///
    /// `is_interactive` should be true when stdout is a TTY.
    pub fn new(model_alias: &str, is_interactive: bool) -> Self {
        Self {
            model_alias: model_alias.to_string(),
            is_interactive,
            first_token: true,
            spinner_active: false,
        }
    }

    /// Show a waiting indicator. Only operates in interactive mode.
    pub fn show_spinner(&mut self) {
        if !self.is_interactive {
            return;
        }
        self.spinner_active = true;
        let _ = write!(io::stderr(), "...");
        let _ = io::stderr().flush();
    }

    /// Hide the spinner when first token arrives. Only operates in interactive mode.
    pub fn hide_spinner(&mut self) {
        if !self.is_interactive || !self.spinner_active {
            return;
        }
        self.spinner_active = false;
        // Clear the "..." from stderr
        let _ = write!(io::stderr(), "\r   \r");
        let _ = io::stderr().flush();
    }

    /// Print a text token from the AI response.
    ///
    /// In interactive mode: prefixes the first line with `[{model}] `.
    /// When piped: raw text, no prefix, no formatting.
    pub fn print_token(&mut self, text: &str) {
        if self.first_token {
            self.hide_spinner();
            self.first_token = false;
            if self.is_interactive {
                let _ = write!(io::stdout(), "[{}] {}", self.model_alias, text);
            } else {
                let _ = write!(io::stdout(), "{}", text);
            }
        } else {
            let _ = write!(io::stdout(), "{}", text);
        }
        let _ = io::stdout().flush();
    }

    /// Print a tool call being executed. Interactive only.
    ///
    /// Displays as `  > {command}` with indentation.
    pub fn print_tool_call(&self, command: &str) {
        if !self.is_interactive {
            return;
        }
        let _ = writeln!(io::stderr(), "\n  \u{25b6} {}", command);
        let _ = io::stderr().flush();
    }

    /// Print tool output indented under the tool call. Interactive only.
    pub fn print_tool_output(&self, output: &str) {
        if !self.is_interactive {
            return;
        }
        if output.is_empty() {
            return;
        }
        for line in output.lines() {
            let _ = writeln!(io::stderr(), "    {}", line);
        }
        let _ = io::stderr().flush();
    }

    /// Print stats footer after response completes.
    ///
    /// Format: `--- {model} . {in} in . {out} out . {time}s`
    /// Interactive only.
    pub fn print_stats(&self, input_tokens: u32, output_tokens: u32, duration_secs: f64) {
        if !self.is_interactive {
            return;
        }
        let _ = writeln!(
            io::stderr(),
            "\n\u{2500} {} \u{00b7} {} in \u{00b7} {} out \u{00b7} {:.1}s",
            self.model_alias,
            format_token_count(input_tokens),
            format_token_count(output_tokens),
            duration_secs,
        );
        let _ = io::stderr().flush();
    }

    /// Whether this display is in interactive mode.
    pub fn is_interactive(&self) -> bool {
        self.is_interactive
    }
}

/// Format a token count for display.
///
/// Returns raw number for values <= 999, otherwise formats as "X.Yk".
pub fn format_token_count(n: u32) -> String {
    if n <= 999 {
        n.to_string()
    } else {
        let k = n as f64 / 1000.0;
        format!("{:.1}k", k)
    }
}

/// Render a markdown block for terminal display.
///
/// Today this is a conservative formatter that keeps content stable across
/// native and wasm targets. Interactive mode can evolve to richer rendering
/// without changing call sites.
pub fn render_markdown_block(text: &str, _interactive: bool) -> String {
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // -- format_token_count tests --

    #[test]
    fn format_token_count_raw_for_small() {
        assert_eq!(format_token_count(0), "0");
        assert_eq!(format_token_count(1), "1");
        assert_eq!(format_token_count(999), "999");
    }

    #[test]
    fn format_token_count_1000() {
        assert_eq!(format_token_count(1000), "1.0k");
    }

    #[test]
    fn format_token_count_1234() {
        assert_eq!(format_token_count(1234), "1.2k");
    }

    #[test]
    fn format_token_count_15678() {
        assert_eq!(format_token_count(15678), "15.7k");
    }

    #[test]
    fn format_token_count_100000() {
        assert_eq!(format_token_count(100000), "100.0k");
    }

    // -- ResponseDisplay construction --

    #[test]
    fn display_new_interactive() {
        let d = ResponseDisplay::new("sonnet", true);
        assert!(d.is_interactive());
        assert!(d.first_token);
    }

    #[test]
    fn display_new_piped() {
        let d = ResponseDisplay::new("sonnet", false);
        assert!(!d.is_interactive());
    }

    // -- print_token behavior tests (verify state transitions) --

    #[test]
    fn print_token_sets_first_token_false() {
        let mut d = ResponseDisplay::new("sonnet", false);
        assert!(d.first_token);
        d.print_token("hello");
        assert!(!d.first_token);
    }

    #[test]
    fn print_token_piped_mode_no_prefix() {
        // In piped mode, tokens are written without prefix.
        // We test the state transition; actual stdout capture is integration-level.
        let mut d = ResponseDisplay::new("sonnet", false);
        d.print_token("hello");
        assert!(!d.first_token);
    }

    // -- print_tool_call behavior tests --

    #[test]
    fn print_tool_call_noop_when_piped() {
        // Should not panic or error when piped
        let d = ResponseDisplay::new("sonnet", false);
        d.print_tool_call("ls -la");
    }

    // -- print_stats behavior tests --

    #[test]
    fn print_stats_noop_when_piped() {
        let d = ResponseDisplay::new("sonnet", false);
        d.print_stats(1200, 340, 2.1);
        // Should not panic or produce output
    }

    // -- show_spinner / hide_spinner --

    #[test]
    fn show_spinner_noop_when_piped() {
        let mut d = ResponseDisplay::new("sonnet", false);
        d.show_spinner();
        assert!(!d.spinner_active);
    }

    #[test]
    fn hide_spinner_noop_when_piped() {
        let mut d = ResponseDisplay::new("sonnet", false);
        d.hide_spinner();
        // Should not panic
    }

    #[test]
    fn show_spinner_sets_active_when_interactive() {
        let mut d = ResponseDisplay::new("sonnet", true);
        d.show_spinner();
        assert!(d.spinner_active);
    }

    #[test]
    fn hide_spinner_clears_active_when_interactive() {
        let mut d = ResponseDisplay::new("sonnet", true);
        d.show_spinner();
        assert!(d.spinner_active);
        d.hide_spinner();
        assert!(!d.spinner_active);
    }

    #[test]
    fn print_token_hides_spinner_on_first_token() {
        let mut d = ResponseDisplay::new("sonnet", true);
        d.show_spinner();
        assert!(d.spinner_active);
        d.print_token("hello");
        assert!(!d.spinner_active);
        assert!(!d.first_token);
    }
}
