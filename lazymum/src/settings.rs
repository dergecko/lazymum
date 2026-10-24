//! Where lazymum keeps its data, from the command line, the environment or the default.

use std::path::PathBuf;

use clap::Parser;
use figment::Figment;
use figment::providers::{Env, Serialized};
use serde::{Deserialize, Serialize};

/// Prefix of the environment variables lazymum reads, e.g. `LAZYMUM_DATABASE`.
const ENVIRONMENT_PREFIX: &str = "LAZYMUM_";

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
}

/// The settings lazymum runs with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Database file with the settings and history.
    pub database: PathBuf,
}

impl Settings {
    /// The command line wins over `LAZYMUM_*` environment variables, which win over `defaults`.
    pub fn load(
        command_line: &CommandLine,
        defaults: Settings,
    ) -> Result<Self, Box<figment::Error>> {
        Figment::from(Serialized::defaults(defaults))
            .merge(Env::prefixed(ENVIRONMENT_PREFIX))
            .merge(Serialized::defaults(command_line))
            .extract()
            .map_err(Box::new)
    }

    /// The default database below the computer's local application data folder.
    ///
    /// The local folder, because the history belongs to this computer, never to a roaming profile.
    pub fn defaults() -> Option<Settings> {
        let folder = dirs::data_local_dir()?.join("lazymum");
        Some(Settings {
            database: folder.join("lazymum.db"),
        })
    }
}

#[cfg(test)]
#[allow(
    clippy::result_large_err,
    reason = "figment's Jail closures must return figment's own error type"
)]
mod tests {
    use figment::Jail;

    use super::*;

    fn defaults() -> Settings {
        Settings {
            database: PathBuf::from("/default/lazymum.db"),
        }
    }

    fn command_line(arguments: &[&str]) -> CommandLine {
        CommandLine::try_parse_from(std::iter::once("lazymum").chain(arguments.iter().copied()))
            .unwrap()
    }

    #[test]
    fn should_use_the_default_database_when_nothing_is_set() {
        Jail::expect_with(|_| {
            let settings =
                Settings::load(&command_line(&[]), defaults()).map_err(|error| *error)?;

            assert_eq!(settings, defaults());
            Ok(())
        });
    }

    #[test]
    fn should_prefer_the_environment_over_the_default() {
        Jail::expect_with(|jail| {
            jail.set_env("LAZYMUM_DATABASE", "/from/environment.db");

            let settings =
                Settings::load(&command_line(&[]), defaults()).map_err(|error| *error)?;

            assert_eq!(settings.database, PathBuf::from("/from/environment.db"));
            Ok(())
        });
    }

    #[test]
    fn should_prefer_the_command_line_over_the_environment() {
        Jail::expect_with(|jail| {
            jail.set_env("LAZYMUM_DATABASE", "/from/environment.db");

            let settings = Settings::load(
                &command_line(&["--database", "/from/command/line.db"]),
                defaults(),
            )
            .map_err(|error| *error)?;

            assert_eq!(settings.database, PathBuf::from("/from/command/line.db"));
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
