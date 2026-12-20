//! The five charts together: the shell routes events to the plan chart or the
//! 3D chart by view, and a view switch carries the rules of C1.06, C1.07 and
//! C2.11. Two invariants must hold after every event of every sequence.

use super::controls3d::{self, Controls};
use super::plan_tool::{self, Mode, Plan, Tool};
use super::proposal_bar::{self, Bar};
use super::shell::{self, ProjectState, Shell, Tab, View};
use proptest::prelude::*;

#[derive(Debug, Clone, Copy)]
enum Ev {
    Shell(shell::Event),
    Plan(plan_tool::Event),
    Ctl(controls3d::Event),
    Bar(proposal_bar::Event),
    Esc,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Model {
    shell: Shell,
    plan: Plan,
    ctl: Controls,
    bar: Bar,
}

impl Model {
    fn new() -> Self {
        Model {
            shell: Shell::new(),
            plan: Plan::new(),
            ctl: Controls::entering(false),
            bar: Bar::Idle,
        }
    }

    fn is_open(&self) -> bool {
        self.shell.project == ProjectState::Open
    }

    fn apply(self, ev: Ev) -> Model {
        let mut m = self;
        match ev {
            Ev::Shell(e) => {
                let before = m.shell.view;
                m.shell = shell::step(m.shell, e).0;
                if !m.is_open() {
                    return Model::new();
                }
                if before == View::Plan && m.shell.view == View::View3d {
                    m.plan = plan_tool::step(m.plan, plan_tool::Event::SwitchTo3d).0;
                    m.ctl = Controls::entering(m.plan.selected);
                }
            }
            Ev::Plan(e) if m.is_open() && m.shell.view == View::Plan => {
                m.plan = plan_tool::step(m.plan, e).0;
            }
            Ev::Ctl(e) if m.is_open() && m.shell.view == View::View3d => {
                m.ctl = controls3d::step(m.ctl, e).0;
            }
            Ev::Bar(e) if m.is_open() => m.bar = proposal_bar::step(m.bar, e).0,
            Ev::Esc => {
                m.shell = shell::step(m.shell, shell::Event::Esc).0;
                if m.is_open() && m.shell.view == View::Plan {
                    m.plan = plan_tool::step(m.plan, plan_tool::Event::Esc).0;
                } else if m.is_open() {
                    m.ctl = controls3d::step(m.ctl, controls3d::Event::Esc).0;
                }
            }
            _ => {}
        }
        m
    }

    /// Plan tools that are not Select. By construction at most one.
    fn active_plan_tools(&self) -> usize {
        usize::from(self.plan.mode.tool() != Tool::Select)
    }
}

fn any_tool() -> impl Strategy<Value = Tool> {
    prop_oneof![
        Just(Tool::Select),
        Just(Tool::Walls),
        Just(Tool::Opening),
        Just(Tool::Equipment),
        Just(Tool::Room),
        Just(Tool::Split),
        Just(Tool::Dimension),
        Just(Tool::Measure),
    ]
}

fn any_tab() -> impl Strategy<Value = Tab> {
    prop_oneof![
        Just(Tab::Inspect),
        Just(Tab::Constraints),
        Just(Tab::Assistant),
        Just(Tab::Project)
    ]
}

fn shell_event() -> impl Strategy<Value = shell::Event> {
    use shell::Event as E;
    prop_oneof![
        any::<bool>().prop_map(|valid| E::OpenProject { valid }),
        (any::<bool>(), any::<bool>()).prop_map(|(name_given, folder_given)| E::CreateProject {
            name_given,
            folder_given
        }),
        Just(E::CloseProject),
        Just(E::SwitchView),
        any_tab().prop_map(E::ClickTab),
        Just(E::Details),
        any::<bool>().prop_map(|empty| E::Send { empty }),
        any::<bool>().prop_map(|empty| E::EnterInInput { empty }),
        any::<bool>().prop_map(|names_entity| E::SelectOnRow { names_entity }),
        any::<bool>().prop_map(|accepted| E::Propose { accepted }),
        any::<bool>().prop_map(|unacknowledged| E::Confirm { unacknowledged }),
        Just(E::Discard),
        Just(E::DocumentChanged),
        Just(E::Undo),
        Just(E::Redo),
    ]
}

fn plan_event() -> impl Strategy<Value = plan_tool::Event> {
    use plan_tool::Event as E;
    prop_oneof![
        Just(E::ClickEntity),
        Just(E::ClickEmpty),
        any::<bool>().prop_map(|movable| E::DragEntity { movable }),
        any_tool().prop_map(E::ToolKey),
        any::<bool>().prop_map(|thickness_blank| E::ClickPoint { thickness_blank }),
        Just(E::DoubleClick),
        any::<bool>().prop_map(|parses| E::TypeEnter { parses }),
    ]
}

fn ctl_event() -> impl Strategy<Value = controls3d::Event> {
    use controls3d::Event as E;
    prop_oneof![
        Just(E::KeyW),
        Just(E::KeyO),
        Just(E::KeyM),
        Just(E::KeyX),
        any::<bool>().prop_map(|hit_on_model| E::Click { hit_on_model }),
        any::<bool>().prop_map(|parses| E::EditSection { parses }),
        Just(E::ClickEntity),
    ]
}

fn bar_event() -> impl Strategy<Value = proposal_bar::Event> {
    use proposal_bar::Event as E;
    prop_oneof![
        any::<bool>().prop_map(|auto_commit_allows| E::AgentProposes { auto_commit_allows }),
        Just(E::CoreReportsViolations),
        Just(E::AllAcknowledged),
        Just(E::TickAlternative),
        Just(E::Confirm),
        Just(E::Discard),
        Just(E::WaitExpired),
        Just(E::AgentAsks),
        any::<bool>().prop_map(|choice_picked| E::Answer { choice_picked }),
        any::<bool>().prop_map(|empty| E::ChatMessage { empty }),
    ]
}

fn any_event() -> impl Strategy<Value = Ev> {
    prop_oneof![
        // Opening first makes most sequences reach the interesting states.
        2 => Just(Ev::Shell(shell::Event::OpenProject { valid: true })),
        4 => shell_event().prop_map(Ev::Shell),
        6 => plan_event().prop_map(Ev::Plan),
        3 => ctl_event().prop_map(Ev::Ctl),
        3 => bar_event().prop_map(Ev::Bar),
        3 => Just(Ev::Esc),
    ]
}

proptest! {
    /// However the events fall, at most one plan tool is active, and none
    /// while the 3D view is up.
    #[test]
    fn no_event_sequence_leaves_two_tools_active(events in prop::collection::vec(any_event(), 0..80)) {
        let mut m = Model::new();
        for ev in events {
            m = m.apply(ev);
            prop_assert!(m.active_plan_tools() <= 1);
            if m.shell.view == View::View3d {
                prop_assert_eq!(m.plan.mode, Mode::Select);
            }
        }
    }

    /// Esc leaves the proposal region and the proposal bar exactly as they were.
    #[test]
    fn esc_never_changes_a_pending_proposal(events in prop::collection::vec(any_event(), 0..80)) {
        let mut m = Model::new();
        for ev in events {
            let before = m;
            m = m.apply(ev);
            if matches!(ev, Ev::Esc) {
                prop_assert_eq!(m.shell.proposal, before.shell.proposal);
                prop_assert_eq!(m.bar, before.bar);
            }
        }
    }
}

#[test]
fn the_model_reaches_a_pending_proposal_with_a_tool_active() {
    // A guard that the generators can reach the states the properties are about.
    let m = [
        Ev::Shell(shell::Event::OpenProject { valid: true }),
        Ev::Plan(plan_tool::Event::ToolKey(Tool::Walls)),
        Ev::Shell(shell::Event::Propose { accepted: true }),
        Ev::Esc,
    ]
    .into_iter()
    .fold(Model::new(), Model::apply);
    assert_eq!(m.shell.proposal, shell::Region::Pending);
    assert_eq!(
        m.plan.mode.tool(),
        Tool::Select,
        "Esc left the tool, not the proposal"
    );
}
