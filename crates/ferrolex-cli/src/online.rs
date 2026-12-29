//! Online services, which are off until the user turns them on: downloads from our own
//! server, notices about new versions, and usage reports.
//!
//! The shared `app-tracking` client asks for the choice, stores it, and enforces it. Problems
//! with notices and reports never change the result of a command.

use std::collections::BTreeMap;
use std::env;
use std::io::{self, IsTerminal as _, Read as _};
use std::thread;
use std::time::Duration;

use app_tracking::Mode;
use app_tracking::cli::{
    CliClient, HostedCliConfig, OutputMode, TelemetryAction, TelemetryCommandError,
    execute_telemetry, is_ci_environment, offer_hosted_opt_in_reminder,
};
use app_tracking::client::{Client, DownloadOptions, Error, Resource};
use app_tracking::project::{Origin, git_origin_from_dir};
use ferrolex_dictionaries::CatalogDictionary;

use crate::args::Command;
use crate::error::CliError;
use crate::output::{RunOutcome, print_line};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The names of the counters in the usage reports.
const COMMANDS: &str = "cli.invocation";
const DOWNLOADS: &str = "resource.download";

const PURPOSE: &str = "\
Ferrolex can download the dictionaries that you ask for. Without online services, you \
download them yourself from https://ferrolex.dev/guide/dictionaries/. Usage reports help us \
decide which languages and platforms to maintain. They never contain checked text. What ferrolex \
sends, and to whom: https://ferrolex.dev/privacy/";

fn config() -> HostedCliConfig {
    HostedCliConfig::new("ferrolex", VERSION, "ferrolex telemetry", PURPOSE).with_online_services()
}

fn client() -> Result<Client, Error> {
    let client = config().reporting_client()?;
    Ok(match env::current_dir() {
        Ok(directory) => client.with_project_directory(directory),
        Err(_) => client,
    })
}

/// Sends reports if this process was started for that. It does nothing else then.
pub(crate) fn run_background_work() -> bool {
    config().handle_internal_workers(env::args_os().skip(1))
}

/// Runs `ferrolex telemetry`.
pub(crate) fn telemetry(action: TelemetryAction) -> Result<RunOutcome, CliError> {
    let output =
        execute_telemetry(&config(), action, OutputMode::Human).map_err(|error| match error {
            TelemetryCommandError::Usage(message) => CliError::usage(message),
            error => CliError::Telemetry(error),
        })?;
    print_line(output)?;
    Ok(RunOutcome::Success)
}

pub(crate) fn is_ci() -> bool {
    is_ci_environment()
}

/// The client for downloads from our server, if the user wants them.
///
/// On a terminal, it asks for that choice once.
pub(crate) fn download_client() -> Result<Option<Client>, Error> {
    let client = client()?;
    let mut services = when_free(|| client.status())?.online_services;
    if services.is_none() {
        offer_hosted_opt_in_reminder(&config())?;
        services = when_free(|| client.status())?.online_services;
    }
    Ok(services
        .is_some_and(|services| services.downloads)
        .then_some(client))
}

/// Repeats an action while another process uses the stored choices. The one that sends
/// reports in the background does that for a moment.
fn when_free<T>(action: impl Fn() -> Result<T, Error>) -> Result<T, Error> {
    for _ in 0..50 {
        match action() {
            Err(Error::Busy) => thread::sleep(Duration::from_millis(20)),
            result => return result,
        }
    }
    action()
}

/// Downloads the archive of a dictionary from our server.
pub(crate) fn download_archive(
    client: &Client,
    dictionary: CatalogDictionary,
) -> Result<Vec<u8>, Error> {
    let resource = resource(dictionary)?.reporting(DOWNLOADS, download_dimensions(dictionary));
    let mut download = when_free(|| client.download(&resource, &DownloadOptions::default()))?;
    let mut bytes = Vec::new();
    download
        .reader()?
        .read_to_end(&mut bytes)
        .map_err(|_| Error::DownloadStorage)?;
    Ok(bytes)
}

fn resource(dictionary: CatalogDictionary) -> Result<Resource, Error> {
    let archive = dictionary.archive();
    let id = format!("dictionary.{}", dictionary.locale().to_ascii_lowercase());
    Resource::new(&id, &archive.url(), archive.bytes(), archive.sha256())?
        .with_user_agent(&format!("ferrolex/{VERSION}"))
        .map(Resource::with_retries)
}

fn download_dimensions(dictionary: CatalogDictionary) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("kind".to_owned(), "dictionary".to_owned()),
        (
            "language".to_owned(),
            match dictionary.locale() {
                // The hosted event catalog in app-tracking 0.15 predates these locales.
                "et_EE" | "fi_FI" | "bg_BG" | "hr_HR" | "lt_LT" | "lv_LV" | "sl_SI" | "da_DK"
                | "de_AT" | "de_CH" | "en_GB" | "lb_LU" | "nb_NO" | "nn_NO" | "sk_SK" => {
                    "other".to_owned()
                }
                locale => locale.to_ascii_lowercase(),
            },
        ),
    ])
}

/// Counts a command and tells the user about a new version, if they want that.
pub(crate) fn finish(command: &Command, succeeded: bool) {
    if let Some(category) = category(command) {
        let _ = count(category);
        if succeeded && io::stderr().is_terminal() {
            print_update_notice();
        }
    }
}

fn count(category: &str) -> Result<(), Error> {
    let mut client = CliClient::new(client()?);
    client.record_invocation(COMMANDS, command_dimensions(category))?;
    client.complete()?;
    Ok(())
}

fn command_dimensions(category: &str) -> BTreeMap<String, String> {
    BTreeMap::from([("command".to_owned(), category.to_owned())])
}

/// The name of a command in the usage reports. Some commands are not counted.
pub(crate) const fn category(command: &Command) -> Option<&'static str> {
    Some(match command {
        Command::Check(_) => "check",
        Command::Suggest(_) => "suggest",
        Command::Explain(_) => "explain",
        Command::Analyze(_) => "analyze",
        Command::Compile(_) => "compile",
        Command::Inspect(_) => "inspect",
        Command::Validate(_) => "validate",
        Command::Dictionary(_) => "dictionary",
        Command::Telemetry(_) => return None,
    })
}

fn print_update_notice() {
    let Ok(client) = config().update_client() else {
        return;
    };
    let update = client.check_with_repository_origin(Mode::Enabled, || {
        env::current_dir().map_or(Origin::Unavailable, |directory| {
            git_origin_from_dir(&directory)
        })
    });
    if let Ok(Some(update)) = update {
        eprintln!(
            "\nferrolex {} is available, you have {VERSION}. Update with:\n  \
             cargo install ferrolex-cli",
            update.latest_version
        );
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use app_tracking::client::Recorded;
    use clap::Parser as _;
    use ferrolex_dictionaries::CATALOG;

    use super::*;
    use crate::args::Cli;

    /// The server refuses reports with other names, and the client drops them silently.
    #[test]
    fn the_service_knows_every_command_and_dictionary() {
        let directory = env::temp_dir().join(format!("ferrolex-online-{}", std::process::id()));
        fs::create_dir(&directory).expect("temporary directory is created");
        let client = Client::registered("https://example.org", &directory, "ferrolex", VERSION)
            .expect("the service knows ferrolex");
        client.set_opt_in(true).expect("reports are turned on");

        for arguments in [
            "check --dictionary words.txt word",
            "suggest --dictionary words.txt word",
            "explain --hunspell en.aff word",
            "analyze --dictionary words.txt src",
            "compile --dictionary words.txt -o words.flexdic",
            "inspect words.flexdic",
            "validate en.aff en.dic",
            "dictionary list",
        ] {
            let arguments = format!("ferrolex {arguments}");
            let cli = Cli::try_parse_from(arguments.split(' ')).expect("the command is valid");
            let category = category(&cli.command).expect("the command is counted");
            let recorded = client
                .record(COMMANDS, || command_dimensions(category))
                .expect("the service knows the command");
            assert_eq!(recorded, Recorded::Counted, "{arguments}");
        }
        for &dictionary in CATALOG {
            resource(dictionary).expect("the archive can be downloaded");
            let recorded = client
                .record(DOWNLOADS, || download_dimensions(dictionary))
                .expect("the service knows the dictionary");
            assert_eq!(recorded, Recorded::Counted, "{}", dictionary.locale());
        }
        fs::remove_dir_all(directory).expect("temporary directory is removed");
    }

    #[test]
    fn commands_about_ferrolex_itself_are_not_counted() {
        let cli = Cli::try_parse_from(["ferrolex", "telemetry"]).expect("the command is valid");
        assert_eq!(category(&cli.command), None);
    }
}
