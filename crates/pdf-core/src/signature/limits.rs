//! What the signatures of a document allow to change, taken together, before a change is
//! made (section 6.17, ADR 0053). [`super::changes`] judges the changes in a file by the same
//! rules; here they are held against what an operation is about to do.
//!
//! Only what a signer said counts: a certification's limit (`/DocMDP`, or `/P` in a field's
//! `/Lock`) and the fields a signature locks. An ordinary signature sets none.

use std::collections::BTreeMap;

use mupdf::pdf::{PdfDocument, PdfObject};

use super::changes::{ChangeKind, Limits, Locked, limits_of};
use crate::error::{Error, Result};
use crate::{forms, objects};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditLimits {
    /// The least any signature allows: 1 nothing, 2 filling in and signing, 3 annotations
    /// too. `None` if none says.
    pub permission: Option<u8>,
    locked: Vec<Locked>,
}

impl EditLimits {
    pub fn read(doc: &PdfDocument) -> Result<EditLimits> {
        let mut out = EditLimits::default();
        for (widget, value) in super::signed_fields(doc)? {
            let limits = limits_of(&value, &forms::field_of(&widget)?)?;
            if let Some(p) = limits.permission {
                out.permission = Some(out.permission.map_or(p, |q| q.min(p)));
            }
            if limits.locked != Locked::None {
                out.locked.push(limits.locked);
            }
        }
        Ok(out)
    }

    pub fn is_empty(&self) -> bool {
        self.permission.is_none() && self.locked.is_empty()
    }

    fn locks(&self, name: &str) -> bool {
        self.locked.iter().any(|l| l.holds(name))
    }

    /// Refuses a change of this kind if a signature doesn't allow it.
    pub fn check(&self, kind: ChangeKind) -> Result<()> {
        let allowed = self.permission.is_none_or(|p| {
            let limits = Limits {
                permission: Some(p),
                locked: Locked::None,
            };
            limits.allow(&kind, None)
        });
        if allowed {
            Ok(())
        } else {
            Err(Error::SignatureLimits { field: None })
        }
    }

    /// Refuses filling in the field `name` if a signature locks it.
    pub fn check_field(&self, name: &str) -> Result<()> {
        if self.locks(name) {
            return Err(Error::SignatureLimits {
                field: Some(name.to_owned()),
            });
        }
        Ok(())
    }
}

/// The form's fields as they are before a change, to see after it which it touched: scripts
/// and calculations reach fields nobody clicked.
pub struct Fields(BTreeMap<u32, State>);

#[derive(PartialEq)]
struct State {
    name: String,
    value: String,
    /// Everything else a field says: a change of it is no filling in.
    rest: String,
}

impl Fields {
    pub fn read(doc: &PdfDocument) -> Result<Fields> {
        let mut out = BTreeMap::new();
        let fields = forms::acro_form(doc)?
            .map(|f| f.get_dict("Fields"))
            .transpose()?
            .flatten();
        let Some(fields) = fields else {
            return Ok(Fields(out));
        };
        for root in objects::array_items(&fields)? {
            for widget in forms::widgets_of(&root)? {
                if let Some(num) = forms::object_number(&widget)? {
                    out.insert(num, State::of(&widget)?);
                }
            }
        }
        Ok(Fields(out))
    }

    /// Refuses what changed from `self` to the fields of `doc` if `limits` don't allow it.
    pub fn check(&self, doc: &PdfDocument, limits: &EditLimits) -> Result<()> {
        let now = Fields::read(doc)?;
        for (num, state) in &now.0 {
            let Some(before) = self.0.get(num) else {
                limits.check(ChangeKind::FieldAdded)?;
                continue;
            };
            if before.value != state.value {
                limits.check_field(&state.name)?;
            }
            if before.rest != state.rest {
                limits.check(ChangeKind::FieldChanged)?;
            }
        }
        if self.0.keys().any(|num| !now.0.contains_key(num)) {
            limits.check(ChangeKind::FieldChanged)?;
        }
        Ok(())
    }
}

impl State {
    /// A widget with the fields above it, whose keys are told apart as `changes.rs` does.
    fn of(widget: &PdfObject) -> Result<State> {
        let mut out = State {
            name: forms::full_name(widget)?,
            value: String::new(),
            rest: String::new(),
        };
        let mut node = Some(widget.clone());
        for _ in 0..forms::MAX_DEPTH {
            let Some(at) = node else { break };
            for (key, value) in objects::dict_entries(&at)? {
                let key = key.as_name()?;
                let part = match key.as_slice() {
                    b"V" | b"AS" | b"I" | b"RV" => &mut out.value,
                    // Its look follows its value; the others say nothing of it.
                    b"AP" | b"M" | b"Kids" | b"StructParent" | b"P" | b"Parent" => continue,
                    _ => &mut out.rest,
                };
                part.push_str(&String::from_utf8_lossy(&key));
                part.push(' ');
                part.push_str(&value.to_string());
                part.push('\n');
            }
            node = at.get_dict("Parent")?;
        }
        Ok(out)
    }
}
