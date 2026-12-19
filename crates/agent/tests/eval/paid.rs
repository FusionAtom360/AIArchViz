use super::*;

// ------------------------------------------------------------ the paid run

#[derive(Default)]
struct Usage {
    calls: u64,
    input: u64,
    output: u64,
}

/// The real adapter, adding up what the provider counted.
struct Counting(OpenAi, Arc<Mutex<Usage>>);

impl AgentBackend for Counting {
    fn provider(&self) -> &str {
        self.0.provider()
    }

    fn model(&self) -> &str {
        self.0.model()
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let turn = self.0.complete(request);
        let mut usage = self.1.lock().unwrap_or_else(PoisonError::into_inner);
        usage.calls += 1;
        usage.input += self.0.last_prompt_tokens().unwrap_or(0);
        usage.output += self.0.last_output_tokens().unwrap_or(0);
        turn
    }
}

#[test]
#[ignore = "calls OpenAI with the stored key"]
fn evaluate_against_the_pinned_model() {
    let split = match std::env::var("ARCHVIZ_EVAL_SPLIT").as_deref() {
        Err(_) | Ok("dev") => Split::Dev,
        Ok("held_out") => Split::HeldOut,
        Ok(other) => panic!("ARCHVIZ_EVAL_SPLIT is dev or held_out, not {other}"),
    };
    let mut sets = shipped_sets().unwrap_or_else(|e| panic!("{e:?}"));
    if let Ok(ids) = std::env::var("ARCHVIZ_EVAL_CASES") {
        assert_eq!(split, Split::Dev, "held-out cases are run all together");
        let ids: BTreeSet<&str> = ids.split(',').collect();
        for set in sets.iter_mut().filter(|s| s.split == Split::Dev) {
            set.cases.retain(|c| ids.contains(c.id.as_str()));
        }
    }
    let out = std::env::var_os("ARCHVIZ_EVAL_OUT").map_or_else(
        || std::env::temp_dir().join("archviz-eval-out"),
        PathBuf::from,
    );
    let usage = Arc::new(Mutex::new(Usage::default()));
    let connect = || {
        let backend = Counting(OpenAi::from_credential_manager()?, usage.clone());
        Ok(Box::new(backend) as Box<dyn AgentBackend>)
    };
    let options = Options {
        split,
        runs: MIN_RUNS,
        workers: 4,
        pause: Duration::from_secs(15),
        out: Some(out.clone()),
    };
    let done = evaluate(&sets, &options, &connect);

    let half = done
        .report
        .splits
        .iter()
        .find(|s| s.split == split)
        .unwrap_or_else(|| panic!("no {split:?} half"));
    println!("model: {} {}", done.report.provider, done.report.model);
    println!(
        "{}",
        serde_json::to_string(half).unwrap_or_else(|e| panic!("{e}"))
    );
    if split == Split::HeldOut {
        println!(
            "{}",
            serde_json::to_string(&done.report.acceptance).unwrap_or_else(|e| panic!("{e}"))
        );
    } else {
        println!("wrong runs are in {}", out.display());
    }
    let usage = usage.lock().unwrap_or_else(PoisonError::into_inner);
    println!(
        "tokens: {} input, {} output, {} model calls",
        usage.input, usage.output, usage.calls
    );
    let mut why: BTreeMap<&str, u32> = BTreeMap::new();
    for failure in &done.failures {
        *why.entry(failure.as_str()).or_default() += 1;
    }
    println!("runs with no answer: {}", done.failures.len());
    for (failure, count) in why {
        println!("  {count}: {failure}");
    }
}
