use std::{collections::{HashMap, HashSet}, env, process::*, sync::LazyLock};

use crate::{lexer::WordPart, parser::*};

pub struct Executor {
    variables: HashMap<String, String>,
    waiting_processes: Vec<Child>,
}

impl Executor {
    pub fn new() -> Self {
        let mut curr_inst = Executor { variables: HashMap::new(), waiting_processes: Vec::new() };
        // load in environment variables so we can edit them later
        for (var, val) in env::vars() {
            curr_inst.variables.insert(var, val);
        }
        curr_inst.variables.insert("?".to_owned(), "0".to_owned()); // want $? to be 0 by default
        curr_inst
    }

    // ironically does not set the assignments
    fn assignment_set(&mut self, assignments: Vec<Assignment>) -> Result<HashSet<(String, String)>, &'static str> {
        let mut set = HashSet::new(); // why did I do this instead of just a hashmap? don't ask idk
        for assignment in assignments {
            let name = assignment.name;
            let value: String = self.parse_word(assignment.value)?;
            set.insert((name, value));
        }

        Ok(set)
    }

    fn parse_word(&mut self, word: Word) -> Result<String, &'static str>{
        let mut parsed_word: String = String::new();
        for part in word {
            match part {
                WordPart::Literal(lit, _) => {
                    parsed_word.push_str(&lit);
                }
                WordPart::Var(var_name, _) => {
                    match self.variables.get(&var_name) {
                        Some(var_val) => {
                            parsed_word.push_str(var_val);
                        }
                        None => {
                            return Err("Variable does not exist!");
                        }
                    } 
                }
            }
        }
        Ok(parsed_word)
    }

    fn is_builtin_command(&mut self, command: &SimpleCommand) -> Result<bool, &'static str> {
        if command.argv.len() > 0 {
            let command_name: String = self.parse_word(command.argv[0].clone())?;
            // would have prefered to do this the right way with an array of constants but Rust was being an ass about it
            // so I guess we'll have to do it the dumb way
            Ok(command_name.eq("cd") || command_name.eq("exit"))
        }
        else {Ok(false)}
    }

    fn run_builtin_command(&mut self, builtin: &SimpleCommand) -> Result<(), &'static str> {
        match self.parse_word(builtin.argv[0].clone())?.as_str() {
            "cd" => {
                if builtin.argv.len() != 2 {
                    return Err("ERROR: cd Can Only Accept One Parameter!");
                }
                else {
                    match env::set_current_dir(self.parse_word(builtin.argv[1].clone())?) {
                        Ok(_) => {Ok(())},
                        Err(_) => return Err("Uh oh! Unable to change directories!"),
                    }
                }
            }
            "exit" => {
                println!("logout");
                exit(0);
            }
            _ => {
                Err("Unknown Builtin???")
            }
        }
    }

    fn pipeline(&mut self, pipeline: Pipeline, foreground: bool) -> Result<(), &'static str> {
        // the nice thing is that builtins only run if they're the first thing
        // if they're in the middle of a pipe sequence, they're just ignored (sort of)
        if pipeline.commands.len() == 1 && self.is_builtin_command(&pipeline.commands[0])? {
            return self.run_builtin_command(&pipeline.commands[0]);
        }

        let mut commands: Vec<Command> = Vec::new();
        
        for i in 0..pipeline.commands.len() {
            
        }

        Ok(())
    }

    fn exit_code(&mut self) -> String {
        return self.variables.get("?").unwrap().clone();
    }

    fn and_or(&mut self, and_or: AndOr, foreground: bool) -> Result<(), &'static str> {
        if !and_or.rest.is_empty() && !foreground{
            Err("Cannot run multiple pipelines in the background!")
        }
        else {
            self.pipeline(and_or.first, foreground)?; // this should auto set $?
            // note that due to the if condition, foreground only matters for ^
            // the loop below will never run if foreground == false
            for (op, pipeline) in and_or.rest {
                // assume that every pipeline call sets $? appropriately
                match op {
                    AndOrOp::And => {
                        if self.exit_code().eq("0") {
                            self.pipeline(pipeline, foreground)?;
                        }
                    }
                    AndOrOp::Or => {
                        if self.exit_code().ne("0") {
                            self.pipeline(pipeline, foreground)?;
                        }
                    }
                }
            }
            Ok(())
        }
    }

    pub fn run(&mut self, input: Sequence) -> Result<(), &'static str> {
        for (and_or, foreground) in input.items {
            self.and_or(and_or, foreground)?;
        }
        Ok(())
    }
}