use anyhow::Result;
use crabforge_core::offline_agent::{Reply, Session};
use std::{
    io::{self, BufRead, IsTerminal, Write},
    path::Path,
};

pub(super) async fn run(
    root: &Path,
    model: &str,
    prompt: Option<String>,
    workspace: Option<&Path>,
    skills: &[String],
    web_model: Option<&str>,
) -> Result<()> {
    let mut session = Session::open_configured(
        root,
        model,
        workspace,
        skills,
        web_model,
        Default::default(),
    )?;
    if let Some(prompt) = prompt {
        tokio::select! {
            reply = session.ask(&prompt) => print_reply(reply?),
            interrupted = tokio::signal::ctrl_c() => { interrupted?; eprintln!("Turn cancelled"); }
        }
        return Ok(());
    }
    let stdin = io::stdin();
    let terminal = stdin.is_terminal();
    let mut input = stdin.lock();
    let mut line = String::new();
    loop {
        if terminal {
            eprint!("You> ");
            io::stderr().flush()?;
        }
        line.clear();
        if input.read_line(&mut line)? == 0 || line.trim() == "/exit" {
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        tokio::select! {
            reply = session.ask(line.trim_end()) => match reply {
                Ok(reply) => print_reply(reply),
                Err(error) if terminal => eprintln!("{error:#}"),
                Err(error) => return Err(error),
            },
            interrupted = tokio::signal::ctrl_c() => { interrupted?; break; }
        }
    }
    Ok(())
}

fn print_reply(reply: Reply) {
    if !reply.tools.is_empty() {
        eprintln!("Tools used · {}", reply.tools.join(", "));
    }
    println!("{}", reply.text);
    if reply.finish == "length" {
        eprintln!("The model reached its output limit.");
    }
}
