use std::{io, print, println, process::*};

fn main() {
    loop {
        let mut user_in: String = String::new();
        io::stdin().read_line(&mut user_in).expect("Failed to read input");
        let in_arr: Vec<&str> = user_in.trim().split(" ").collect();
        println!("Command to run: {:?}", in_arr);
        println!("{}", in_arr[0]);
        let mut test = Command::new(in_arr[0]);
        for i in 1..in_arr.len() {
            test.arg(in_arr[i]);
        }
        /*test.stdout(Stdio::piped());
        test.stdin(Stdio::piped());
        println!("{:?}", test.get_program());
        test.spawn().expect("uh oh");*/
        //test.stdout(Stdio::inherit());
        println!("running: {:?}", test);
        let status = test.status().unwrap();
        println!("{:?}", status);
        //test.output();
    }
}
