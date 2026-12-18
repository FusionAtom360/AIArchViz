use super::*;

impl Review {
    /// The commands of this proposal with `choice` made, to propose again
    /// (Q-86 (2)). `ids` gives the command id and idempotency key of a
    /// command this adds. A pick or an absorb is set on every move of the
    /// proposal (the app's proposals hold one).
    pub fn rechosen(
        &self,
        choice: &Choice,
        mut ids: impl FnMut() -> (Uuid, Uuid),
    ) -> Result<Vec<Command>, String> {
        let mut commands = self.commands();
        match choice {
            Choice::Accept { key, on } => {
                let at = commands.iter().position(
                    |c| matches!(&c.action, Action::AcknowledgeViolations(a) if a.acknowledged),
                );
                match at {
                    Some(i) => {
                        if let Action::AcknowledgeViolations(a) = &mut commands[i].action {
                            a.keys.retain(|k| k != key);
                            if *on {
                                a.keys.push(key.clone());
                                a.keys.sort();
                            }
                            if a.keys.is_empty() {
                                commands.remove(i);
                            }
                        }
                    }
                    None if *on => {
                        let (id, idempotency_key) = ids();
                        commands.push(Command {
                            id,
                            idempotency_key,
                            action: Action::AcknowledgeViolations(AcknowledgeViolations {
                                keys: vec![key.clone()],
                                acknowledged: true,
                            }),
                        });
                    }
                    None => {}
                }
            }
            Choice::Pick { edit } => {
                for (e, _) in moves(&mut commands) {
                    *e = Some(*edit);
                }
            }
            Choice::Absorb { choice, on } => {
                for (_, a) in moves(&mut commands) {
                    a.retain(|c| c != choice);
                    if *on {
                        a.push(*choice);
                    }
                }
            }
            Choice::MakeReference { constraint } => {
                let s = self
                    .settle
                    .iter()
                    .find(|s| s.constraint == *constraint)
                    .ok_or("that constraint has no value to keep")?;
                let (id, idempotency_key) = ids();
                commands.push(Command {
                    id,
                    idempotency_key,
                    action: Action::SetConstraintValue(SetConstraintValue {
                        target: DimensionTarget::Constraint {
                            constraint: *constraint,
                        },
                        value: s.value,
                        status: Some(ConstraintStatus::Reference),
                        source: None,
                    }),
                });
            }
        }
        Ok(commands)
    }
}
