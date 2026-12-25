# Material and asset import (mockups 06 to 09; addendum to T-333)

Approved by the owner 2026-12-19 (DEC-57 addendum; implementation is T-333f). Same rules as statecharts.md: "as built" cites the module, "New" needs approval. Source of the built flow: `model_import_ui.rs`, `texture_import_ui.rs`, `assets_ui.rs`, `assets_materials.rs`, `materials_ui.rs`, spec 10.1 to 10.6.

## What the built app does

An asset is a model or a texture set (a material). Five paths bring one in, in five different places, each with its own form stacked in the right panel:

| Path | Where it starts now | Fields now |
| --- | --- | --- |
| Model from a file | Equipment panel, "Import model file…" | file, name, width, depth, height, where the size is from (3 choices), where it is published, fidelity (2), license class (5), license text, why use it anyway (Unknown only), may be packaged, where it is from |
| Material from a texture folder | A material picker, "Import texture folder…" | folder, name, width and height of one repeat, size is (3), license class, license text, why use it anyway, may be packaged, where it is from, normal map (OpenGL or DirectX) |
| Material the assistant downloaded | Assets and spending, "Material waiting for your review" | read-only source, credit, size of files; name, width and height of one repeat; "I confirm this tile size" when none is published; Convert and add, Reject |
| Model the assistant downloaded | Assets and spending, "Download waiting for your review" | read-only source, size, hash; name, license class, may be packaged, width, depth, height, note; Accept, Reject |
| Purchase the assistant asked for | Assets and spending | price, seller, license; Approve and open seller page, Decline. You buy in your browser, then import the file by the first path |
| New Proxy material (no files) | A material picker, "New material…" | name, base color, roughness, metallic |

Rules that already hold and that the redesign keeps: nothing is added until you confirm the proposal (the import ends in the review); a conversion runs in a sandbox on a worker thread; only one conversion runs at a time; an import is refused while another proposal is Pending (`refused_by_pending`) and a finished conversion waits until the Pending one ends; an Unknown license needs a note; unticked "may be packaged" means the export uses the Proxy; the app never checks out a purchase.

## What is wrong with it

1. Five places to look. Something waiting for your decision (a download, a purchase, a domain) sits in a collapsed section of the scroll; only that section's title says how many wait.
2. Two forms of 10 to 12 stacked rows in a 320 px panel: they do not fit without scrolling, so the user never sees the whole form at once (not measured in the running window).
3. One error line at the bottom of the form says what failed, not which field.
4. A form does not say what will happen to the asset (fidelity, whether it ships in a package).

## Direction

- **One Import dialog** (`egui::Window`, centered, about 600 px wide) for the first three rows of the table. The fields are the same as built, in three sections: File or Folder, Size, License. Fields that apply only to one kind or source are absent, not greyed.
- **One Library window** (`egui::Window`) opened from Project, Assets and spending: Waiting for you (downloads, purchases, domains), then Models, Materials and Rules (spending cap, what the assistant may do, approved domains, converter tools) as tabs, then the library list with fidelity, license and "in a delivered package".
- A waiting item shows a count on the Project tab's Assets line (a count in text, no bar: DEC-57 open item 3, as drawn).
- Entry points stay where the user is: the Equipment tool options and a material picker open the Import dialog with the kind preset; both also exist in the Library window.
- **Review** of a waiting download opens the same dialog with the source read-only (07). The result of any import is a proposal in the proposal bar (09), not a separate review.
- No new fields, no new options, no previews: precision before polish.

## Mockups

| File | Shows |
| --- | --- |
| 06-import-model.svg | Import model file, an Unknown license with the note missing: the error sits at the field |
| 07-review-downloaded-material.svg | Add downloaded material while converting: read-only source, published tile size, buttons disabled, Cancel |
| 08-library.svg | Library window: three waiting items, tabs, the materials list |
| 09-import-result.svg | After the conversion: the proposal bar says what is added and used |

The texture-folder dialog is 06 with Folder instead of File, width and height of one repeat instead of three sizes, no Fidelity row, and a Normal map row (OpenGL, DirectX) in the license section.

## Statechart: the Import dialog

```mermaid
stateDiagram-v2
    [*] --> Closed
    Closed --> Editing: open from a tool, a picker, the Library or Review
    Editing --> Editing: edit a field
    Editing --> Editing: Import with a field wrong (error at the field)
    Editing --> Converting: Import with every field valid
    Editing --> Closed: Cancel or Esc
    Converting --> Closed: conversion ok and no proposal Pending
    Converting --> Waiting: conversion ok and a proposal is Pending
    Waiting --> Closed: the Pending proposal ends
    Converting --> Editing: conversion failed (reason shown)
    Converting --> Larger: the model is larger than its box
    Larger --> Converting: Grow the box, or Scale the model down
    Larger --> Closed: Cancel or Esc
    Closed --> Closed: Import refused while a proposal is Pending
```

| State | Event | Guard | Next | Action |
| --- | --- | --- | --- | --- |
| Closed | open from Equipment tool options, a material picker, Library, or Review… | no conversion running | Editing | the kind is preset; a Review opens with the source read-only and the fields core read from it (as built: assets_ui.rs) |
| Closed | open | a conversion is running | Closed | status line: "Import model file: one is still converting." (as built) |
| Editing | Import | a proposal is Pending | Editing | status line: finish the proposal first (as built: `refused_by_pending`; New: the message names the Confirm and Discard in the bar) |
| Editing | Import | a field fails to parse, a required field is empty, or an Unknown license has no note | Editing | red text under the first failing field; nothing is sent (New; as built one line at the bottom) |
| Editing | Import | all valid | Converting | send to the converter; Import and Reject are disabled; "Converting in the sandbox…" (as built) |
| Converting | worker returns ok | no proposal Pending | Closed | propose the asset and its use; the proposal bar appears (as built: `propose_model`, `propose_import`) |
| Converting | worker returns ok | a proposal is Pending | Waiting | hold the result (as built: `poll_model_import` returns while pending); the dialog says "Done. It is proposed when you confirm or discard the proposal above." (New text) |
| Converting | worker fails | none | Editing | "Not imported: <reason>" at the top of the form; the user's fields are kept (as built) |
| Converting | Cancel | none | Converting | Cancel is disabled while Converting, with the reason in the dialog (question 1 (a)) |
| Converting | the model is more than 2% larger than its box | none | Larger | T-616, Q-457 (approved; the look is Proposed, DEC-397): both sizes, "Grow the box", "Scale the model down", Cancel; nothing is proposed |
| Larger | Grow the box | none | Converting | the declared sides the model exceeds become the model's; the result is then proposed or held as any other |
| Larger | Scale the model down | none | Converting | convert the file again, scaled uniformly into the box |
| Larger | Cancel or Esc | none | Closed | the converted result is dropped; a download keeps waiting |
| Editing | Esc | none | Closed | the typed fields are dropped (New: Esc is Cancel in a dialog) |
| Closed, Editing | the project closes | none | Closed | a running conversion is dropped (as built: "dropped if another project is open") |

The Library window has no state beyond which tab is shown, which waiting items exist, and whether a Review dialog is open. Approve domain, Decline and Reject are single actions that change the library or the allowed list and show their result on the status line (as built).

## Open questions (settled 2026-12-19: 1 (a), 2 as written, 3 no hint, 4 refuse while Pending; see DEC-57)

1. Cancel while a conversion runs: the built code has a Cancel button but no way to stop the worker, so Cancel would only hide the dialog and the result would still be proposed. Options: (a) Cancel is disabled while Converting and the dialog says why; (b) Cancel stops the converter process (needs core and converter work, a task of its own). Recommendation: (a) now, (b) later.
2. The proposal text in 09 ("Library material, CC0 1.0. Tile size 3'-3" by 3'-3", published by the library. It goes into a delivered package.") must come from core, as the echo text does for any proposal. It must not be built in the UI. If the built echo text does not say the fidelity, license and packaging, that is a core change before the UI task.
3. Should a purchase, which ends in the user's browser, say in the dialog where to import the file afterwards ("Import it with Import model file…")? The built panel says "buy it there, then import the file" on the status line only.
4. Both import dialogs refuse while a proposal is Pending. With the proposal bar always visible this is clear; if you would rather allow importing while a proposal waits, say so and both the refusal and the Waiting state go away.
