//! Settings read from the environment.

use std::env;
use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use crate::common::constants::{
    APPLICATION_CACHE_DIR, DATABASE_URL_VARIABLE, HOME_CACHE_DIR, HOME_VARIABLES,
    MODEL_CACHE_VARIABLES, XDG_CACHE_VARIABLE,
};
use crate::common::errors::ConfigError;

/// Settings of the application.
pub struct Config {
    /// Postgres connection URL. It contains a password, so never log it.
    pub database_url: String,
    /// Directory to keep the model in, or `None` when the environment already names one.
    model_cache_dir: Option<PathBuf>,
}

impl fmt::Debug for Config {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Config")
            .field("model_cache_dir", &self.model_cache_dir)
            .finish_non_exhaustive()
    }
}

impl Config {
    /// Reads the settings from the process environment.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when `DATABASE_URL` is missing, or when no model cache
    /// location can be derived.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name: &str| -> Option<OsString> { env::var_os(name) })
    }

    fn from_lookup(lookup: impl Fn(&str) -> Option<OsString>) -> Result<Self, ConfigError> {
        let present = |name: &str| -> Option<OsString> {
            lookup(name).filter(|value: &OsString| -> bool { !value.is_empty() })
        };
        let database_url: String = present(DATABASE_URL_VARIABLE)
            .and_then(|value: OsString| -> Option<String> { value.into_string().ok() })
            .ok_or(ConfigError::MissingDatabaseUrl)?;
        let has_model_cache: bool = MODEL_CACHE_VARIABLES
            .iter()
            .any(|name: &&str| -> bool { present(name).is_some() });
        let model_cache_dir: Option<PathBuf> = if has_model_cache {
            None
        } else {
            let base: Option<PathBuf> =
                present(XDG_CACHE_VARIABLE)
                    .map(PathBuf::from)
                    .or_else(|| -> Option<PathBuf> {
                        let home: OsString = HOME_VARIABLES
                            .iter()
                            .find_map(|name: &&str| -> Option<OsString> { present(name) })?;
                        Some(PathBuf::from(home).join(HOME_CACHE_DIR))
                    });
            Some(
                base.ok_or(ConfigError::NoCacheDirectory)?
                    .join(APPLICATION_CACHE_DIR),
            )
        };
        Ok(Self {
            database_url,
            model_cache_dir,
        })
    }

    /// Makes the model location independent of the directory the program was started in.
    ///
    /// The model library keeps its cache relative to the working directory unless an
    /// environment variable says otherwise. When none does, this changes the working
    /// directory of the whole process to the per-user cache directory, creating it first.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::CacheDirectory`] when the directory cannot be created or
    /// entered.
    pub fn enter_model_cache_dir(&self) -> Result<(), ConfigError> {
        let Some(directory): &Option<PathBuf> = &self.model_cache_dir else {
            return Ok(());
        };
        std::fs::create_dir_all(directory)
            .and_then(|(): ()| -> std::io::Result<()> { env::set_current_dir(directory) })
            .map_err(|source: std::io::Error| -> ConfigError {
                ConfigError::CacheDirectory {
                    path: directory.clone(),
                    source,
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config_from(variables: &[(&str, &str)]) -> Result<Config, ConfigError> {
        Config::from_lookup(|name: &str| -> Option<OsString> {
            variables
                .iter()
                .find(|(key, _): &&(&str, &str)| -> bool { *key == name })
                .map(|(_, value): &(&str, &str)| -> OsString { value.into() })
        })
    }

    #[test]
    fn missing_or_empty_database_url_is_rejected() {
        for variables in [
            &[("HOME", "/home/a")][..],
            &[("DATABASE_URL", ""), ("HOME", "/a")],
        ] {
            let result: Result<Config, ConfigError> = config_from(variables);

            assert!(matches!(result, Err(ConfigError::MissingDatabaseUrl)));
        }
    }

    #[test]
    fn model_cache_defaults_to_the_user_cache_directory() {
        let config: Result<Config, ConfigError> =
            config_from(&[("DATABASE_URL", "postgres://x"), ("HOME", "/home/a")]);

        let directory: Option<PathBuf> = config
            .ok()
            .and_then(|config: Config| -> Option<PathBuf> { config.model_cache_dir });

        assert_eq!(directory, Some(PathBuf::from("/home/a/.cache/noera")));
    }

    #[test]
    fn library_cache_variables_take_precedence() {
        for name in MODEL_CACHE_VARIABLES {
            let config: Result<Config, ConfigError> =
                config_from(&[("DATABASE_URL", "postgres://x"), (name, "/models")]);

            assert!(matches!(
                config,
                Ok(Config {
                    model_cache_dir: None,
                    ..
                })
            ));
        }
    }

    #[test]
    fn debug_output_hides_the_database_url() {
        let config: Result<Config, ConfigError> =
            config_from(&[("DATABASE_URL", "postgres://u:hunter2@x"), ("HOME", "/a")]);

        assert!(!format!("{config:?}").contains("hunter2"));
    }
}
