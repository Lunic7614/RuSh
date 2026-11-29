use std::{io::{self, Write}, print, println, process::*, env};
use colored::*;

fn get_prompt_username() -> String {
    env::var("USER")
        .or_else(|_| env::var("LOGNAME"))
        .or_else(|_| env::var("USERNAME"))
        .unwrap_or_else(|_| String::from("user"))
}

fn main() {
    let username = get_prompt_username();
    loop {
        let mut user_in: String = String::new();
        print!("{}:{}$ ", username.green(),std::env::current_dir().unwrap().to_str().unwrap().blue());
        // force buffer flush because sometimes it doesn't do it without \n
        let _ = io::stdout().flush();
        io::stdin().read_line(&mut user_in).expect("Failed to read input");
        let in_arr: Vec<&str> = user_in.trim().split(" ").collect();
        //println!("Command to run: {:?}", in_arr);
        //println!("{}", in_arr[0]);
        if in_arr[0].eq("cd") {
            if in_arr.len() != 2 {
                println!("{}", "ERROR: cd Can Only Accept One Parameter!".red());
            }
            else {
                env::set_current_dir(in_arr[1]);
            }
        }
        else {
            let mut test = Command::new(in_arr[0]);
            for i in 1..in_arr.len() {
                test.arg(in_arr[i]);
            }
            //println!("running: {:?}", test);
            let status = test.status().unwrap();
            println!("{:?}", status);
        }
    }
}
