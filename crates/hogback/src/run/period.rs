//! `hogback period ...`: make, open, close, rename, nest, attach, list and
//! show periods.

use hogback_core::app::{
    ChangePeriod, NewPeriod, PeriodChange, change_period, change_period_in_schema,
    make_period_in_schema as make_period,
};
use hogback_core::domain::{Name, Period, PeriodState, periods_in_time};
use hogback_core::infra::UuidIds;

use crate::cli::{Expect, Pair, PeriodCommand};
use crate::error::CliError;
use crate::input;
use crate::resolve;
use crate::view::{PeriodInTimeRow, PeriodList, PeriodShow, View, Written, WrittenItem};

use super::{Session, expected};

/// Runs one period command.
pub(super) fn run(at: &Session, command: &PeriodCommand) -> Result<View, CliError> {
    match command {
        PeriodCommand::New {
            name,
            within,
            subjects,
            words,
            open,
        } => {
            let new = NewPeriod {
                name: Name::new(name)?,
                subjects: resolve::all(&at.book, subjects, resolve::subject)?,
                words: input::words(words)?,
                within: within
                    .as_deref()
                    .map(|text| resolve::period(&at.book, text))
                    .transpose()?,
            };
            make(at, new, *open)
        }
        PeriodCommand::Open { period, expect } => change(at, period, expect, PeriodChange::Open),
        PeriodCommand::Close { period, expect } => change(at, period, expect, PeriodChange::Close),
        PeriodCommand::Rename {
            period,
            name,
            expect,
        } => change(at, period, expect, PeriodChange::Rename(Name::new(name)?)),
        PeriodCommand::Within {
            period,
            wider,
            expect,
        } => {
            let wider = resolve::period(&at.book, wider)?;
            change(at, period, expect, PeriodChange::PlaceWithin(wider))
        }
        PeriodCommand::TakeOut { period, expect } => {
            change(at, period, expect, PeriodChange::TakeOut)
        }
        PeriodCommand::Subjects {
            period,
            subjects,
            expect,
        } => {
            let subjects = resolve::all(&at.book, subjects, resolve::subject)?;
            change(at, period, expect, PeriodChange::SetSubjects(subjects))
        }
        PeriodCommand::Words {
            period,
            words,
            expect,
        } => set_words(at, period, words, expect),
        PeriodCommand::List { open } => Ok(list(at, *open)),
        PeriodCommand::Show { period } => show(at, period),
    }
}

/// Makes a period and, when `open`, opens it.
fn make(at: &Session, new: NewPeriod, open: bool) -> Result<View, CliError> {
    let made = make_period(&at.ledger, &UuidIds, new)?;
    let mut written = vec![WrittenItem::period(&made)];
    if open {
        let opening = ChangePeriod {
            period: made.id(),
            expected: made.version(),
            change: PeriodChange::Open,
        };
        let opened = change_period(&at.ledger, opening).map_err(|source| {
            CliError::MadeNotOpened {
                period: made.id(),
                source: Box::new(source),
            }
            .after_writing(WrittenItem::period(&made))
        })?;
        written.push(WrittenItem::period(&opened));
    }
    Ok(View::Written(Written::new(written)))
}

fn set_words(
    at: &Session,
    period: &str,
    words: &[Pair],
    expect: &Expect,
) -> Result<View, CliError> {
    let words = input::words(words)?;
    change(at, period, expect, PeriodChange::SetWords(words))
}

fn change(
    at: &Session,
    period: &str,
    expect: &Expect,
    change: PeriodChange,
) -> Result<View, CliError> {
    let period = resolve::period(&at.book, period)?;
    let latest = at.book.ledger().latest_period(period).map(Period::version);
    let next = change_period_in_schema(
        &at.ledger,
        ChangePeriod {
            period,
            expected: expected(expect, latest)?,
            change,
        },
    )?;
    Ok(View::Written(Written::new(vec![WrittenItem::period(
        &next,
    )])))
}

fn list(at: &Session, open_only: bool) -> View {
    let ledger = at.book.ledger();
    let course = periods_in_time(ledger);
    let rows: Vec<PeriodInTimeRow> = if open_only {
        course
            .iter()
            .filter(|line| line.period().state() == PeriodState::Open)
            .map(|line| PeriodInTimeRow::new(ledger, line).flat())
            .collect()
    } else {
        course
            .iter()
            .map(|line| PeriodInTimeRow::new(ledger, line))
            .collect()
    };
    View::Periods(PeriodList::new(rows))
}

fn show(at: &Session, text: &str) -> Result<View, CliError> {
    let id = resolve::period(&at.book, text)?;
    let view = at.book.period(id).ok_or_else(|| CliError::NotFound {
        kind: "period",
        id: id.to_string(),
    })?;
    Ok(View::Period(Box::new(PeriodShow::new(
        at.book.ledger(),
        &view,
    ))))
}
