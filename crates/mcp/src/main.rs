//! `archviz-mcp --project <folder> [--max-tier T0|T1|T2]`: the MCP server on
//! stdin and stdout. It talks to the app that has the project open.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use archviz_cli::tools::Tier;
use archviz_mcp::{MAX_LINE_BYTES, PipeBackend, Server};

const USAGE: &str = "usage: archviz-mcp --project <folder> [--max-tier T0|T1|T2]";

fn parse_args(args: &[String]) -> Result<(PathBuf, Tier), String> {
    let mut project = None;
    let mut tier = Tier::T2;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or_else(|| USAGE.to_string())?;
        match flag.as_str() {
            "--project" => project = Some(PathBuf::from(value)),
            "--max-tier" => {
                tier = match value.as_str() {
                    "T0" => Tier::T0,
                    "T1" => Tier::T1,
                    "T2" => Tier::T2,
                    _ => {
                        return Err(
                            "T3 and T4 tools are not served yet; use T0, T1 or T2".to_string()
                        );
                    }
                }
            }
            _ => return Err(USAGE.to_string()),
        }
    }
    project.map(|p| (p, tier)).ok_or_else(|| USAGE.to_string())
}

/// Reads one line of at most [`MAX_LINE_BYTES`]; a longer one is skipped to its
/// end and returned as an oversized marker.
fn read_line(input: &mut impl BufRead, line: &mut String) -> std::io::Result<bool> {
    line.clear();
    let mut bytes = Vec::new();
    let limit = u64::try_from(MAX_LINE_BYTES + 1).unwrap_or(u64::MAX);
    let n = input.by_ref().take(limit).read_until(b'\n', &mut bytes)?;
    if n == 0 {
        return Ok(false);
    }
    if bytes.len() > MAX_LINE_BYTES && bytes.last() != Some(&b'\n') {
        // Discard the rest of the line.
        let mut rest = Vec::new();
        loop {
            rest.clear();
            let m = input
                .by_ref()
                .take(64 * 1024)
                .read_until(b'\n', &mut rest)?;
            if m == 0 || rest.last() == Some(&b'\n') {
                break;
            }
        }
        line.push_str(&"x".repeat(MAX_LINE_BYTES + 1));
        return Ok(true);
    }
    line.push_str(&String::from_utf8_lossy(&bytes));
    Ok(true)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (project, tier) = match parse_args(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let mut server = Server::new(tier);
    let mut backend = PipeBackend::new(project);
    let mut input = BufReader::new(std::io::stdin().lock());
    let mut out = std::io::stdout().lock();
    let mut line = String::new();
    loop {
        match read_line(&mut input, &mut line) {
            Ok(true) => {}
            Ok(false) | Err(_) => return ExitCode::SUCCESS,
        }
        if let Some(reply) = server.handle(&line, &mut backend)
            && writeln!(out, "{reply}").and_then(|()| out.flush()).is_err()
        {
            return ExitCode::SUCCESS;
        }
    }
}
