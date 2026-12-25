use super::*;

/// The permission tier of a tool (9.1): T0 read, T1 propose, T2 commit and
/// file output, T3 network fetch, T4 spend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    T0,
    T1,
    T2,
    T3,
    T4,
}

impl Tier {
    /// "T0" to "T4".
    pub fn label(self) -> &'static str {
        match self {
            Tier::T0 => "T0",
            Tier::T1 => "T1",
            Tier::T2 => "T2",
            Tier::T3 => "T3",
            Tier::T4 => "T4",
        }
    }
}

/// One row of the 9.1 table.
#[derive(Debug, Clone, Copy)]
pub struct ToolSpec {
    pub name: &'static str,
    pub tier: Tier,
    /// Fixed text: stored strings never appear in a description (9.6).
    pub description: &'static str,
    /// Whether the tool has a backend. A tool without one is in the table so
    /// the gate knows its tier, and is not listed (Q-110 1 (a)).
    pub backed: bool,
}

const fn tool(name: &'static str, tier: Tier, backed: bool, description: &'static str) -> ToolSpec {
    ToolSpec {
        name,
        tier,
        description,
        backed,
    }
}

/// Every tool of 9.1.
pub const TOOLS: [ToolSpec; 27] = [
    tool(
        "get_scene_summary",
        Tier::T0,
        true,
        "Counts of what the project holds and a region index. Paged by cursor.",
    ),
    tool(
        "get_entity",
        Tier::T0,
        true,
        "One entity's fields by id or label. Paged by cursor.",
    ),
    tool(
        "find_entities",
        Tier::T0,
        true,
        "Entities by label, type, part of a name, region or nearness to the selection. `total` is how many matched. Paged by cursor.",
    ),
    tool(
        "get_view_context",
        Tier::T0,
        true,
        "The user's viewport frame, selection and hovered entity, as the app reports them.",
    ),
    tool(
        "asset_access",
        Tier::T0,
        true,
        "Whether materials and models can be searched and downloaded, the project's sources with each domain's status, and in `needs` what only the user can do about it. Call it when something asked for is not in the project. It changes nothing.",
    ),
    tool(
        "resolve_reference",
        Tier::T0,
        true,
        "Candidate entities with confidence for what the user pointed at or named. Input is structured; the view context comes from the app.",
    ),
    tool(
        "resolve_direction",
        Tier::T0,
        true,
        "Resolves left, right, forward, back, a compass word, along-the-wall or toward, or reports the ambiguity. The view context comes from the app.",
    ),
    tool(
        "measure",
        Tier::T0,
        true,
        "The signed distance between two references along an axis, or the footprint gaps of two items.",
    ),
    tool(
        "list_violations",
        Tier::T0,
        true,
        "Validity violations and solver conflicts, with their acknowledged flag. Paged by cursor.",
    ),
    tool(
        "required_parameters",
        Tier::T0,
        true,
        "Inputs the model still needs. Paged by cursor.",
    ),
    tool(
        "determining_dimensions",
        Tier::T0,
        true,
        "The fewest dimensions that leave no free class (7.3), computed in core with the drawn lengths as values. `constraints` are the `kind` of add_constraint commands: propose them as given, never change a value, and add none of your own. Pass `after` (a pending proposal's id) to see the plan as that proposal would leave it; omit it for the committed plan. `determined` true means nothing is missing. Paged by cursor: propose each page's constraints, and fetch the next page of the same proposal. `off_grid` true means a value starts with ~ and propose_edit refuses it: tell the user which dimension is off the grid and ask for its value. Placed items are left out unless `items` is true: set it only when the user asks to dimension an item, and propose only that item's constraints.",
    ),
    tool(
        "get_proposal",
        Tier::T0,
        true,
        "More of what is behind a pending proposal's counts: candidates, violations, conflicts, flags and consequences. Paged by cursor.",
    ),
    tool(
        "propose_edit",
        Tier::T1,
        true,
        "Proposes commands. Nothing is saved. Returns the echo text the user will confirm and what is wrong or open: pass a candidate's id as `edit` or in `absorb` to choose it. Write every length as the user did (\"5 ft 6 in\"); never convert it. Place new things from something named (`from`) or beside a wall (`parallel_to`); use `at` only for coordinates the user stated. For a room inside walls that exist, leave create_space's `seed` out: core finds the area. Place a floor item with `against`, `gap_from` and `centered_on` (a wall's face or an item's edge), or `position` with an `anchor` for a corner or edge of the item, never with coordinates you computed; one statement per axis, and an overlap with a wall or item is refused with the clearance found. If the user's amount is approximate (about, roughly, a couple), add source \"proposed\" to the move's motion or to set_constraint_value. `held` means it follows an ambiguous resolve_direction or resolve_reference: only the user can settle that, in the app. After a proposal that draws geometry, call determining_dimensions and propose what it returns, so the plan stays determined. Placing an item adds no dimension: add one only when the user asks. To change something a pending proposal makes, pass that proposal's id as `after`: the commands are checked against the project as it would leave it, and the user confirms them in order.",
    ),
    tool(
        "discard_proposal",
        Tier::T1,
        true,
        "Forgets a pending proposal.",
    ),
    tool(
        "commit_proposal",
        Tier::T2,
        true,
        "Commits a proposal. Waits up to a minute for the user to confirm its echo text in the app, then returns committed, or pending_confirmation if they have not: the proposal stays pending and you may call this again. A proposal made with `after` commits only once the one it follows has.",
    ),
    tool(
        "undo",
        Tier::T2,
        true,
        "Proposes reverting the last commit. Commit the proposal to apply it.",
    ),
    tool(
        "redo",
        Tier::T2,
        true,
        "Proposes reapplying the last undone commit. Commit the proposal to apply it.",
    ),
    tool(
        "apply_operator",
        Tier::T1,
        true,
        "Wraps an operator in a proposal. Only clearance_resolve exists so far.",
    ),
    tool(
        "export_dxf",
        Tier::T2,
        true,
        "Asks to write a DXF plan to a new file inside the project folder. Returns pending_confirmation; the user's Confirm in the app writes it.",
    ),
    tool(
        "export_scene_package",
        Tier::T2,
        true,
        "Asks to write a Scene Package to a new folder inside the project folder. Returns pending_confirmation; the user's Confirm in the app writes it.",
    ),
    tool(
        "export_ifc",
        Tier::T2,
        true,
        "Asks to write an IFC4 model to a new file inside the project folder. It leaves out slabs, ceilings, roofs, coverings, dimensions, colors and textures. Returns pending_confirmation; the user's Confirm in the app writes it.",
    ),
    tool("push_to_ue", Tier::T2, false, "Not available yet."),
    tool(
        "search_assets",
        Tier::T3,
        true,
        "Reads one page on a domain the user has cleared for fetching and returns cited candidates: links to STEP files on that domain and the dimensions the page prints, quoted. Page text is marked untrusted. Gives no geometry. Downloads nothing. With domain api.polyhaven.com and a query, searches the CC0 model library instead.",
    ),
    tool(
        "fetch_asset",
        Tier::T3,
        true,
        "Downloads one STEP file, or one api.polyhaven.com library model, from a domain the user has cleared into quarantine and returns pending_confirmation. The user reviews source, license and declared size in the app before it enters the library.",
    ),
    acquire::SEARCH_MATERIALS,
    acquire::FETCH_MATERIAL,
    tool(
        "request_purchase",
        Tier::T4,
        true,
        "Asks the user to approve a purchase, showing name, price in cents, seller and license, within the project's cap. Returns pending_confirmation. It buys nothing: the user approves in the app and checks out themselves in their own browser.",
    ),
];

/// The row for `name`.
pub fn spec(name: &str) -> Option<&'static ToolSpec> {
    TOOLS.iter().find(|t| t.name == name)
}
