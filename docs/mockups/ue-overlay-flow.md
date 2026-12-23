# The UE host's overlay (mockups 20 to 27)

Approved by the owner 2026-12-22, as drawn (DEC-121). Same rules as statecharts.md: "as built" is in the host now, "New" is approved but not built. No product code. Sources: `ArchVizHud.cpp`, `ArchVizPawn.cpp`, `ArchVizViewer.cpp`, `ArchVizSun.cpp`, spec 12.3 to 12.6, DEC-85, DEC-95, T-603. The backdrops are the host's own renders of the G-21 and G-22 rooms, cropped; the text is drawn.

## What is wrong with the built overlay

1. The Proposed list covers the left of the view: 25 lines for a small room, up to the window's height.
2. There is no reticle, so you cannot tell what E will change. Only lights say anything before you press E.
3. Three separate boxes stack at the bottom left (sun, prompt, last key).
4. Nothing on screen names the keys, and there is no menu and no Quit.

## Direction

- **While walking:** only the reticle, its prompt and, after a key does something, one line at the bottom center. No key hints: the keys are on the menu's Controls tab. Proposed values are not shown here (DEC-120).
- **Reticle:** an open white ring; filled with the app's selection blue when E would change something. White alone was tried and could not be told from the ring on a lit lamp.
- **Prompt:** under the reticle, only while it is solid: the key, what changes, the current value.
- **Esc:** the scene blurs and dims, and a panel opens at the right, where the app has its panel. Four tabs: Project, Light, Display, Controls. Resume and Quit stay at the bottom in every tab.
- **Changes apply at once.** No Apply button. While a slider on Light or Display is held, the blur and dimming go away so the effect can be judged (25); they return on release.
- **Look:** the app's tokens (README.md), panel at 94% and lines at 82% opacity, 2 px corners, no icons. The font is Roboto, which the engine ships. Everything scales with the window's height, as built, from 720 lines up.

## Mockups

| File | Shows |
| --- | --- |
| 20-ue-hud.svg | Walking: the open ring and nothing else |
| 21-ue-hud-interact.svg | Looking at a light: solid reticle, prompt, the line after E |
| 22-ue-hud-states.svg | Every state of the reticle, prompt and line; the menu's notices |
| 23-ue-pause-project.svg | Paused, Project: what is loaded, viewpoints, Proposed values |
| 24-ue-pause-light.svg | Paused, Light: sun by date and time, lamps |
| 25-ue-pause-light-drag.svg | Paused, Light: a sun slider held, the scene clear |
| 26-ue-pause-display.svg | Paused, Display: quality and window |
| 27-ue-pause-controls.svg | Paused, Controls: mouse and keys |

## What each part rests on

| Part | Status | Source |
| --- | --- | --- |
| Color temperature prompt and line; sun line; reload and write errors; viewpoint name | as built, new look | the wording is kept, but the prompt now adds the value |
| Reticle; prompts for material, model and lighting | New | `ElementAt` and `SlotsOf` give the answer; as built the prompt runs only in scenes with color temperatures, to save looking through every mesh. Measure its cost with T-582 |
| Name, storey, counts, viewpoints | New display of loaded data | scene.json |
| Proposed values | approved: off the walking view, listed on the menu's Project tab (DEC-120) | the lines of `ProposedList`, grouped by what they belong to, Generated models and materials included; a long list scrolls |
| Written | New | the file time of scene.json; the package holds no version or export time |
| Reload, Go to | New buttons on built keys | R, 1 to 9 |
| Sun by direction | New sliders on the built setting | `SetSun`, `SunReset` (DEC-95): -18° to 90°, kept over a reload, not a restart |
| **Sun by date and time** | **needs T-603** | the package has no site, north or date. Until then the choice is not shown (T-602); from T-603 on, a project without a site shows the notice in 22 |
| Lamps | New second way to do what E does | the lighting slots; a choice is written to selections.json. More than one lighting slot: one row each, named by its owner |
| Quality, render scale, V-Sync, window | New | Unreal's `UGameUserSettings` and scalability groups |
| Field of view, sensitivity | New | the pawn's camera (90° as built) and the mouse axis |
| Quit | New | no question first: each choice is already written when made |

**Quality has no Low.** In UE 5.8's BaseScalability.ini, Low sets `r.Lumen.DiffuseIndirect.Allow=0`: no bounced light, so rooms out of the sun would go dark again (T-580). Medium keeps it with a cheaper method and must pass the T-580 and T-581 probes before it is offered.

## Statechart

```mermaid
stateDiagram-v2
    [*] --> Walking
    Walking --> SunHeld: hold T, a sun exists
    SunHeld --> Walking: let go of T
    Walking --> Paused: Esc
    SunHeld --> Paused: Esc
    Paused --> Walking: Esc, Resume or a viewpoint
    Paused --> Adjusting: press on a Light or Display slider
    Adjusting --> Paused: let go
    Paused --> [*]: Quit
```

| State | Event | Guard | Next | Action |
| --- | --- | --- | --- | --- |
| Walking | look at something | it has an option | Walking | solid reticle and prompt (New; light prompt as built) |
| Walking | look at something | it has none | Walking | open ring, no prompt (New) |
| Walking | E, Shift+E, Q, R, P, 1 to 9 | none | Walking | as built; the line shows for 3 s, an error until the next key (New; as built it stays) |
| Walking | hold T | a sun exists | SunHeld | the reticle hides; the sun line shows (line as built) |
| Walking, SunHeld | Esc | none | Paused | blur, panel on the last used tab (Project first), mouse pointer shown; walking and E stop (New) |
| Paused | press on a slider | Light or Display tab | Adjusting | blur and dimming off; the value applies as it moves (New) |
| Adjusting | let go | none | Paused | blur and dimming back (New) |
| Paused | R or Reload | none | Paused | as built; the result shows in Loaded (New) |
| Paused | click a viewpoint or press its number | none | Walking | go there and close the menu (New) |
| Paused | Quit | none | end | close the host (New) |

The menu does not stop the world: nothing in the scene moves by itself, and the light must keep updating while a slider is held.

## Settled with the approval

1. **Date and time.** T-603 (was T-566) comes after this UI. The menu is built with Direction first; T-603 fills in Date and time.
2. **What is remembered.** Display and Controls settings are kept over a restart; the sun is not (DEC-95).
