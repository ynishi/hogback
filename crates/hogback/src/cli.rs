//! The argument parser: the one description of the commands.
//!
//! Help, the command list and the checks of the shape of each argument come
//! from these types and nothing else. What an argument holds (a name, a
//! label, a reason) is checked later by the domain's own constructors, so a
//! refused value exits `1` with the domain's message; only a malformed command
//! line is a usage error (`2`, clap's own).

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// A ledger of affairs, the claims that stand on them, and the periods that
/// hold them.
#[derive(Debug, Parser)]
#[command(name = "hogback", version, about, long_about = None)]
pub struct Cli {
    /// The directory of the ledger.
    #[arg(long, global = true, value_name = "DIR", default_value = ".hogback")]
    pub ledger: PathBuf,
    /// Print one JSON document on stdout instead of text.
    #[arg(long, global = true)]
    pub json: bool,
    /// What to do.
    #[command(subcommand)]
    pub command: Command,
}

/// The commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Make a new ledger in the ledger directory.
    Init,
    /// Add, rename, mark, list and show subjects.
    #[command(subcommand)]
    Subject(SubjectCommand),
    /// Make, open, close, nest, list and show periods.
    #[command(subcommand)]
    Period(PeriodCommand),
    /// Write, place, list and show affairs.
    #[command(subcommand)]
    Affair(AffairCommand),
    /// Write, change, retire, replace, list and show claims.
    #[command(subcommand)]
    Claim(ClaimCommand),
    /// Show the open periods, the current claims and the counts.
    Read,
    /// List every inconsistency and every unreadable item; exit 3 when there
    /// is any.
    Check,
    /// Show what a reader who enters is given first, as the schema lays it
    /// out: the open periods and the current claims of each section.
    Brief,
    /// Show, set and check the schema of the ledger.
    #[command(subcommand)]
    Schema(SchemaCommand),
}

/// The commands on the schema.
#[derive(Debug, Subcommand)]
pub enum SchemaCommand {
    /// Show the schema of the ledger.
    Show,
    /// Make a file the schema of the ledger, replacing the one it has.
    #[command(after_help = crate::input::schema_file_help())]
    Set {
        /// The schema file (TOML).
        #[arg(long, value_name = "PATH")]
        file: PathBuf,
    },
    /// Make the built-in schema for a project the schema of the ledger.
    Project,
    /// List what the ledger holds that its schema does not allow; exit 3
    /// when there is any.
    Check,
}

/// The version a change was decided on.
#[derive(Debug, Args)]
pub struct Expect {
    /// Refuse the change unless the latest version is N (default: the latest
    /// version, read now).
    #[arg(long, value_name = "N")]
    pub expect: Option<u32>,
}

/// A `key=text` pair as written on the command line: a word or a
/// classification. Its parts are checked by the domain afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    /// What comes before the first `=`.
    pub key: String,
    /// What comes after it.
    pub value: String,
}

/// Splits `key=text` at the first `=`.
pub fn parse_pair(text: &str) -> Result<Pair, String> {
    match text.split_once('=') {
        Some((key, value)) => Ok(Pair {
            key: key.to_owned(),
            value: value.to_owned(),
        }),
        None => Err(format!("`{text}` is not written `key=text`")),
    }
}

/// What narrows a listing of affairs; the conditions given are combined with
/// AND. A tag and a classification belong to claims, so an affair listing
/// does not take them: giving one is a usage error, not a condition that is
/// taken and ignored.
#[derive(Debug, Args)]
pub struct AffairFilterArgs {
    /// Only the affairs this subject was present at (a name, an id or an id
    /// prefix).
    #[arg(long, value_name = "SUBJECT")]
    pub subject: Option<String>,
    /// Only the affairs this period holds.
    #[arg(long, value_name = "PERIOD")]
    pub period: Option<String>,
    /// Only the affairs that carry this word.
    #[arg(long, value_name = "KIND=TEXT", value_parser = parse_pair)]
    pub word: Option<Pair>,
}

/// What narrows a listing of claims; the conditions given are combined with
/// AND.
#[derive(Debug, Args)]
pub struct FilterArgs {
    /// Only what concerns this subject (a name, an id or an id prefix).
    #[arg(long, value_name = "SUBJECT")]
    pub subject: Option<String>,
    /// Only what this period holds, or claims standing on it.
    #[arg(long, value_name = "PERIOD")]
    pub period: Option<String>,
    /// Only claims with this classification.
    #[arg(long, value_name = "NAME=VALUE", value_parser = parse_pair)]
    pub classification: Option<Pair>,
    /// Only claims with this tag.
    #[arg(long, value_name = "LABEL")]
    pub tag: Option<String>,
}

/// The commands on subjects.
#[derive(Debug, Subcommand)]
pub enum SubjectCommand {
    /// Add a subject.
    Add {
        /// Its name.
        name: String,
        /// A mark it carries; repeat for more.
        #[arg(long = "mark", value_name = "LABEL")]
        marks: Vec<String>,
    },
    /// Give a subject a new name; the present name becomes another name.
    Rename {
        /// The subject (a name, an id or an id prefix).
        subject: String,
        /// The new name.
        name: String,
        #[command(flatten)]
        expect: Expect,
    },
    /// Let a subject answer also to another name.
    Alias {
        /// The subject.
        subject: String,
        /// The other name.
        name: String,
        #[command(flatten)]
        expect: Expect,
    },
    /// Let a subject give up one of its other names. Name the subject by its
    /// id when two subjects answer to the name.
    Unalias {
        /// The subject.
        subject: String,
        /// The other name to give up.
        name: String,
        #[command(flatten)]
        expect: Expect,
    },
    /// Set the marks of a subject, in place of the present ones.
    Mark {
        /// The subject.
        subject: String,
        /// A mark; repeat for more, none to clear them.
        #[arg(long = "mark", value_name = "LABEL")]
        marks: Vec<String>,
        #[command(flatten)]
        expect: Expect,
    },
    /// List the subjects, one per line.
    List,
    /// Show a subject, its versions and the claims about it.
    Show {
        /// The subject.
        subject: String,
    },
}

/// The commands on periods.
#[derive(Debug, Subcommand)]
pub enum PeriodCommand {
    /// Make a period, unopened unless `--open` is given.
    ///
    /// A period stores no date: when it happened is read from the affairs
    /// placed in it and in the periods within it, and `period list` shows
    /// it. There is no need to record the days in a word.
    New {
        /// Its name.
        name: String,
        /// The wider period it lies within.
        #[arg(long, value_name = "PERIOD")]
        within: Option<String>,
        /// A subject attached to it; repeat for more.
        #[arg(long = "subject", value_name = "SUBJECT")]
        subjects: Vec<String>,
        /// A word it carries; repeat for more.
        #[arg(long = "word", value_name = "KIND=TEXT", value_parser = parse_pair)]
        words: Vec<Pair>,
        /// Open it once it is made.
        #[arg(long)]
        open: bool,
    },
    /// Open a period (a closed one can be opened again).
    Open {
        /// The period (a name, an id or an id prefix).
        period: String,
        #[command(flatten)]
        expect: Expect,
    },
    /// Close an open period.
    Close {
        /// The period.
        period: String,
        #[command(flatten)]
        expect: Expect,
    },
    /// Give a period a new name.
    Rename {
        /// The period.
        period: String,
        /// The new name.
        name: String,
        #[command(flatten)]
        expect: Expect,
    },
    /// Let a period lie within a wider period.
    Within {
        /// The period.
        period: String,
        /// The wider period.
        wider: String,
        #[command(flatten)]
        expect: Expect,
    },
    /// Let a period lie within no wider period.
    TakeOut {
        /// The period.
        period: String,
        #[command(flatten)]
        expect: Expect,
    },
    /// Set the subjects attached to a period, in place of the present ones.
    Subjects {
        /// The period.
        period: String,
        /// A subject; repeat for more, none to clear them.
        #[arg(long = "subject", value_name = "SUBJECT")]
        subjects: Vec<String>,
        #[command(flatten)]
        expect: Expect,
    },
    /// Set the words of a period, in place of the present ones.
    ///
    /// The days of a period are not a word: they are read from its affairs.
    Words {
        /// The period.
        period: String,
        /// A word; repeat for more, none to clear them.
        #[arg(long = "word", value_name = "KIND=TEXT", value_parser = parse_pair)]
        words: Vec<Pair>,
        #[command(flatten)]
        expect: Expect,
    },
    /// List the periods in the order their affairs happened, one per line.
    ///
    /// Each line has the days the period's affairs cover, those of the
    /// periods within it included, or `no affairs`. A period is followed by
    /// the periods within it, indented. Periods with no affairs come last.
    List {
        /// Only the periods open now.
        #[arg(long)]
        open: bool,
    },
    /// Show a period, its versions and what it holds.
    Show {
        /// The period.
        period: String,
    },
}

/// The commands on affairs.
#[derive(Debug, Subcommand)]
pub enum AffairCommand {
    /// Write an affair from a file, placed in the periods named.
    #[command(after_help = crate::input::AFFAIR_FILE_HELP)]
    Write {
        /// The affair file (TOML).
        #[arg(long, value_name = "PATH")]
        file: PathBuf,
        /// A period to place it in, besides those the file names; repeat for
        /// more.
        #[arg(long = "in", value_name = "PERIOD")]
        periods: Vec<String>,
    },
    /// Place an affair already written in further periods.
    Place {
        /// The affair (an id or an id prefix).
        affair: String,
        /// A period to place it in; repeat for more.
        #[arg(long = "in", value_name = "PERIOD", required = true)]
        periods: Vec<String>,
    },
    /// List the affairs in reading order, one per line.
    List {
        #[command(flatten)]
        filter: AffairFilterArgs,
    },
    /// Show an affair, its periods, who was present and what stands on it.
    Show {
        /// The affair.
        affair: String,
    },
    /// List the affairs no claim has ever stood on.
    Loose {
        #[command(flatten)]
        filter: AffairFilterArgs,
    },
}

/// Which claims a listing shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StateFilter {
    /// The claims that hold now.
    Current,
    /// The retired claims.
    Retired,
    /// Every claim.
    All,
}

/// The commands on claims.
#[derive(Debug, Subcommand)]
pub enum ClaimCommand {
    /// Write a claim from a file.
    #[command(after_help = crate::input::CLAIM_FILE_HELP)]
    Write {
        /// The claim file (TOML).
        #[arg(long, value_name = "PATH")]
        file: PathBuf,
    },
    /// Make the next version of a claim hold what a file says.
    #[command(after_help = crate::input::CLAIM_FILE_HELP)]
    Reword {
        /// The claim (an id or an id prefix).
        claim: String,
        /// The claim file (TOML), without `tags`.
        #[arg(long, value_name = "PATH")]
        file: PathBuf,
        #[command(flatten)]
        expect: Expect,
    },
    /// Set the tags of a claim, in place of the present ones.
    Tag {
        /// The claim.
        claim: String,
        /// A tag; repeat for more, none to clear them.
        #[arg(long = "tag", value_name = "LABEL")]
        tags: Vec<String>,
        #[command(flatten)]
        expect: Expect,
    },
    /// Retire a claim for a reason, optionally into the claim that replaced it.
    Retire {
        /// The claim.
        claim: String,
        /// Why it is retired.
        #[arg(long, value_name = "TEXT")]
        reason: String,
        /// The claim that replaced it, already written.
        #[arg(long, value_name = "CLAIM")]
        into: Option<String>,
        #[command(flatten)]
        expect: Expect,
    },
    /// Make a retired claim current again.
    Reinstate {
        /// The claim.
        claim: String,
        #[command(flatten)]
        expect: Expect,
    },
    /// Write a new claim from a file and retire the old one into it.
    #[command(after_help = crate::input::CLAIM_FILE_HELP)]
    Replace {
        /// The claim to retire.
        claim: String,
        /// Why it is retired.
        #[arg(long, value_name = "TEXT")]
        reason: String,
        /// The file of the new claim (TOML).
        #[arg(long, value_name = "PATH")]
        file: PathBuf,
        #[command(flatten)]
        expect: Expect,
    },
    /// List claims, one per line.
    List {
        /// Which claims.
        #[arg(long, value_enum, default_value_t = StateFilter::Current)]
        state: StateFilter,
        #[command(flatten)]
        filter: FilterArgs,
    },
    /// Show a claim: its versions, the chain to what holds now, what it
    /// replaced, and who was present at its grounds.
    Show {
        /// The claim.
        claim: String,
    },
}
