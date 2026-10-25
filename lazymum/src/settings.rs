//! Where lazymum keeps its data, from the command line, the environment or the default.

use std::path::PathBuf;

use clap::Parser;
use figment::Figment;
use figment::providers::{Env, Serialized};
use serde::{Deserialize, Serialize};

/// Prefix of the environment variables lazymum reads, e.g. `LAZYMUM__DATABASE`.
const ENVIRONMENT_PREFIX: &str = "LAZYMUM";
/// Separates the prefix and the levels of nested settings in environment variable names.
const SEPARATOR: &str = "__";

/// Reasons the settings can't be loaded.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// A setting has the wrong type, e.g. a number where text is expected.
    #[error("failed to load the settings: {0}")]
    FailedToLoad(#[source] Box<figment::Error>),
}

impl From<figment::Error> for SettingsError {
    fn from(error: figment::Error) -> Self {
        Self::FailedToLoad(Box::new(error))
    }
}

/// What the user can set when starting lazymum.
#[derive(Debug, Clone, Default, PartialEq, Eq, Parser, Serialize)]
#[command(
    name = "lazymum",
    version,
    about = "Backs up your folders to drives and network shares"
)]
pub struct CommandLine {
    /// Database file with the settings and history, instead of the default one.
    #[arg(long, value_name = "FILE")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<PathBuf>,
    /// Language of the window, `en` or `de`, instead of the chosen or the computer's one.
    #[arg(long, value_name = "CODE")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// The settings lazymum runs with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Database file with the settings and history.
    pub database: PathBuf,
    /// Language code of the window, e.g. `de`. `None` uses the chosen or the computer's language.
    #[serde(default)]
    pub language: Option<String>,
}

impl Settings {
    /// The command line wins over `LAZYMUM__*` environment variables, which win over `defaults`.
    pub fn load(command_line: &CommandLine, defaults: Settings) -> Result<Self, SettingsError> {
        let environment_prefix = format!("{ENVIRONMENT_PREFIX}{SEPARATOR}");
        Ok(Figment::from(Serialized::defaults(defaults))
            .merge(Env::prefixed(&environment_prefix).split(SEPARATOR))
            .merge(Serialized::defaults(command_line))
            .extract()?)
    }

    /// The default database below the computer's local application data folder.
    ///
    /// The local folder, because the history belongs to this computer, never to a roaming profile.
    pub fn defaults() -> Option<Settings> {
        let folder = dirs::data_local_dir()?.join("lazymum");
        Some(Settings {
            database: folder.join("lazymum.db"),
            language: None,
        })
    }
}

#[cfg(test)]
#[allow(
    clippy::result_large_err,
    reason = "figment::Error is 208 bytes, Jail::expect_with fixes the closure's signature"
)]
mod tests {
    use figment::Jail;

    use super::*;

    fn defaults() -> Settings {
        Settings {
            database: PathBuf::from("/default/lazymum.db"),
            language: None,
        }
    }

    fn command_line(arguments: &[&str]) -> CommandLine {
        CommandLine::try_parse_from(std::iter::once("lazymum").chain(arguments.iter().copied()))
            .unwrap()
    }

    #[test]
    fn should_use_the_default_database_when_nothing_is_set() {
        Jail::expect_with(|_| {
            let settings = Settings::load(&command_line(&[]), defaults()).unwrap();

            assert_eq!(settings, defaults());
            Ok(())
        });
    }

    #[test]
    fn should_prefer_the_environment_over_the_default() {
        Jail::expect_with(|jail| {
            jail.set_env("LAZYMUM__DATABASE", "/from/environment.db");

            let settings = Settings::load(&command_line(&[]), defaults()).unwrap();

            assert_eq!(settings.database, PathBuf::from("/from/environment.db"));
            Ok(())
        });
    }

    #[test]
    fn should_prefer_the_command_line_over_the_environment() {
        Jail::expect_with(|jail| {
            jail.set_env("LAZYMUM__DATABASE", "/from/environment.db");

            let settings = Settings::load(
                &command_line(&["--database", "/from/command/line.db"]),
                defaults(),
            )
            .unwrap();

            assert_eq!(settings.database, PathBuf::from("/from/command/line.db"));
            Ok(())
        });
    }

    #[test]
    fn should_ignore_variables_without_the_double_underscore_after_the_prefix() {
        Jail::expect_with(|jail| {
            jail.set_env("LAZYMUM_DATABASE", "/single/underscore.db");

            let settings = Settings::load(&command_line(&[]), defaults()).unwrap();

            assert_eq!(settings, defaults());
            Ok(())
        });
    }

    #[test]
    fn should_take_the_language_from_the_environment_or_the_command_line() {
        Jail::expect_with(|jail| {
            jail.set_env("LAZYMUM__LANGUAGE", "en");

            let from_environment = Settings::load(&command_line(&[]), defaults()).unwrap();
            let from_command_line =
                Settings::load(&command_line(&["--language", "de"]), defaults()).unwrap();

            assert_eq!(from_environment.language.as_deref(), Some("en"));
            assert_eq!(from_command_line.language.as_deref(), Some("de"));
            Ok(())
        });
    }

    #[test]
    fn should_reject_unknown_arguments() {
        let result = CommandLine::try_parse_from(["lazymum", "--databse", "/typo.db"]);

        assert!(result.is_err());
    }

    #[test]
    fn should_keep_the_default_database_in_a_lazymum_folder() {
        let Some(defaults) = Settings::defaults() else {
            return;
        };

        assert!(defaults.database.ends_with("lazymum/lazymum.db"));
    }
}
