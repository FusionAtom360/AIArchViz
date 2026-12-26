//! C1 core: document model, solver, commands, validation and pure export logic.

// No panics on bad input (CLAUDE.md hard rules, T-199b): outside test code,
// core may not unwrap, expect, panic or index a slice directly.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

mod acknowledge;
mod agent_args;
#[cfg(test)]
mod approximate_tests;
mod assertion;
mod asset;
mod canonical;
mod centered;
mod clearance;
mod color_temperature;
mod command;
mod create;
mod defaults;
mod delete;
mod determine;
mod document;
mod door_zone;
mod duplicate;
mod echo;
mod edit;
mod edit_tools;
mod exportable;
mod fixture_model;
mod geometry;
mod grid;
mod identity;
mod import_light_profile;
mod import_material;
mod import_model;
mod inverse;
mod items;
mod length;
mod lighting_preset;
mod limit;
mod log;
mod measure;
mod mesh_import;
mod model_mesh;
mod model_slot;
mod model_template;
mod mount;
mod opening_model;
mod opening_size;
mod opening_style;
mod operator;
#[cfg(test)]
mod operator_tests;
mod out_of_square;
mod params;
mod proposal;
mod proxy;
pub mod query;
mod rename;
mod replace_asset;
mod report;
mod roof;
mod roof_edit;
mod room_edit;
#[cfg(test)]
mod room_resize_tests;
mod rotate;
mod section;
mod set_material;
mod set_type;
mod site;
mod solver;
mod space;
mod split;
mod surface;
mod template;
mod text_limit;
mod texture_import;
mod tools;
#[cfg(test)]
mod tools_tests;
mod underlay;
mod units;
mod validity;
mod variant_slot;
mod view;
mod viewpoint;
mod wall_top;

pub use acknowledge::AcknowledgeViolations;
pub use agent_args::{AgentArgError, AgentCommands, agent_commands, agent_propose_schema};
pub use assertion::{ClearanceReading, clearance};
pub use asset::{
    AnchoredScale, FootprintAxis, FootprintMismatch, MaterialProblem, NormalizeError, PackageForm,
    Ratio, ScaleAxis, SlotProblem, TOLERANCE_PERCENT, TextureDecision, TextureError,
    TextureProblem, TextureScale, decide_texture, exceeds_box, expected_color_space,
    footprint_mismatch, grown_box, material_package_form, material_problems, model_offset,
    model_slot_problems, normalize_to_axis, package_form, shrink_ratio, texture_set_hash,
    texture_set_problems,
};
pub use canonical::{
    CanonicalError, document_schema_json, from_canonical_json, to_canonical_json, to_pretty_json,
};
pub use clearance::{ClearanceError, ClearanceRequest, clearance_resolve, wall_normal_axis};
pub use color_temperature::{
    color_temperature_group, color_temperature_id, color_temperature_kelvin,
};
pub use command::{
    Action, Command, CommandError, CreateNode, CreateOpening, DimensionTarget, Motion,
    MoveOccurrence, MoveOpening, MoveWall, NoArgs, RemoveConstraint, SetConstraintValue,
    SetProjectUnits, SetStorey, SetVariantSelection, SetWallFunction, SetWallLayers, apply,
};
pub use create::{
    AddConstraint, CreateCeiling, CreateDatum, CreateElementType, CreateMaterial, CreateRoof,
    CreateSlab, CreateSpace, CreateWall, PlaceOccurrence, catalog_material_rows, catalog_materials,
};
pub use defaults::fixtures::COLOR_TEMPERATURES;
pub use defaults::opening_materials::{
    OpeningMaterial, opening_slot_material, opening_slot_material_id,
};
pub use defaults::{
    CATALOG_VERSION, CEILING_HEIGHT, CEILING_THICKNESS, CLEARANCE, EAVE_OVERHANG, EYE_HEIGHT,
    FASCIA_DEPTH, FLOOR_TO_FLOOR, MEASURED_TOLERANCE, MIN_JAMB_DISTANCE, OpeningSize,
    ROOF_THICKNESS, SLAB_THICKNESS, TILE_SIDE, WALL_BASE_OFFSET, interior_wall, opening_size,
    proposed,
};
pub use defaults::{
    GLASS_THICKNESS, LOCK_HEIGHT, LOCK_PROJECTION, LOCK_WIDTH, SASH_DEPTH, SASH_WIDTH,
    SLIDER_SLIDING_END, SLIDER_SLIDING_FACE, WINDOW_FRAME_DEPTH, WINDOW_FRAME_WIDTH,
    WINDOW_SILL_HEIGHT,
};
pub use delete::{DeleteEntity, EntitySet, Undeletable};
pub use determine::{MinimalSet, introduced, minimal_determining_set, structural_determining_set};
pub use document::*;
pub use door_zone::{
    BarnZone, DoorZone, SwingZone, WindowPanes, ZoneShape, door_zone, door_zones, window_panes,
};
pub use duplicate::CopiedItem;
pub use echo::describe_constraint;
pub use echo::describe_opening;
pub use echo::describe_reference;
pub use edit::{Candidate, Case, MoveError, MoveOutcome};
pub use edit_tools::{
    AmbiguityNote, AutoCommit, AutoCommitted, BaselineResult, Choices, Client, CommitResult,
    DetailItem, DimensionResult, EditSession, EditToolError, HeldQuestion, MAX_PENDING,
    MAX_QUESTIONS, Note, OperatorRequest, ProposalPage, ProposalResult, ProposalState,
};
pub use fixture_model::Fixture;
pub use geometry::{
    GeometryError, OpeningProblem, OpeningViolation, Void, WallGeometry, WallProfile, node_joins,
    opening_violations, update_joins, wall_geometry, wall_profiles,
};
pub use identity::{Label, LabelAllocator, LabelError, PROJECT_NAMESPACE, Uuid};
pub use import_light_profile::ImportLightProfile;
pub use import_material::ImportMaterial;
pub use import_model::ImportModel;
pub use inverse::{InverseError, inverse};
pub use items::{Rect, clearance_zone, footprint, height_range, proxy_box};
pub use length::{Length, LengthError};
pub use lighting_preset::CreateLightingPreset;
pub use limit::{COORDINATE_LIMIT, LimitError, check_document_limit};
pub use log::{Event, History, LogEntry, LogError, Snapshot, Staged, log_from_jsonl, log_to_jsonl};
pub use measure::straight_distance;
pub use mesh_import::{ImportedMesh, MAX_OBJ_BYTES, MeshError, TRIANGLE_BUDGET, parse_obj_mm};
pub use model_mesh::{
    MAX_EMISSIVE_STRENGTH, MODEL_UNIT, ModelAlpha, ModelEmission, ModelError, ModelMaterial,
    ModelTextureSlot, ParsedModel, StoredModel, StoredPrimitive, parse_model_text,
};
pub use model_slot::variant_refusal;
pub use model_template::{quarter_turns, template_model};
pub use mount::{Mount, Slope, ceiling_mount};
pub use opening_model::{
    ModelFace, ModelPoint, ModelSolid, OPENING_GENERATORS, OpeningFit, OpeningGenerator,
    OpeningInput, OpeningLeaf, OpeningModel, OpeningModelError, OpeningMotion, OpeningParts,
    OpeningSlot, barn_without_rail, cuboid, opening_fit, opening_model, opening_parts,
};
pub use opening_size::SetOpeningSize;
pub use opening_style::{
    PANEL_COUNTS, SWING_ANGLES, SetOpeningStyle, SetOpeningSwing, StyleRequest, hinge_words,
    slide_side,
};
pub use operator::{
    ApplyOperator, GridTooLarge, MAX_GRID_LIGHTS, OperatorSchema, ParameterSchema, RemoveOperator,
    light_grid_warning, operator_schemas,
};
pub use out_of_square::{
    OutOfSquare, Report as OutOfSquareReport, TieIn, check as check_out_of_square,
};
pub use params::{
    DEPENDENCY_ORDER, Reason, RequiredParameter, Unit, is_provisional, proposed_items,
    required_parameters,
};
pub use proposal::{
    Ambiguity, AmbiguityKind, BaselineValue, Change, CommitError, DeriveError, Derived, DiffEntry,
    Flag, Proposal, ProposeError, ProposedAction, commit, derive, prepare, prepare_grouped,
    propose,
};
pub use proxy::{GYPSUM_BOARD, ProxyValues, Thousandths, Transparency, WOOD_STUD};
pub use rename::RenameEntity;
pub use replace_asset::ReplaceAsset;
pub use report::{LengthChange, ReportError, diff, length_changes};
pub use roof::{RoofGeometry, RoofProblem, derive_roofs, roof_geometry, roof_outline};
pub use roof_edit::SetRoof;
pub use room_edit::{SetCeiling, SetSlab, SetSpace};
pub use rotate::{RotateOccurrence, RotateRefusal, Turns};
pub use section::{SECTION_MARGIN, SECTION_STEP, section_range};
pub use set_material::{CATEGORY, SetMaterial, material_category};
pub use set_type::SetOccurrenceType;
pub use site::{
    DEFAULT_DATE, MONTHS, SetSite, check_date, check_latitude, check_longitude, check_north,
    check_offset, days_in_month,
};
pub use solver::{
    Conflict, ConstraintReport, FreeClass, LayerA, Member, Outcome, Solution, SolveError, Solver,
    reference_coordinate, reference_coordinates,
};
pub use space::{
    EnclosedArea, PolygonError, SpaceError, boundary_outline, bounding_walls, check_polygon,
    enclosed_areas, polygon_area, space_boundary, spaces_outline, update_spaces,
};
pub use split::{MergeRefusal, MergeWalls, SplitRefusal, SplitWall, WallEnd};
pub use surface::{SetSurfaceMaterial, surface_material, surface_materials_differ, surface_rooms};
pub use template::{MAX_LABEL_CHARS, Template, TemplateError, TemplateMesh};
pub use text_limit::{MAX_MESSAGE_BYTES, MAX_TEXT_CHARS, bound_message};
pub use texture_import::{
    MAX_DECODED_BYTES, MAX_SOURCE_FILE_BYTES, MAX_SOURCE_PIXELS, MAX_TEXTURE_SIDE,
    NormalConvention, ReportError as TextureReportError, SEAM_WARNING_PPM, SourceLimit,
    TextureReport, check_source_size, directx_to_opengl, map_kind_from_name, mean_srgb,
    parse_texture_report, power_of_two_side, render_texture_report, seam_score_ppm,
    validate_alpha_map, validate_texture_map,
};
pub use tools::{
    ToolChoice, ToolPin, ToolSetting, ToolSource, ToolsError, choose_tool, default_tool_path,
    describe_tool, parse_pins, parse_tool_settings,
};
pub use underlay::{
    CalibrationError, CreateUnderlay, PIXEL_MAX, SetUnderlayCalibration, UNDERLAY_LICENSE,
    check_known, direction_of, heading_of, residual, scaled_length,
};
pub use units::{
    GRID_NM, InputContext, InputRounding, ParseError, ParsedLength, ProjectUnit, echo_length,
    format_length, parse_length,
};
pub use validity::{
    Detail, Violation, WallTopProblem, blocks_commit, prune_acknowledged, validate,
};
pub use variant_slot::SetVariantSlot;
pub use variant_slot::faces::variant_slot_targets;
pub use view::{CameraPitch, CameraPose, ViewContext, ViewFrame};
pub use viewpoint::{SetCameraBookmark, SetWalkStart};
pub use wall_top::SetWallTop;
