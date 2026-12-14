use anyhow::Result;
use crabforge_core::offline_agent::{Reply, Session};
use std::{
    io::{self, BufRead, IsTerminal, Read, Write},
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
    if let Some(mut prompt) = prompt {
        if prompt == "-" {
            prompt.clear();
            io::stdin()
                .lock()
                .take(128 * 1024 + 1)
                .read_to_string(&mut prompt)?;
        }
        tokio::select! {
            reply = session.ask(&prompt) => print_reply(reply?),
            interrupted = tokio::signal::ctrl_c() => { interrupted?; eprintln!("Turn cancelled"); }
        }
        return Ok(());
    }
    let stdin = io::stdin();
    let terminal = stdin.is_terminal();
    if terminal {
        eprintln!(
            "/review <goal> prepares a private draft. /review resumes it. /exit closes the session."
        );
    }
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
            interrupted = tokio::signal::ctrl_c() => {
                interrupted?;
                if !terminal {
                    break;
                }
                eprintln!("Turn cancelled. Repeat the message to reuse completed reads, or type /exit.");
            }
        }
    }
    Ok(())
}

fn print_reply(reply: Reply) {
    if let Some(id) = &reply.review_id {
        if reply.finish == "paused" {
            eprintln!(
                "Reply saved. Retrying may incur another model charge.\n/resume {id} · /skip {id} · /discard {id}"
            );
        } else {
            eprintln!(
                "Check for sensitive data before sharing. No browser request was sent.\n/reply {id} <answer> · /skip {id} · /discard {id}"
            );
        }
    } else if reply.finish == "none" {
        eprintln!("No pending review for this selection.");
        return;
    } else if reply.finish == "discarded" {
        eprintln!("Review discarded.");
        return;
    }
    if !reply.tools.is_empty() {
        eprintln!("Tools used · {}", reply.tools.join(", "));
    }
    println!("{}", reply.text);
    if reply.finish == "length" {
        eprintln!("The model reached its output limit.");
    }
}
