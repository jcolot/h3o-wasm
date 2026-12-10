//! Errors thrown to JS: `Error` objects with the same `code` and message as
//! h3-js. See <https://h3geo.org/docs/library/errors#table-of-error-codes>.

use h3o::error::{CompactionError, DissolutionError, LocalIjError};
use js_sys::{Error, Reflect};
use wasm_bindgen::prelude::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub(crate) enum Code {
    Failed = 1,
    Domain = 2,
    LatLngDomain = 3,
    ResDomain = 4,
    CellInvalid = 5,
    DirEdgeInvalid = 6,
    VertexInvalid = 8,
    Pentagon = 9,
    DuplicateInput = 10,
    NotNeighbors = 11,
    ResMismatch = 12,
    MemoryAlloc = 13,
    OptionInvalid = 15,
    BaseCellDomain = 17,
    DigitDomain = 18,
    DeletedDigit = 19,
    // Errors of the h3-js bindings, not of the H3 library.
    UnknownUnit = 1000,
    ArrayLength = 1001,
}

impl Code {
    const fn message(self) -> &'static str {
        match self {
            Self::Failed => {
                "The operation failed but a more specific error is not available"
            }
            Self::Domain => "Argument was outside of acceptable range",
            Self::LatLngDomain => {
                "Latitude or longitude arguments were outside of acceptable range"
            }
            Self::ResDomain => {
                "Resolution argument was outside of acceptable range"
            }
            Self::CellInvalid => "Cell argument was not valid",
            Self::DirEdgeInvalid => "Directed edge argument was not valid",
            Self::VertexInvalid => "Vertex argument was not valid",
            Self::Pentagon => "Pentagon distortion was encountered",
            Self::DuplicateInput => "Duplicate input",
            Self::NotNeighbors => "Cell arguments were not neighbors",
            Self::ResMismatch => "Cell arguments had incompatible resolutions",
            Self::MemoryAlloc => "Memory allocation failed",
            Self::OptionInvalid => "Mode or flags argument was not valid",
            Self::BaseCellDomain => {
                "Base cell number was outside of acceptable range"
            }
            Self::DigitDomain => "Child indexing digits invalid",
            Self::DeletedDigit => {
                "Child indexing digits refer to a deleted subsequence"
            }
            Self::UnknownUnit => "Unknown unit",
            Self::ArrayLength => "Array length out of bounds",
        }
    }

    /// The error, with the offending value in its message.
    pub fn with_value(self, value: impl std::fmt::Display) -> JsValue {
        self.build(&format!(", value: {value}"))
    }

    fn build(self, suffix: &str) -> JsValue {
        let code = self as u32;
        let error =
            Error::new(&format!("{} (code: {code}{suffix})", self.message()));
        // Setting a property on a new, extensible object can't fail.
        let _ = Reflect::set(&error, &"code".into(), &code.into());
        error.into()
    }
}

impl From<Code> for JsValue {
    fn from(code: Code) -> Self {
        code.build("")
    }
}

impl From<LocalIjError> for Code {
    fn from(error: LocalIjError) -> Self {
        match error {
            LocalIjError::ResolutionMismatch => Self::ResMismatch,
            LocalIjError::Pentagon => Self::Pentagon,
            _ => Self::Failed,
        }
    }
}

impl From<CompactionError> for Code {
    fn from(error: CompactionError) -> Self {
        match error {
            CompactionError::HeterogeneousResolution => Self::ResMismatch,
            CompactionError::DuplicateInput => Self::DuplicateInput,
            _ => Self::Failed,
        }
    }
}

impl From<DissolutionError> for Code {
    fn from(error: DissolutionError) -> Self {
        match error {
            DissolutionError::UnsupportedResolution => Self::ResMismatch,
            DissolutionError::DuplicateInput => Self::DuplicateInput,
            _ => Self::Failed,
        }
    }
}
