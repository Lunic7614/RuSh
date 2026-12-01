use std::{env,  io::{self, Write}, print, println, process::*};
use colored::*;

fn get_prompt_username() -> String {
    env::var("USER")
        .or_else(|_| env::var("LOGNAME"))
        .or_else(|_| env::var("USERNAME"))
        .unwrap_or_else(|_| String::from("user"))
}

fn main() {
    //let cli_args: Vec<String> = env::args().collect();    // for later
    let username = get_prompt_username();
    //let variables: HashMap<String, String> = HashMap::new();  // for later
    loop {
        let mut user_in: String = String::new();
        print!("{}:{}$ ", username.green(),std::env::current_dir().unwrap().to_str().unwrap().blue()); // shell prompt
        // force buffer flush because sometimes it doesn't do it without \n
        let _ = io::stdout().flush();
        io::stdin().read_line(&mut user_in).expect("Failed to read input");
        let in_arr: Vec<&str> = user_in.trim().split(" ").collect();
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
                    Err(error) => {println!("{}\n{}","An Error Occured During Execution:".red(), error.to_string().red())},
                }
            }
        }
    }
}
