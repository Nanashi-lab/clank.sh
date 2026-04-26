use std::io::{self, BufRead, Read, Write};

use brush_core::{ExecutionContext, ExecutionResult, builtins};
use clank_manifest::{CommandManifest, ExecutionScope, ManifestProvider};
use clap::Parser;

use crate::clank_cmd::ClankError;

#[derive(Parser, Debug)]
#[command(name = "prompt-user", disable_help_flag = true)]
pub struct PromptUserCommand {
    /// Comma-separated list of valid choices (case-sensitive)
    #[arg(long)]
    choices: Option<String>,

    /// Shorthand for --choices yes,no
    #[arg(long)]
    confirm: bool,

    /// Read input without echoing to terminal
    #[arg(long)]
    secret: bool,

    /// Prompt text to display
    #[arg(trailing_var_arg = true, required = true)]
    prompt: Vec<String>,
}

impl PromptUserCommand {
    pub fn prompt_text(&self) -> String {
        self.prompt.join(" ")
    }

    pub fn resolved_choices(&self) -> Option<Vec<String>> {
        if let Some(csv) = &self.choices {
            let parsed: Vec<String> = csv
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect();
            return if parsed.is_empty() {
                None
            } else {
                Some(parsed)
            };
        }

        if self.confirm {
            return Some(vec!["yes".to_string(), "no".to_string()]);
        }

        None
    }

    pub fn prompt_text_for_display(&self, stdin_markdown: Option<&str>) -> String {
        let prompt_source = stdin_markdown
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| self.prompt_text());
        clank_ai::display::render_markdown_block(&prompt_source, true)
    }

    fn stdin_markdown_source(&self, allow_real_stdin: bool) -> Result<Option<String>, ClankError> {
        if let Ok(test_markdown) = std::env::var("CLANK_PROMPT_USER_TEST_STDIN_MARKDOWN") {
            let trimmed = test_markdown.trim();
            return if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(test_markdown))
            };
        }

        if !allow_real_stdin {
            return Ok(None);
        }

        use std::io::IsTerminal;
        if io::stdin().is_terminal() {
            return Ok(None);
        }

        let mut input = String::new();
        io::stdin().read_to_string(&mut input)?;
        if input.trim().is_empty() {
            Ok(None)
        } else {
            Ok(Some(input))
        }
    }

    fn has_response_tty() -> bool {
        if Self::response_tty_disabled_for_testing() {
            return false;
        }

        #[cfg(not(target_family = "wasm"))]
        {
            std::fs::OpenOptions::new()
                .read(true)
                .open("/dev/tty")
                .is_ok()
        }
        #[cfg(target_family = "wasm")]
        {
            false
        }
    }

    fn response_tty_disabled_for_testing() -> bool {
        std::env::var_os("CLANK_PROMPT_USER_TEST_DISABLE_RESPONSE_TTY").is_some()
    }

    fn read_line_from_response_tty(&self) -> io::Result<String> {
        #[cfg(not(target_family = "wasm"))]
        {
            let mut input = String::new();
            let tty = std::fs::OpenOptions::new().read(true).open("/dev/tty")?;
            let mut reader = io::BufReader::new(tty);
            reader.read_line(&mut input)?;
            Ok(input)
        }
        #[cfg(target_family = "wasm")]
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "response TTY is unavailable on wasm",
            ))
        }
    }

    fn write_prompt_box(
        &self,
        stderr: &mut dyn Write,
        prompt_text: &str,
        choices: &[String],
    ) -> io::Result<()> {
        let title = " Prompt User Input ";
        let prompt_line = format!("  Prompt: {}", prompt_text);
        let choices_line = if choices.is_empty() {
            None
        } else {
            Some(format!("  Choices: {}", choices.join(", ")))
        };

        let mut content_width = prompt_line.len().max(title.len() + 2);
        if let Some(ref c) = choices_line {
            content_width = content_width.max(c.len());
        }

        let top_padding = content_width.saturating_sub(title.len() + 2);
        let top_right = "─".repeat(top_padding);
        writeln!(stderr, "┌─{title}─{top_right}┐")?;
        writeln!(stderr, "│{prompt_line}")?;
        if let Some(c) = choices_line {
            writeln!(stderr, "│{c}")?;
        }
        let bottom = "─".repeat(content_width + 2);
        writeln!(stderr, "└{bottom}┘")?;
        Ok(())
    }

    fn read_line(&self) -> io::Result<String> {
        if self.secret {
            return read_secret_line();
        }

        let mut input = String::new();
        io::stdin().lock().read_line(&mut input)?;
        Ok(input)
    }

    fn run_test_input_mode(
        &self,
        context: &ExecutionContext<'_>,
        choices: &[String],
        raw: &str,
    ) -> Option<Result<ExecutionResult, ClankError>> {
        if raw == "__CTRL_C__" {
            return Some(Ok(ExecutionResult::new(130)));
        }

        let line = raw.trim_end_matches(['\n', '\r']);
        if !choices.is_empty() && !choices.iter().any(|c| c == line) {
            let _ = writeln!(
                context.stderr(),
                "Invalid choice. Valid: {}",
                choices.join(", ")
            );
            return Some(Ok(ExecutionResult::new(2)));
        }

        let _ = writeln!(context.stdout(), "{}", line);
        Some(Ok(ExecutionResult::success()))
    }
}

#[cfg(not(target_family = "wasm"))]
fn read_secret_line() -> io::Result<String> {
    rpassword::read_password()
}

#[cfg(target_family = "wasm")]
fn read_secret_line() -> io::Result<String> {
    let mut input = String::new();
    io::stdin().lock().read_line(&mut input)?;
    Ok(input)
}

impl ManifestProvider for PromptUserCommand {
    fn manifest() -> CommandManifest {
        let mut m = CommandManifest::builder("prompt-user", "Prompt the user for input");
        m.execution_scope = ExecutionScope::ShellInternal;
        m.help_text = "Usage: prompt-user [--choices <csv> | --confirm] [--secret] <prompt...>\n\n\
            Prompts the user interactively and writes the response to stdout.\n\
            --choices restricts valid responses.\n\
            --confirm is shorthand for --choices yes,no.\n\
            --secret disables terminal echo while reading input."
            .to_string();
        m
    }
}

impl builtins::Command for PromptUserCommand {
    type Error = ClankError;

    async fn execute(&self, context: ExecutionContext<'_>) -> Result<ExecutionResult, Self::Error> {
        use std::io::IsTerminal;

        let choices = self.resolved_choices().unwrap_or_default();

        let test_input = std::env::var("CLANK_PROMPT_USER_TEST_INPUT").ok();
        if let Ok(delay_ms) = std::env::var("CLANK_PROMPT_USER_TEST_DELAY_MS")
            && let Ok(ms) = delay_ms.parse::<u64>()
        {
            tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
        }

        if self.confirm && self.choices.is_some() {
            writeln!(
                context.stderr(),
                "prompt-user: warning: --choices overrides --confirm"
            )?;
        }

        let mut stderr = context.stderr();
        let mut stdout = context.stdout();

        let stdin_is_terminal =
            io::stdin().is_terminal() && !Self::response_tty_disabled_for_testing();
        let test_input_mode = test_input.is_some();

        if !test_input_mode {
            if self.secret && !stdin_is_terminal {
                writeln!(
                    &mut stderr,
                    "prompt-user: stdin is not a TTY and secret input requires an interactive terminal"
                )?;
                return Ok(ExecutionResult::new(2));
            }

            if !stdin_is_terminal && !Self::has_response_tty() {
                writeln!(
                    &mut stderr,
                    "prompt-user: stdin is not a TTY and no interactive response channel is available"
                )?;
                return Ok(ExecutionResult::new(2));
            }
        }

        let prompt_markdown = self.stdin_markdown_source(!test_input_mode)?;
        let rendered_prompt = self.prompt_text_for_display(prompt_markdown.as_deref());

        self.write_prompt_box(&mut stderr, &rendered_prompt, &choices)?;

        if let Some(test_input) = test_input.as_deref()
            && let Some(result) = self.run_test_input_mode(&context, &choices, test_input)
        {
            return result;
        }

        loop {
            write!(&mut stderr, "  > ")?;
            stderr.flush()?;

            let input_result = match stdin_is_terminal {
                true => self.read_line(),
                false => self.read_line_from_response_tty(),
            };

            let input = match input_result {
                Ok(s) => s,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {
                    return Ok(ExecutionResult::new(130));
                }
                Err(err) => return Err(ClankError::Io(err)),
            };

            let line = input.trim_end_matches(['\n', '\r']);

            if !choices.is_empty() && !choices.iter().any(|c| c == line) {
                writeln!(&mut stderr, "Invalid choice. Valid: {}", choices.join(", "))?;
                continue;
            }

            writeln!(&mut stdout, "{}", line)?;
            return Ok(ExecutionResult::success());
        }
    }
}
