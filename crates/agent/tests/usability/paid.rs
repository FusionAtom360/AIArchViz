use super::*;

// ----- The paid run -------------------------------------------------------

/// Counts the input tokens every model call of the run takes.
struct Metered {
    inner: OpenAi,
    used: Arc<AtomicUsize>,
    cap: usize,
}

impl AgentBackend for Metered {
    fn provider(&self) -> &str {
        self.inner.provider()
    }

    fn model(&self) -> &str {
        self.inner.model()
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        if self.used.load(Ordering::SeqCst) >= self.cap {
            return Err(AgentError::Provider("the token cap is reached".to_string()));
        }
        let turn = self.inner.complete(request)?;
        let tokens = self
            .inner
            .last_prompt_tokens()
            .map_or_else(|| estimate_tokens(request), |t| t as usize);
        self.used.fetch_add(tokens, Ordering::SeqCst);
        Ok(turn)
    }
}

/// The user, played by the model, from the persona prompt.
struct ModelUser {
    backend: Metered,
    goal: String,
    system: String,
    messages: Vec<Message>,
}

impl MockUser for ModelUser {
    fn open(&mut self) -> String {
        self.goal.clone()
    }

    fn answer(&mut self, agent_text: &str, panel: &Panel) -> UserAct {
        let shown = if panel.confirm_asked {
            format!(
                "{agent_text}\n[Panel: a proposal waits for you. It says: {}. Please confirm it.]",
                panel.echo.join("; ")
            )
        } else {
            format!("{agent_text}\n[Panel: nothing waits for you.]")
        };
        self.messages.push(Message::User(shown));
        let turn = self.backend.complete(&Request {
            system: &self.system,
            tools: &[],
            messages: &self.messages,
        });
        match turn {
            Ok(t) => {
                self.messages.push(Message::Assistant {
                    text: t.text.clone(),
                    calls: Vec::new(),
                });
                if t.text
                    .trim()
                    .trim_end_matches('.')
                    .eq_ignore_ascii_case("done")
                {
                    UserAct::Done
                } else {
                    UserAct::Say(t.text)
                }
            }
            Err(_) => UserAct::Done,
        }
    }
}

#[test]
#[ignore = "calls OpenAI with the stored key and costs money"]
fn the_scenarios_with_the_model_as_agent_and_as_user() {
    let set = scenarios().unwrap_or_else(|e| panic!("{e:?}"));
    paid(&set.scenarios, "usability-1");
}

#[test]
#[ignore = "calls OpenAI with the stored key and costs money"]
fn the_skilled_scenarios_with_the_model_as_agent_and_as_user() {
    let set = skilled_scenarios().unwrap_or_else(|e| panic!("{e:?}"));
    paid(&set.scenarios, "usability-2");
}

fn paid(scenarios: &[Scenario], default_out: &str) {
    let env = |name: &str, default: usize| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    let runs = env("ARCHVIZ_USABILITY_RUNS", 3);
    let cap = env("ARCHVIZ_USABILITY_TOKEN_CAP", 10_000_000);
    let out = std::env::var("ARCHVIZ_USABILITY_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../docs")
                .join(default_out)
        });
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{e}"));
    let used = Arc::new(AtomicUsize::new(0));
    let mut summary = String::new();
    // `ARCHVIZ_USABILITY_ONLY` limits the run to scenario ids containing it.
    let only = std::env::var("ARCHVIZ_USABILITY_ONLY").unwrap_or_default();
    for scenario in scenarios.iter().filter(|s| s.id.contains(&only)) {
        for run in 0..runs {
            if used.load(Ordering::SeqCst) >= cap {
                println!(
                    "token cap reached; stopping before {} run {run}",
                    scenario.id
                );
                break;
            }
            let key = read_api_key().unwrap_or_else(|e| panic!("{e}"));
            let agent = Metered {
                inner: OpenAi::new(key, OPENAI_MODEL),
                used: Arc::clone(&used),
                cap,
            };
            let key = read_api_key().unwrap_or_else(|e| panic!("{e}"));
            let mut user = ModelUser {
                backend: Metered {
                    inner: OpenAi::new(key, OPENAI_MODEL),
                    used: Arc::clone(&used),
                    cap,
                },
                goal: scenario.goal.clone(),
                system: persona_prompt(scenario),
                messages: Vec::new(),
            };
            let record = run_scenario(scenario, run as u32, Box::new(agent), &mut user);
            let text = transcript(scenario, &record);
            println!("{text}");
            let project = serde_json::to_string(&record.final_document).unwrap_or_default();
            let file = out.join(format!("{}-{run}.txt", scenario.id));
            std::fs::write(&file, format!("{text}\nfinal project:\n{project}\n"))
                .unwrap_or_else(|e| panic!("{e}"));
            let c = counts(&record);
            summary.push_str(&format!(
                "{} run {run}: actions {}, questions {}, confirms {}, commits {}, determined after {:?}, violations {}\n",
                scenario.id,
                c.user_actions(),
                c.questions,
                c.confirms,
                c.commits,
                record.determined_after,
                check_run(scenario, &record).len()
            ));
        }
    }
    println!(
        "{summary}input tokens used: {}",
        used.load(Ordering::SeqCst)
    );
    assert!(
        !all_text(&out).contains("sk-"),
        "a key is in the transcripts"
    );
}

fn all_text(dir: &std::path::Path) -> String {
    common::all_files(dir)
}
