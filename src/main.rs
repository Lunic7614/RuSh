use std::{env, eprintln, io::{self, Write}, print, println, process::*, todo, format};
use colored::*;
use rustyline::error::ReadlineError;
use rustyline::{DefaultEditor, Result};

mod lexer;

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
    //let variables: HashMap<String, String> = HashMap::new();  // for later
    loop {
        let mut user_in: String = String::new();
        let prompt = format!("{}:{}$ ", username.green(),std::env::current_dir().unwrap().to_str().unwrap().blue()); // shell prompt
        // force buffer flush because sometimes it doesn't do it without \n
        let _ = io::stdout().flush();
        /*io::stdin().read_line(&mut user_in).expect("Failed to read input");*/

        let user_in_maybe = input_reader.readline(&prompt);
        match user_in_maybe {
            Ok(curr_line) => {
                input_reader.add_history_entry(curr_line.as_str());
                user_in.push_str(curr_line.as_str());
            }
            Err(ReadlineError::Eof) => {
                println!("logout");
                exit(0);
            }
            Err(err) => {
                eprintln!("uh oh");
                continue;
            }
        }


        let user_in_copy = user_in.clone(); // needed to keep the basic prototype running. WILL BE REMOVED LATER

        
        let tokens: Vec<lexer::Token>;
        match lexer::lex(user_in) {
            Ok(toks) => tokens = toks,
            Err(_) => {
                /*let mut old_input = user_in.clone();
                loop {
                    // keep prompting user for input until the tokens are sufficiently lexed
                    println!(">");
                    let mut next_in: String = String::new();
                    io::stdin().read_line(&mut next_in).expect("Failed to read input");
                    old_input.push_str(&next_in);
                    match lexer::lex(user_in) {
                        Ok(_) => todo!(),
                        Err(_) => todo!(),
                    }
                }*/
                todo!()
            }
        }
        
        
        let in_arr: Vec<&str> = user_in_copy.trim().split(" ").collect();
        match in_arr[0] {
            "cd" => {
                if in_arr.len() != 2 {
                    println!("{}", "ERROR: cd Can Only Accept One Parameter!".red());
                }
                else {
                    env::set_current_dir(in_arr[1]);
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
                    Err(error) => {eprintln!("{}\n{}","Failed to start process!:".red(), error.to_string().red())},
                }
            }
        }
    }
}
