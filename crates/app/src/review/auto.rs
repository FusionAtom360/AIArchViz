use super::*;

impl Review {
    /// Why auto_commit_unambiguous does not commit this proposal, each
    /// reason in a few words; empty when it may.
    pub fn asks(&self) -> Vec<String> {
        let result = &self.pending.result;
        let mut out = Vec::new();
        let mut count = |n: usize, one: &str, many: &str| {
            if n > 0 {
                out.push(format!("{n} {}", if n == 1 { one } else { many }));
            }
        };
        let (policy, other): (Vec<&Value>, Vec<&Value>) = array(&result["ambiguities"])
            .iter()
            .partition(|a| a["kind"] == "policy_choice");
        count(other.len(), "ambiguity", "ambiguities");
        count(
            policy.len(),
            "choice of alternatives",
            "choices of alternatives",
        );
        count(self.proposed.len(), "Proposed value", "Proposed values");
        let consequences = array(&result["consequences"]);
        let removed = consequences
            .iter()
            .filter(|id| {
                array(&result["diff"])
                    .iter()
                    .any(|d| d["id"] == **id && d["change"] == "removed")
            })
            .count();
        count(
            consequences.len() - removed,
            "other element moves",
            "other elements move",
        );
        count(
            removed,
            "other element is removed",
            "other elements are removed",
        );
        count(
            self.demoted.len(),
            "measurement made reference",
            "measurements made reference",
        );
        count(
            self.transcribed.len(),
            "transcribed dimension",
            "transcribed dimensions",
        );
        count(self.conflicts.lines.len(), "conflict", "conflicts");
        let (blocking, advisory): (Vec<_>, Vec<_>) = self
            .marks
            .iter()
            .filter(|m| !m.accepted)
            .partition(|m| m.key.kind.blocks_commit());
        count(
            blocking.len(),
            "violation not accepted",
            "violations not accepted",
        );
        count(advisory.len(), "door warning", "door warnings");
        out
    }

    /// A commit without review, only when the user's level allows it: at
    /// `Unambiguous` for an unambiguous proposal, at `AllButBlocked` for any
    /// that is not blocked. A blocked proposal never (DEC-42).
    pub fn auto(&self, settings: &Settings) -> Option<Confirmed> {
        let allowed = match settings.auto_commit {
            AutoCommit::Off => false,
            AutoCommit::Unambiguous => self.unambiguous(),
            AutoCommit::AllButBlocked => self.blocked.is_empty(),
        };
        allowed.then(|| Confirmed(self.pending.clone()))
    }

    /// The entities behind `proposed` and `consequences`, sorted, so the
    /// plan can mark what a commit without review left as Proposed (DEC-42).
    pub fn auto_entities(&self) -> Vec<Uuid> {
        let result = &self.pending.result;
        let proposed = array(&result["flags"])
            .iter()
            .filter_map(|f| uuid(&f["proposed_value"]["id"]));
        let moved = array(&result["consequences"]).iter().filter_map(uuid);
        proposed
            .chain(moved)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}
