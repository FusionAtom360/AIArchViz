//! Renaming (T-618; spec 3.1, 10): library assets, which are element types
//! and materials, and equipment items. A texture set has no name of its own:
//! it is listed under its material's (DEC-431).

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::document::Document;
use crate::identity::Uuid;

/// Gives an element type, a material or an equipment item a name. An item's
/// own name overrides its type's; null takes it off the item again. A type
/// and a material always have a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenameEntity {
    pub entity: Uuid,
    pub name: Option<String>,
}

pub(crate) fn rename_entity(doc: &mut Document, args: &RenameEntity) -> Result<(), CommandError> {
    let invalid = |why: &str| CommandError::InvalidArguments(why.into());
    if args.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
        return Err(invalid("a name cannot be blank"));
    }
    if let Some(item) = doc.occurrences.get_mut(&args.entity) {
        item.name.clone_from(&args.name);
        return Ok(());
    }
    let slot = if let Some(t) = doc.element_types.get_mut(&args.entity) {
        &mut t.name
    } else if let Some(m) = doc.materials.get_mut(&args.entity) {
        &mut m.name
    } else {
        return Err(CommandError::UnknownEntity(args.entity));
    };
    let Some(name) = &args.name else {
        return Err(invalid("a type and a material need a name"));
    };
    slot.clone_from(name);
    Ok(())
}

impl Document {
    /// What equipment item `id` is called: its own name, else its type's.
    /// None without such an item, or without its type.
    pub fn item_name(&self, id: Uuid) -> Option<&str> {
        let item = self.occurrences.get(&id)?;
        match &item.name {
            Some(own) => Some(own),
            None => self
                .element_types
                .get(&item.element_type)
                .map(|t| t.name.as_str()),
        }
    }
}

#[cfg(test)]
mod tests;
