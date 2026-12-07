use std::{env, eprintln, println, process::*, format};
use colored::*;
use rustyline::error::ReadlineError;
use rustyline::{DefaultEditor};

use crate::execution::Executor;
use crate::parser::Sequence;

mod lexer;
mod parser;
mod execution;

fn get_prompt_username() -> String {
    env::var("USER")
        .or_else(|_| env::var("LOGNAME"))
        .or_else(|_| env::var("USERNAME"))
        .unwrap_or_else(|_| String::from("user"))
}

fn main() {
    let input_reader_maybe = DefaultEditor::new();
    let mut input_reader:DefaultEditor;
    match input_reader_maybe {
        Ok(reader) => {input_reader = reader;}
        Err(_) => {eprintln!("uh oh"); exit(-1);}
    }
    let username = get_prompt_username();
    let mut exec: Executor = Executor::new();
    // handler intentionally blank. This basically ignores ctrl+c on the shell itself (since RustyLine handles it for us)
    // but still passes the signal to a running child and terminates it.
    match ctrlc::set_handler(||{}) {
        Ok(_) => {}
        Err(_) => {
            eprintln!("{}","Unable to setup Ctrl+C signal handler!".red());
            eprintln!("{}","Aborting RuSh!".red())
        }
    }
    loop {
        let mut user_in: String = String::new();
        let prompt = format!("{}:{}$ ", username.green(),std::env::current_dir().unwrap().to_str().unwrap().blue()); // shell prompt
        let user_in_maybe = input_reader.readline(&prompt);
        match user_in_maybe {
            Ok(curr_line) => {
                let _ = input_reader.add_history_entry(curr_line.as_str());
                user_in.push_str(curr_line.as_str());
            }
            Err(ReadlineError::Eof) => {
                println!("logout");
                exit(0);
            }
            Err(_) => {
                eprintln!("uh oh");
                continue;
            }
        }
        
        let tokens: Vec<lexer::Token>;
        match lexer::lex(user_in) {
            Ok(toks) => tokens = toks,
            Err(_) => {
                eprintln!("{}","insufficient input!".red());
                eprintln!("{}","actual handling of this to be implemented later".red());
                continue;
            }
        }
        //println!("{:?}", tokens);
        let command_seq: Sequence;
        match parser::parse(tokens) {
            Ok(commands) => command_seq = commands,
            Err(_) => {
                eprintln!("{}","Improperly Structured command!".red());
                continue;
            }
        }
        //println!("{:?}", command_seq.items);

        match exec.run(command_seq) {
            Ok(_) => {}
            Err(string) => {
                eprintln!("{}", string.red())
            }
        }
    }
}
