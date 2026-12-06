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
    //let cli_args: Vec<String> = env::args().collect();    // for later
    let username = get_prompt_username();
    let mut exec: Executor = Executor::new();
    //let variables: HashMap<String, String> = HashMap::new();  // for later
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
        // force buffer flush because sometimes it doesn't do it without \n
        //let _ = io::stdout().flush();
        /*io::stdin().read_line(&mut user_in).expect("Failed to read input");*/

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


        //let user_in_copy = user_in.clone(); // needed to keep the basic prototype running. WILL BE REMOVED LATER

        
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

        /*let in_arr: Vec<&str> = user_in_copy.trim().split(" ").collect();
        match in_arr[0] {
            "cd" => {
                if in_arr.len() != 2 {
                    println!("{}", "ERROR: cd Can Only Accept One Parameter!".red());
                }
                else {
                    match env::set_current_dir(in_arr[1]) {
                        Ok(_) => {},
                        Err(_) => eprintln!("{}", "Uh oh! Unable to change directories!".red()),
                    }
                }
            }
            "exit" => {
                println!("logout");
                exit(0);
            }
            _ => {
                let mut test = Command::new(in_arr[0]);
                for i in 1..in_arr.len() {
                    test.arg(in_arr[i]);
                }
                let result = test.status();
                match result {
                    Ok(_) => {let status = result.unwrap().code().unwrap_or(-1);}, // later, once varibles are implemented we'll save this to $?
                    Err(error) => {eprintln!("{}\n{}","Failed to start process!".red(), error.to_string().red())},
                }
            }
        }*/
    }
}
