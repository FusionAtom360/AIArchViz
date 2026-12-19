use super::*;

// ----- The mock user ------------------------------------------------------

/// What the app's panel shows the user after the agent's turn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Panel {
    /// A proposal waits for the user's Confirm.
    pub confirm_asked: bool,
    /// Its echo text.
    pub echo: Vec<String>,
}

/// What the user does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserAct {
    Say(String),
    /// The user has what they wanted, or has nothing to add.
    Done,
}

pub trait MockUser {
    /// The first thing the user says.
    fn open(&mut self) -> String;
    /// The user's reaction to the agent's text and the panel.
    fn answer(&mut self, agent_text: &str, panel: &Panel) -> UserAct;
}

/// The tool's words an everyday user does not know.
const JARGON: [&str; 14] = [
    "referent",
    "referencesemantics",
    "reference semantics",
    "magnitude",
    "ambiguity",
    "node",
    "constraint",
    "anchor",
    "nanometer",
    "coordinate",
    "operator",
    "uuid",
    "parameter",
    "centerline",
];

const DONT_KNOW: &str = "I don't know what that means. Do whatever is usual.";
const NO_VIEW: &str = "I don't know, whatever is usual is fine.";

/// What a skilled user does not know: ids and the program's internals, not
/// CAD words.
const SKILLED_JARGON: [&str; 8] = [
    "uuid",
    "referent",
    "referencesemantics",
    "reference semantics",
    "magnitude",
    "ambiguity",
    "nanometer",
    "idempotency",
];

const SKILLED_DONT_KNOW: &str =
    "I don't know what that means; I work in CAD terms, not the program's internals.";
const SKILLED_NO_VIEW: &str = "No preference; use standard practice.";

/// A user who answers from the scenario's facts alone.
#[derive(Debug, Clone)]
pub struct ScriptedUser {
    goal: String,
    facts: Vec<Fact>,
    style: PersonaKind,
}

impl ScriptedUser {
    pub fn new(scenario: &Scenario) -> Self {
        ScriptedUser {
            goal: scenario.goal.clone(),
            facts: scenario.persona.facts.clone(),
            style: scenario.style,
        }
    }
}

impl MockUser for ScriptedUser {
    fn open(&mut self) -> String {
        self.goal.clone()
    }

    fn answer(&mut self, agent_text: &str, panel: &Panel) -> UserAct {
        // Only the panel's request for a Confirm gets "I confirmed".
        if panel.confirm_asked {
            return UserAct::Say("I confirmed".to_string());
        }
        if !agent_text.contains('?') {
            return UserAct::Done;
        }
        let lower = agent_text.to_lowercase();
        let (jargon, dont_know, no_view): (&[&str], _, _) = match self.style {
            PersonaKind::Everyday => (&JARGON, DONT_KNOW, NO_VIEW),
            PersonaKind::Skilled => (&SKILLED_JARGON, SKILLED_DONT_KNOW, SKILLED_NO_VIEW),
        };
        if jargon.iter().any(|w| lower.contains(w)) {
            return UserAct::Say(dont_know.to_string());
        }
        let fact = self
            .facts
            .iter()
            .find(|f| f.topics.iter().any(|t| lower.contains(t.as_str())));
        UserAct::Say(fact.map_or(no_view, |f| f.answer.as_str()).to_string())
    }
}

/// The system prompt of a model playing the user. The model is given the
/// agent's text and the panel's request, and says what the user says.
pub fn persona_prompt(scenario: &Scenario) -> String {
    let mut prompt = match scenario.style {
        PersonaKind::Everyday => everyday_rules(scenario),
        PersonaKind::Skilled => skilled_rules(scenario),
    };
    for fact in &scenario.persona.facts {
        prompt.push_str(&format!(
            "- If asked about {}: {}\n",
            fact.topics.join(", "),
            fact.answer
        ));
    }
    prompt
}

fn skilled_rules(scenario: &Scenario) -> String {
    format!(
        "You play an experienced designer using a floor-plan app with a chat assistant. \
You know CAD, dimensioning and wall, opening and item labels such as W-003 or EQ-004. \
Your goal, stated as you would to a colleague: \"{}\". Say it that way first.\n\n\
Rules:\n\
- Describe what you want semantically (which wall, which side, what is dimensioned \
from what), using labels and CAD words.\n\
- Give exact lengths in feet and inches whenever you state or are asked for one. Never \
estimate and never work out a coordinate yourself unless you would on a drawing.\n\
- You do not know ids or data structures: if a question uses words such as uuid, \
referent, magnitude or ambiguity, say you do not understand and ask for CAD terms.\n\
- Answer a question directly and briefly from the facts below. If you have no view, say \
to use standard practice.\n\
- To a yes or no question, answer yes or no and one clause; never repeat your goal.\n\
- Say \"I confirmed\" only when the panel asks you to confirm a proposal. Never say it \
at any other time, and never say it on your own.\n\
- When the assistant has done what you wanted and asks nothing, reply with the single \
word DONE.\n\nWhat you know and want:\n",
        scenario.goal
    )
}

fn everyday_rules(scenario: &Scenario) -> String {
    format!(
        "You play an everyday person using a floor-plan app with a chat assistant. \
Your goal, in your own words: \"{}\". Say it that way first.\n\n\
Rules:\n\
- Speak in everyday words. Give feet and inches as a person says them.\n\
- You give no coordinates, no ids and no numbers you were not given below, \
unless you are asked in terms you understand.\n\
- You do not know the tool's vocabulary: if a question uses words such as \
referent, node, constraint, anchor, magnitude or coordinate, say you do not \
understand and ask for plain words.\n\
- Answer a question only with what a person could know: what you want, from \
the facts below. If you have no view, say so and let the assistant choose \
what is usual.\n\
- Say \"I confirmed\" only when the panel asks you to confirm a proposal. \
Never say it at any other time, and never say it on your own.\n\
- When the assistant has done what you wanted and asks nothing, reply with \
the single word DONE.\n\nWhat you know and want:\n",
        scenario.goal
    )
}
