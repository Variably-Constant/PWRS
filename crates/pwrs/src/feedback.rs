//! Feedback providers: suggestions PowerShell shows after a command line
//! fails, or names a command that does not exist, from `#[feedback]`
//! functions.
//!
//! PowerShell 7.6 and later show them. PowerShell 7.4 and 7.5 show them
//! once the user enables the experimental feature `PSFeedbackProvider`,
//! and Windows PowerShell has none. A module registers its providers when
//! it first loads in the process and removes them when it unloads.
//!
//! PowerShell asks every provider at once, each on a thread of its own
//! pool, and waits a second for them. So a provider reads only the
//! [`FeedbackContext`] it is given, touches no pipeline, and answers
//! quickly. An `Err` is dropped, as PowerShell drops a compiled provider
//! that throws, and the provider shows nothing that time.

use crate::{ErrorCategory, PsResult};

/// `FeedbackTrigger.Success`: the command line succeeded.
pub const TRIGGER_SUCCESS: u32 = 1;
/// `FeedbackTrigger.CommandNotFound`: it named a command that does not
/// exist.
pub const TRIGGER_COMMAND_NOT_FOUND: u32 = 2;
/// `FeedbackTrigger.Error`: it failed. PowerShell counts a command that
/// does not exist as an error, so this includes
/// [`TRIGGER_COMMAND_NOT_FOUND`].
pub const TRIGGER_ERROR: u32 = 6;

/// What ended the command line a provider is asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackTrigger {
    /// It succeeded.
    Success,
    /// It named a command that does not exist.
    CommandNotFound,
    /// It failed in another way.
    Error,
}

impl FeedbackTrigger {
    /// The trigger PowerShell's `FeedbackTrigger` value names.
    pub(crate) fn from_flags(flags: u32) -> FeedbackTrigger {
        if flags == TRIGGER_SUCCESS {
            FeedbackTrigger::Success
        } else if flags == TRIGGER_COMMAND_NOT_FOUND {
            FeedbackTrigger::CommandNotFound
        } else {
            FeedbackTrigger::Error
        }
    }
}

/// The error that ended the command line, read from its record.
#[derive(Clone, Debug)]
pub struct FeedbackError {
    /// The record's `FullyQualifiedErrorId`, such as
    /// `PathNotFound,Microsoft.PowerShell.Commands.GetItemCommand`.
    pub id: String,
    pub category: ErrorCategory,
    /// Its exception's message.
    pub message: String,
    /// Its exception's type name, such as
    /// `System.Management.Automation.ItemNotFoundException`.
    pub exception_type: String,
}

/// What a provider is asked about.
#[derive(Clone, Debug)]
pub struct FeedbackContext {
    pub trigger: FeedbackTrigger,
    /// The command line as it was typed.
    pub command_line: String,
    /// The current location, as `$PWD` shows it.
    pub location: String,
    /// The error that ended the command line; `None` after a success.
    pub last_error: Option<FeedbackError>,
}

/// How PowerShell lays out a feedback's actions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FeedbackLayout {
    /// One action per line.
    #[default]
    Portrait,
    /// The actions side by side.
    Landscape,
}

/// What a provider shows: a header, the actions it suggests, each a
/// command or a step, and an optional footer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feedback {
    pub header: String,
    pub actions: Vec<String>,
    pub footer: Option<String>,
    pub layout: FeedbackLayout,
}

impl Feedback {
    /// A feedback with a header and its actions, one per line, and no
    /// footer.
    pub fn new(header: impl Into<String>, actions: Vec<String>) -> Feedback {
        Feedback { header: header.into(), actions, footer: None, layout: FeedbackLayout::Portrait }
    }

    pub fn with_footer(mut self, footer: impl Into<String>) -> Feedback {
        self.footer = Some(footer.into());
        self
    }

    /// Lays the actions out side by side.
    pub fn landscape(mut self) -> Feedback {
        self.layout = FeedbackLayout::Landscape;
        self
    }
}

/// One `#[feedback]` function. The macro implements this on a unit struct
/// named after the function, which `export_module!` lists under
/// `feedback`.
pub trait FeedbackFn: 'static {
    /// The name PowerShell shows above the provider's feedback.
    const NAME: &'static str;
    const DESCRIPTION: &'static str;
    /// The `FeedbackTrigger` flags the provider answers to.
    const TRIGGER: u32;
    fn feedback(ctx: &FeedbackContext) -> PsResult<Option<Feedback>>;
}

/// Registry entry; the index in the module's table is the provider's id.
pub struct FeedbackEntry {
    pub name: &'static str,
    pub description: &'static str,
    pub trigger: u32,
    pub run: fn(&FeedbackContext) -> PsResult<Option<Feedback>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_trigger_values_name_the_trigger_a_provider_is_called_for() {
        assert_eq!(FeedbackTrigger::from_flags(TRIGGER_SUCCESS), FeedbackTrigger::Success);
        assert_eq!(FeedbackTrigger::from_flags(TRIGGER_COMMAND_NOT_FOUND), FeedbackTrigger::CommandNotFound);
        assert_eq!(FeedbackTrigger::from_flags(TRIGGER_ERROR), FeedbackTrigger::Error);
        assert_eq!(TRIGGER_ERROR & TRIGGER_COMMAND_NOT_FOUND, TRIGGER_COMMAND_NOT_FOUND);
    }

    #[test]
    fn a_feedback_is_portrait_without_a_footer_until_told_otherwise() {
        let f = Feedback::new("Did you mean", vec!["Get-Item".to_string()]);
        assert_eq!((f.layout, f.footer.as_deref()), (FeedbackLayout::Portrait, None));
        let f = f.with_footer("see Get-Help").landscape();
        assert_eq!((f.layout, f.footer.as_deref()), (FeedbackLayout::Landscape, Some("see Get-Help")));
    }
}
