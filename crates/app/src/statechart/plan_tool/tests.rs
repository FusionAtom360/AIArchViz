use super::*;

const TOOLS: [Tool; 7] = [
    Tool::Walls,
    Tool::Opening,
    Tool::Equipment,
    Tool::Room,
    Tool::Split,
    Tool::Dimension,
    Tool::Measure,
];

fn plan(mode: Mode) -> Plan {
    Plan {
        mode,
        selected: false,
    }
}

/// The tool with work in progress: the state its first click or step reaches.
fn working(tool: Tool) -> Mode {
    match tool {
        Tool::Select => Mode::Select,
        Tool::Walls => Mode::Walls(WallsStep::Drawing),
        Tool::Opening => Mode::Opening(Draft::Working),
        Tool::Equipment => Mode::Equipment(Draft::Working),
        Tool::Room => Mode::Room(Draft::Working),
        Tool::Split => Mode::Split(Draft::Working),
        Tool::Dimension => Mode::Dimension(DimStep::Typing),
        Tool::Measure => Mode::Measure(MeasureStep::First),
    }
}

#[test]
fn c2_01_click_an_entity_selects_it() {
    let (p, a) = step(Plan::new(), Event::ClickEntity);
    assert_eq!(
        (p.mode, p.selected, a),
        (Mode::Select, true, Action::Select)
    );
}

#[test]
fn c2_02_click_empty_plan_clears_the_selection() {
    let (p, a) = step(
        Plan {
            mode: Mode::Select,
            selected: true,
        },
        Event::ClickEmpty,
    );
    assert_eq!(
        (p.mode, p.selected, a),
        (Mode::Select, false, Action::ClearSelection)
    );
}

#[test]
fn c2_03_dragging_a_movable_entity_proposes_a_move() {
    let (p, a) = step(Plan::new(), Event::DragEntity { movable: true });
    assert_eq!((p.mode, a), (Mode::Select, Action::ProposeMove));
    let (p, a) = step(Plan::new(), Event::DragEntity { movable: false });
    assert_eq!((p, a), (Plan::new(), Action::None));
}

#[test]
fn c2_04_a_tool_key_from_select_starts_that_tool() {
    for tool in TOOLS {
        let before = Plan {
            mode: Mode::Select,
            selected: true,
        };
        let (p, a) = step(before, Event::ToolKey(tool));
        assert_eq!(p.mode, Mode::idle(tool));
        assert!(p.selected, "the selection stays");
        assert_eq!(a, Action::ShowToolOptions);
    }
}

#[test]
fn c2_05_the_tools_own_key_again_returns_to_select() {
    for tool in TOOLS {
        for mode in [Mode::idle(tool), working(tool)] {
            let (p, a) = step(plan(mode), Event::ToolKey(tool));
            assert_eq!((p.mode, a), (Mode::Select, Action::LeaveTool), "{tool:?}");
        }
    }
}

#[test]
fn c2_06_another_tools_key_drops_the_work_and_switches() {
    for from in TOOLS {
        for to in TOOLS.into_iter().filter(|t| *t != from) {
            let (p, a) = step(plan(working(from)), Event::ToolKey(to));
            assert_eq!(p.mode, Mode::idle(to));
            assert_eq!(a, Action::SwitchTool { dropped_work: true });
            let (p, a) = step(plan(Mode::idle(from)), Event::ToolKey(to));
            assert_eq!(p.mode, Mode::idle(to));
            assert_eq!(
                a,
                Action::SwitchTool {
                    dropped_work: false
                }
            );
        }
    }
}

#[test]
fn c2_07_esc_with_work_drops_it_and_keeps_the_tool() {
    for tool in TOOLS {
        let (p, a) = step(plan(working(tool)), Event::Esc);
        assert_eq!(
            (p.mode, a),
            (Mode::idle(tool), Action::DropWork),
            "{tool:?}"
        );
    }
}

#[test]
fn c2_08_esc_with_no_work_leaves_the_tool() {
    for tool in TOOLS {
        let (p, a) = step(plan(Mode::idle(tool)), Event::Esc);
        assert_eq!((p.mode, a), (Mode::Select, Action::LeaveTool), "{tool:?}");
    }
}

#[test]
fn c2_09_esc_in_select_clears_the_selection() {
    let (p, a) = step(
        Plan {
            mode: Mode::Select,
            selected: true,
        },
        Event::Esc,
    );
    assert_eq!((p.selected, a), (false, Action::ClearSelection));
}

#[test]
fn c2_10_esc_in_select_with_nothing_selected_does_nothing() {
    assert_eq!(step(Plan::new(), Event::Esc), (Plan::new(), Action::None));
}

#[test]
fn c2_11_switching_to_3d_drops_the_work_and_returns_to_select() {
    for tool in TOOLS {
        for mode in [Mode::idle(tool), working(tool)] {
            let before = Plan {
                mode,
                selected: true,
            };
            let (p, a) = step(before, Event::SwitchTo3d);
            assert_eq!(
                (p.mode, p.selected, a),
                (Mode::Select, true, Action::LeaveTool)
            );
        }
    }
    assert_eq!(
        step(Plan::new(), Event::SwitchTo3d),
        (Plan::new(), Action::None)
    );
}

#[test]
fn c2_12_walls_clicks_propose_with_the_catalog_thickness_when_blank() {
    let (p, a) = step(
        plan(Mode::idle(Tool::Walls)),
        Event::ClickPoint {
            thickness_blank: true,
        },
    );
    assert_eq!((p.mode, a), (Mode::Walls(WallsStep::Drawing), Action::None));
    let (p, a) = step(
        p,
        Event::ClickPoint {
            thickness_blank: true,
        },
    );
    assert_eq!(
        (p.mode, a),
        (
            Mode::Walls(WallsStep::Drawing),
            Action::ProposeWall {
                catalog_thickness: true
            }
        )
    );
    let (p, a) = step(
        p,
        Event::ClickPoint {
            thickness_blank: false,
        },
    );
    assert_eq!(
        (p.mode, a),
        (
            Mode::Walls(WallsStep::Drawing),
            Action::ProposeWall {
                catalog_thickness: false
            }
        )
    );
}

#[test]
fn c2_13_dimension_enter_with_a_parsing_value_proposes() {
    let (p, a) = step(
        plan(Mode::Dimension(DimStep::Typing)),
        Event::TypeEnter { parses: true },
    );
    assert_eq!(
        (p.mode, a),
        (Mode::Dimension(DimStep::Idle), Action::ProposeDimension)
    );
}

#[test]
fn c2_14_dimension_enter_with_a_bad_value_shows_the_error() {
    let before = plan(Mode::Dimension(DimStep::Typing));
    let (p, a) = step(before, Event::TypeEnter { parses: false });
    assert_eq!((p, a), (before, Action::ShowParseError));
}

#[test]
fn walls_double_click_ends_the_run() {
    let (p, a) = step(plan(Mode::Walls(WallsStep::Drawing)), Event::DoubleClick);
    assert_eq!((p.mode, a), (Mode::Walls(WallsStep::Idle), Action::None));
}

#[test]
fn dimension_takes_two_references_then_a_typed_value() {
    let click = Event::ClickPoint {
        thickness_blank: true,
    };
    let (p, _) = step(plan(Mode::idle(Tool::Dimension)), click);
    assert_eq!(p.mode, Mode::Dimension(DimStep::First));
    let (p, _) = step(p, click);
    assert_eq!(p.mode, Mode::Dimension(DimStep::Typing));
}

#[test]
fn measure_shows_the_length_at_the_second_point() {
    let click = Event::ClickPoint {
        thickness_blank: true,
    };
    let (p, a) = step(plan(Mode::idle(Tool::Measure)), click);
    assert_eq!(
        (p.mode, a),
        (Mode::Measure(MeasureStep::First), Action::None)
    );
    let (p, a) = step(p, click);
    assert_eq!(
        (p.mode, a),
        (Mode::Measure(MeasureStep::Idle), Action::ShowLength)
    );
}

#[test]
fn clicks_on_entities_do_nothing_inside_a_tool() {
    let before = plan(Mode::idle(Tool::Room));
    assert_eq!(step(before, Event::ClickEntity), (before, Action::None));
    assert_eq!(step(before, Event::ClickEmpty), (before, Action::None));
    assert_eq!(
        step(before, Event::DragEntity { movable: true }),
        (before, Action::None)
    );
}
