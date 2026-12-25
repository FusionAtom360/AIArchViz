//! The action sum type and the wire form of a command.

use super::*;

/// The v1 command set (8.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(
    tag = "kind",
    content = "args",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Action {
    CreateNode(CreateNode),
    CreateWall(CreateWall),
    SplitWall(SplitWall),
    MergeWalls(MergeWalls),
    SetWallLayers(SetWallLayers),
    MoveWall(MoveWall),
    CreateOpening(CreateOpening),
    MoveOpening(MoveOpening),
    PlaceOccurrence(PlaceOccurrence),
    MoveOccurrence(MoveOccurrence),
    RotateOccurrence(RotateOccurrence),
    DeleteEntity(DeleteEntity),
    AddConstraint(AddConstraint),
    RemoveConstraint(RemoveConstraint),
    SetConstraintValue(SetConstraintValue),
    SetStorey(SetStorey),
    ApplyOperator(ApplyOperator),
    RemoveOperator(RemoveOperator),
    SetVariantSelection(SetVariantSelection),
    SetProjectUnits(SetProjectUnits),
    SetSite(SetSite),
    CreateDatum(CreateDatum),
    CreateMaterial(CreateMaterial),
    CreateSpace(CreateSpace),
    CreateSlab(CreateSlab),
    CreateCeiling(CreateCeiling),
    CreateRoof(CreateRoof),
    CreateElementType(CreateElementType),
    CreateUnderlay(CreateUnderlay),
    SetUnderlayCalibration(SetUnderlayCalibration),
    SetWallFunction(SetWallFunction),
    AcknowledgeViolations(AcknowledgeViolations),
    SetOpeningSize(SetOpeningSize),
    SetOpeningStyle(SetOpeningStyle),
    SetOpeningSwing(SetOpeningSwing),
    SetSpace(SetSpace),
    SetSlab(SetSlab),
    SetCeiling(SetCeiling),
    SetWallTop(SetWallTop),
    SetRoof(SetRoof),
    SetVariantSlot(SetVariantSlot),
    CreateLightingPreset(CreateLightingPreset),
    ImportMaterial(Box<ImportMaterial>),
    ImportModel(Box<ImportModel>),
    ReplaceAsset(Box<ReplaceAsset>),
    ImportLightProfile(Box<ImportLightProfile>),
    SetMaterial(SetMaterial),
    SetOccurrenceType(SetOccurrenceType),
    SetSurfaceMaterial(SetSurfaceMaterial),
    SetCameraBookmark(SetCameraBookmark),
    SetWalkStart(SetWalkStart),
    RenameEntity(RenameEntity),
}

impl Action {
    /// The `kind` string of this action.
    pub fn kind(&self) -> &'static str {
        match self {
            Action::CreateNode(_) => "create_node",
            Action::CreateWall(_) => "create_wall",
            Action::SplitWall(_) => "split_wall",
            Action::MergeWalls(_) => "merge_walls",
            Action::SetWallLayers(_) => "set_wall_layers",
            Action::MoveWall(_) => "move_wall",
            Action::CreateOpening(_) => "create_opening",
            Action::MoveOpening(_) => "move_opening",
            Action::PlaceOccurrence(_) => "place_occurrence",
            Action::MoveOccurrence(_) => "move_occurrence",
            Action::RotateOccurrence(_) => "rotate_occurrence",
            Action::DeleteEntity(_) => "delete_entity",
            Action::AddConstraint(_) => "add_constraint",
            Action::RemoveConstraint(_) => "remove_constraint",
            Action::SetConstraintValue(_) => "set_constraint_value",
            Action::SetStorey(_) => "set_storey",
            Action::ApplyOperator(_) => "apply_operator",
            Action::RemoveOperator(_) => "remove_operator",
            Action::SetVariantSelection(_) => "set_variant_selection",
            Action::SetProjectUnits(_) => "set_project_units",
            Action::SetSite(_) => "set_site",
            Action::CreateDatum(_) => "create_datum",
            Action::CreateMaterial(_) => "create_material",
            Action::CreateSpace(_) => "create_space",
            Action::CreateSlab(_) => "create_slab",
            Action::CreateCeiling(_) => "create_ceiling",
            Action::CreateRoof(_) => "create_roof",
            Action::CreateElementType(_) => "create_element_type",
            Action::CreateUnderlay(_) => "create_underlay",
            Action::SetUnderlayCalibration(_) => "set_underlay_calibration",
            Action::SetWallFunction(_) => "set_wall_function",
            Action::AcknowledgeViolations(_) => "acknowledge_violations",
            Action::SetOpeningSize(_) => "set_opening_size",
            Action::SetOpeningStyle(_) => "set_opening_style",
            Action::SetOpeningSwing(_) => "set_opening_swing",
            Action::SetSpace(_) => "set_space",
            Action::SetSlab(_) => "set_slab",
            Action::SetCeiling(_) => "set_ceiling",
            Action::SetWallTop(_) => "set_wall_top",
            Action::SetRoof(_) => "set_roof",
            Action::SetVariantSlot(_) => "set_variant_slot",
            Action::CreateLightingPreset(_) => "create_lighting_preset",
            Action::ImportMaterial(_) => "import_material",
            Action::ImportModel(_) => "import_model",
            Action::ReplaceAsset(_) => "replace_asset",
            Action::ImportLightProfile(_) => "import_light_profile",
            Action::SetMaterial(_) => "set_material",
            Action::SetOccurrenceType(_) => "set_occurrence_type",
            Action::SetSurfaceMaterial(_) => "set_surface_material",
            Action::SetCameraBookmark(_) => "set_camera_bookmark",
            Action::SetWalkStart(_) => "set_walk_start",
            Action::RenameEntity(_) => "rename_entity",
        }
    }
}

/// The flat wire form of a command (8.1).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    id: Uuid,
    idempotency_key: Uuid,
    kind: String,
    args: Value,
}

impl schemars::JsonSchema for Command {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Command".into()
    }

    /// Action's schema with `id` and `idempotency_key` added to every
    /// variant: the flat wire form of 8.1.
    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let mut schema = <Action as schemars::JsonSchema>::json_schema(generator);
        let uuid = serde_json::to_value(generator.subschema_for::<Uuid>()).unwrap_or(Value::Null);
        if let Some(object) = schema.as_object_mut() {
            if let Some(branches) = object.get_mut("oneOf").and_then(Value::as_array_mut) {
                for branch in branches.iter_mut().filter_map(Value::as_object_mut) {
                    if let Some(props) = branch.get_mut("properties").and_then(Value::as_object_mut)
                    {
                        props.insert("id".into(), uuid.clone());
                        props.insert("idempotency_key".into(), uuid.clone());
                    }
                    if let Some(required) = branch.get_mut("required").and_then(Value::as_array_mut)
                    {
                        required.push("id".into());
                        required.push("idempotency_key".into());
                    }
                }
            }
            object.insert(
                "description".into(),
                "One command (8.1): {id, kind, args, idempotency_key}.".into(),
            );
        }
        schema
    }
}

impl Serialize for Command {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error;
        let tagged = serde_json::to_value(&self.action).map_err(S::Error::custom)?;
        let args = tagged.get("args").cloned().unwrap_or(Value::Null);
        Wire {
            id: self.id,
            idempotency_key: self.idempotency_key,
            kind: self.action.kind().to_string(),
            args,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Command {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let wire = Wire::deserialize(deserializer)?;
        let tagged = serde_json::json!({ "kind": wire.kind, "args": wire.args });
        let action = serde_json::from_value(tagged).map_err(D::Error::custom)?;
        Ok(Command {
            id: wire.id,
            idempotency_key: wire.idempotency_key,
            action,
        })
    }
}
