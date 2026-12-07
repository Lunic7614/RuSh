/**
 * Program: RuSh
 * Author: Isa Abdulrazaq
 * Purpose: A simple interactive Shell written in Rust
 * Supported features:
 *  - basic command execution
 *  - variable assignment and expansion
 *  - setting of environment variables
 *  - simple redirects
 *  - pipes between programs
 *  - && and || between pipelines to control execution flow
 *  - foreground and background (but no process group based job control)
 * Usage:
 *  cargo r
 *  -- rebuilds the program into a native executable for your operating system and runs it. Since it runs through the compiler, also displays any warnings/errors
 *  ./target/debug/rush for linux or ./target/debug/rush.exe for windows (not fully supported)
 *  -- if the program has already been built once, the executable is saved in the ./target/debug directory and can be ran directly from there
 */

use std::{env, eprintln, println, process::*, format};
use colored::*;
use rustyline::error::ReadlineError;
use rustyline::{DefaultEditor};

use crate::execution::Executor;
use crate::parser::Sequence;

mod lexer;
mod parser;
mod execution;

/**
 * Used to build the shell's prompt. Get's the current username from the system's environment variables.
 * One could make an argument that this should actually pull from the symbol table of the shell itself (see execution.rs)
 * but I wrote this before finishing the Executor so this'll do. Let's just assume no user-switching occurs
 * Arguments:
 *  None.
 * Returns:
 *  A String containing the current username
 * Pre-conditions:
 *  one of the username associated environment variables has been set by the OS
 * Note:
 *  This function was AI-generated
 */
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
        // the maybe here is incase the reader detects some sort of error while reading input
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
        
        // lazy lexing. Real shells allow you to continue input if it is insufficient (i.e an unclosed quote)
        // such a feature is not yet supported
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
        // now that we have an array of tokens, we can actually parse them to build an AST
        // the AST acts as our interpreter instruction-set here.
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
