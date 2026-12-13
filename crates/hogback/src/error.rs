//! The one error of the command: why it refused or failed.
//!
//! Every variant exits `1`. Every variant except
//! [`CliError::MadeNotOpened`] means nothing was written; that one says what
//! was. A refusal of the domain or of a use case is passed through with its
//! own message; the variants of this module are about the command line and
//! the input files.
//!
//! # Errors
//!
//! - `Ledger`, `Store`, `UseCase`: the ledger could not be made or opened,
//!   could not be read, or a use case refused; the wrapped message says why
//!   and how to fix it.
//! - `Text`, `Time`, `Pointer`, `Claim`, `Version`: a value from the command
//!   line or an input file was refused by the domain's checking constructor.
//! - [`CliError::ReadFile`], [`CliError::FileForm`]: an input file could not
//!   be read, or is not TOML of the form its command takes. The forms are in
//!   the "Command line" section of the crate doc.
//! - [`CliError::NotAPair`]: a classification in a file is not `name=value`.
//! - [`CliError::Unknown`], [`CliError::Ambiguous`], [`CliError::NotAnId`]:
//!   a name or an id prefix answers to nothing, or to more than one item, or
//!   a claim or an affair was named by something that is not an id. Give the
//!   full id, or a longer prefix.
//! - [`CliError::NotFound`]: `show` was given a full id the ledger does not
//!   hold.
//! - [`CliError::MadeNotOpened`]: `period new --open` made the period and
//!   could not open it. Open it with `period open`.
//! - [`CliError::TagsInReword`]: a reword file holds `tags`. Set tags with
//!   `claim tag`.
//! - [`CliError::Output`], [`CliError::Json`]: the result could not be
//!   written to stdout.

use std::io;
use std::path::PathBuf;

use hogback_core::app::{InSchemaError, StoreError, UseCaseError};
use hogback_core::domain::{
    ClaimError, PeriodId, PointerError, TextError, TimeError, VersionError,
};
use hogback_core::infra::{LedgerError, SchemaFileError};

/// Why the command refused or failed.
#[derive(Debug, thiserror::Error)]
pub enum CliError {
    /// The ledger could not be made or opened.
    #[error(transparent)]
    Ledger(#[from] LedgerError),
    /// The ledger could not be read.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// A use case refused, or failed part of the way. Boxed, so that the
    /// error stays small beside the result it travels with.
    #[error(transparent)]
    UseCase(Box<UseCaseError>),
    /// A text was refused by the domain.
    #[error(transparent)]
    Text(#[from] TextError),
    /// The day something happened was refused by the domain.
    #[error(transparent)]
    Time(#[from] TimeError),
    /// A pointer or a position was refused by the domain.
    #[error(transparent)]
    Pointer(#[from] PointerError),
    /// What a claim holds was refused by the domain.
    #[error(transparent)]
    Claim(#[from] ClaimError),
    /// A version number was refused by the domain.
    #[error(transparent)]
    Version(#[from] VersionError),
    /// An input file could not be read.
    #[error("could not read {}: {source}", .path.display())]
    ReadFile {
        /// The file.
        path: PathBuf,
        /// What the file system said.
        #[source]
        source: io::Error,
    },
    /// An input file is not of the form its command takes.
    #[error("{} is not {form} file: {detail}", .path.display())]
    FileForm {
        /// The file.
        path: PathBuf,
        /// The form expected, with its article.
        form: &'static str,
        /// What the TOML reader said.
        detail: String,
    },
    /// A classification is not written `name=value`.
    #[error("`{text}` is not written `name=value`")]
    NotAPair {
        /// The text given.
        text: String,
    },
    /// Nothing answers to a name or an id prefix.
    #[error("no {kind} answers to `{text}`: give its name, its full id, or a prefix of its id")]
    Unknown {
        /// What was looked for.
        kind: &'static str,
        /// The text given.
        text: String,
    },
    /// More than one item answers to a name or an id prefix.
    #[error(
        "`{text}` answers to more than one {kind} ({}): give the full id, or a longer prefix",
        .candidates.join(", ")
    )]
    Ambiguous {
        /// What was looked for.
        kind: &'static str,
        /// The text given.
        text: String,
        /// The ids that answer to it.
        candidates: Vec<String>,
    },
    /// A claim or an affair was named by something that is not an id.
    #[error(
        "`{text}` is not the id of {kind}: write its full id, or a prefix of at least 8 of its \
         hexadecimal digits"
    )]
    NotAnId {
        /// What was looked for, with its article.
        kind: &'static str,
        /// The text given.
        text: String,
    },
    /// A full id the ledger does not hold.
    #[error("the ledger holds no {kind} {id}")]
    NotFound {
        /// What was looked for.
        kind: &'static str,
        /// The id given.
        id: String,
    },
    /// The period was made, and opening it failed.
    #[error(
        "period {period} was made but not opened ({source}): open it with \
         `hogback period open {period}`"
    )]
    MadeNotOpened {
        /// The period made.
        period: PeriodId,
        /// Why opening it failed.
        #[source]
        source: Box<UseCaseError>,
    },
    /// A reword file holds tags.
    #[error(
        "{} holds `tags`, and rewording changes only what a claim holds: remove `tags`, and set \
         them with `hogback claim tag`",
        .path.display()
    )]
    TagsInReword {
        /// The file.
        path: PathBuf,
    },
    /// The schema of the ledger does not allow what the command carries.
    /// Nothing was written.
    #[error("{0}")]
    Schema(String),
    /// The schema file could not be read or written, or does not make a
    /// schema.
    #[error(transparent)]
    SchemaFile(#[from] SchemaFileError),
    /// The command needs a schema and the ledger has none.
    #[error(
        "the ledger has no schema: give it one with `hogback schema project` or `hogback schema \
         set --file <path>`"
    )]
    NoSchema,
    /// The result could not be written.
    #[error("could not write the result: {0}")]
    Output(#[source] io::Error),
    /// The result could not be rendered as JSON.
    #[error("could not render the result as JSON: {0}")]
    Json(#[from] serde_json::Error),
}

impl From<UseCaseError> for CliError {
    fn from(error: UseCaseError) -> CliError {
        CliError::UseCase(Box::new(error))
    }
}

impl From<InSchemaError> for CliError {
    fn from(error: InSchemaError) -> CliError {
        match error {
            InSchemaError::UseCase(error) => CliError::from(error),
            refused @ InSchemaError::Refused { .. } => CliError::Schema(refused.to_string()),
        }
    }
}
