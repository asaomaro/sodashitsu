//! Pure current-document edits. Planning neither writes files nor grants execution.
use super::{Document, ENTRIES_MAX, Entry, Error, Scope, identifier};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistrationEditKind {
    Add,
    Replace,
    Remove,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditError {
    InvalidInput,
    EntryExists,
    EntryMissing,
    Scope,
    Limit,
}
impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidInput => "invalid registration edit",
            Self::EntryExists => "registration identifier already exists",
            Self::EntryMissing => "registration identifier is missing",
            Self::Scope => "registration edit scope mismatch",
            Self::Limit => "registration edit exceeds limits",
        })
    }
}
impl std::error::Error for EditError {}

#[derive(Clone, PartialEq, Eq)]
pub enum RegistrationEdit {
    Add(Box<Entry>),
    Replace { id: String, entry: Box<Entry> },
    Remove { id: String },
}
impl fmt::Debug for RegistrationEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegistrationEdit")
            .field("kind", &self.kind())
            .finish_non_exhaustive()
    }
}
impl RegistrationEdit {
    pub fn add(entry: Entry) -> Self {
        Self::Add(Box::new(entry))
    }
    pub fn replace(id: impl Into<String>, entry: Entry) -> Self {
        Self::Replace {
            id: id.into(),
            entry: Box::new(entry),
        }
    }
    pub fn remove(id: impl Into<String>) -> Self {
        Self::Remove { id: id.into() }
    }
    pub fn kind(&self) -> RegistrationEditKind {
        match self {
            Self::Add(_) => RegistrationEditKind::Add,
            Self::Replace { .. } => RegistrationEditKind::Replace,
            Self::Remove { .. } => RegistrationEditKind::Remove,
        }
    }
    pub fn id(&self) -> &str {
        match self {
            Self::Add(entry) => entry.id(),
            Self::Replace { id, .. } | Self::Remove { id } => id,
        }
    }
    pub fn entry(&self) -> Option<&Entry> {
        match self {
            Self::Add(entry) | Self::Replace { entry, .. } => Some(entry),
            Self::Remove { .. } => None,
        }
    }
    pub(crate) fn validate(&self, scope: Scope) -> Result<(), EditError> {
        if !identifier(self.id()) || self.entry().is_some_and(|entry| entry.id() != self.id()) {
            return Err(EditError::InvalidInput);
        }
        if self.entry().is_some_and(|entry| entry.scope() != scope) {
            return Err(EditError::Scope);
        }
        Ok(())
    }
}
impl Document {
    /// A normal new current document; it is not a fallback for an invalid file.
    pub fn empty() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
    pub fn plan_edit(&self, scope: Scope, edit: &RegistrationEdit) -> Result<Self, EditError> {
        edit.validate(scope)?;
        if self.entries.iter().any(|entry| entry.scope() != scope) {
            return Err(EditError::Scope);
        }
        let position = self
            .entries
            .iter()
            .position(|entry| entry.id() == edit.id());
        let mut entries = self.entries.clone();
        match edit {
            RegistrationEdit::Add(entry) => {
                if position.is_some() {
                    return Err(EditError::EntryExists);
                }
                if entries.len() >= ENTRIES_MAX {
                    return Err(EditError::Limit);
                }
                entries.push((**entry).clone());
            }
            RegistrationEdit::Replace { entry, .. } => {
                entries[position.ok_or(EditError::EntryMissing)?] = (**entry).clone();
            }
            RegistrationEdit::Remove { .. } => {
                entries.remove(position.ok_or(EditError::EntryMissing)?);
            }
        }
        let document = Self { entries };
        document.to_json().map_err(|error| match error {
            Error::Limit => EditError::Limit,
            _ => EditError::InvalidInput,
        })?;
        Ok(document)
    }
}
