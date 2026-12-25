# The MCP server

`archviz-mcp` is the C3 server (spec 9.5): MCP over stdio. It holds no project. It checks each call and forwards it to the app, which has the project open (spec 3.1, DEC-28).

Build and add it to Claude Code (open the app on the project first):

```powershell
cargo build -p archviz-mcp --release
```

```powershell
claude mcp add archviz -- C:\Users\Joseph\Desktop\Code\AIArchViz\target\release\archviz-mcp.exe --project C:\Users\Joseph\Desktop\G15
```

`--max-tier T0|T1|T2|T3|T4` sets the ceiling (default T2: read, propose, commit and file output). T3 (search_assets, fetch_asset) and T4 (request_purchase) are served only when you ask for them with `--max-tier T3` or `T4` (T-504). Even then each call is checked by the host: a fetch needs a domain on the allowlist that you approved in the app, a download waits in quarantine for your review, and a purchase request is only a request that you approve in the app and check out yourself.

## What it lists

The 17 tools of spec 9.1 that have a backend, and get_proposal (T-380) and determining_dimensions (T-326, the minimal dimension set of T-325 as add_constraint arguments, optionally after a pending proposal; placed items only with `items`, T-577): get_scene_summary, get_entity, find_entities, get_view_context, resolve_reference, resolve_direction, measure, list_violations, required_parameters, get_proposal, determining_dimensions (T0); propose_edit, discard_proposal, apply_operator (T1); commit_proposal, undo, redo, export_dxf, export_scene_package, export_ifc (T2; export_ifc is T-655's, DEC-416); with `--max-tier T3` also search_assets and fetch_asset, and with `--max-tier T4` also request_purchase (T-504). push_to_ue, search_materials and fetch_material are in the tier table but not listed until their tasks land (T-514, Phase 4).

## Rules it enforces

- Every call is validated against the tool's JSON Schema here, and again by typed parsing in the host. A bad call is refused with an error that names the path, not the value.
- `get_entity` on a node returns its `x` and `y`. A `propose_edit` result has a `created` list of `{kind, id}`, in command order: the ids of the entities its commands will make, for a command queued with `after` to name (T-331).
- `propose_edit` takes every length as text, as the user wrote it ("5 ft 6 in"), and refuses numbers. A new position is `{"from": <node, datum or item>, "east": "..", "north": ".."}`, or `{"at": {"x": "..", "y": ".."}}` for coordinates the user stated; a new wall can be `{"parallel_to": <wall>, "side": "north", "distance": "4 ft"}`, clear between faces unless `"measured": "centers"` (DEC-36). Moves take a distance, not a target.
- A floor item's `placement` (T-328) can say where it goes by its surroundings instead of `position`: `against` (`[{"target": <wall or item>, "side": "east"}]`: the item lies on that side of the wall's face or the item's edge, touching), `gap_from` (the same with `"distance": "3 ft"`, the clear gap as the user said it), `centered_on` (`{"target": .., "axis": "x"}`) and, with `position`, an `anchor` (`south_west_corner`, `west_edge`, ...) naming the part of the item the position is. Core finds the center from the element type's size (one created earlier in the same call counts); each of x and y takes exactly one statement. A placement made this way that overlaps a wall or an item is refused with the clearance found (`W-004 (clearance -0'-2 1/4")`); an item with `overlap_allowed` is exempt. A `position` alone is as before and is not checked.
- `commit_proposal` returns `pending_confirmation` until the user confirms the echo text in the app. No tool confirms. The app lists each proposal in the "Agent proposals" panel at the right, with its echo text; press Confirm there (it does not commit), then have the agent call `commit_proposal` again. Discard removes the proposal. A proposal made before another commit is marked stale and cannot be confirmed.
- The app reports the view you are in (plan, or the 3D camera), the selection and the hovered entity, so `get_view_context`, `resolve_reference` and `resolve_direction` answer. Before the app has drawn a frame they say no view has been reported.
- `resolve_reference` and `resolve_direction` take no camera: the host uses the view the app last reported (`NOT_FOUND` until it reports one).
- `export_dxf`, `export_scene_package` and `export_ifc` write nothing by themselves: they return `pending_confirmation`, and the file is written when the user presses Confirm in the "Agent proposals" panel (DEC-30). `commit_proposal` with the same id then reports `exported`, with the destination, format, file count, total bytes and the SHA-256 of the manifest (or of the single file), not the file list.
- Export destinations are relative paths of new files or folders inside the project folder. Absolute paths, `..`, drive letters, colons, device names and links out of the folder are refused.
- No tool runs a shell or other code.
