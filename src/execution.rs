use std::{collections::{HashMap, HashSet}, env, process::*};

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
    fn assignment_set(&mut self, assignments: &Vec<Assignment>) -> Result<HashSet<(String, String)>, &'static str> {
        let mut set = HashSet::new(); // why did I do this instead of just a hashmap? don't ask idk
        for assignment in assignments {
            let name = assignment.name.clone();
            let value: String = self.parse_word(assignment.value.clone());
            set.insert((name, value));
        }

        Ok(set)
    }

    fn parse_word(&mut self, word: Word) -> String{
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
                            // don't push anything if the variable doesn't exist
                        }
                    } 
                }
            }
        }
        parsed_word
    }

    fn is_builtin_command(&mut self, command: &SimpleCommand) -> Result<bool, &'static str> {
        if command.argv.len() > 0 {
            let command_name: String = self.parse_word(command.argv[0].clone());
            // would have prefered to do this the right way with an array of constants but Rust was being an ass about it
            // so I guess we'll have to do it the dumb way
            Ok(command_name.eq("cd") || command_name.eq("exit"))
        }
        else {Ok(false)}
    }

    fn run_builtin_command(&mut self, builtin: &SimpleCommand) -> Result<(), &'static str> {
        match self.parse_word(builtin.argv[0].clone()).as_str() {
            "cd" => {
                if builtin.argv.len() != 2 {
                    return Err("ERROR: cd Can Only Accept One Parameter!");
                }
                else {
                    match env::set_current_dir(self.parse_word(builtin.argv[1].clone())) {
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

    fn create_command(&mut self, command: &SimpleCommand) -> Result<Command, &'static str> {
        if command.argv.len() == 0 {
            Err("No command being called!")
        }
        else {
            let mut out_command = Command::new(self.parse_word(command.argv[0].clone()));
            for i in 1..command.argv.len() {
                out_command.arg(self.parse_word(command.argv[i].clone()));
            }
            // assignments paired with a command are treated as environment variables for that command
            let env_vars = self.assignment_set(&command.assignments)?;
            for (var, val) in env_vars{
                out_command.env(var, val);
            }
            Ok(out_command)
        }
    }

    fn pipeline(&mut self, pipeline: Pipeline, foreground: bool) -> Result<(), &'static str> {
        // the nice thing is that builtins only run if they're the first thing
        // if they're in the middle of a pipe sequence, they're just ignored (sort of)
        if pipeline.commands.len() == 1 {
            if pipeline.commands[0].argv.len() == 0 {
                // assignment statements only change the variables "symbol table" if they aren't associated with a command or pipeline
                // i.e yes=no | less will NOT assing the value "no"  to the variable $yes
                let assign_set = self.assignment_set(&pipeline.commands[0].assignments)?;
                for (var_name, value) in assign_set {
                    self.variables.insert(var_name, value);
                }
                self.variables.insert("?".to_owned(), "0".to_owned()); // assignment statements have exit code 0
                return Ok(())
            }
            else if self.is_builtin_command(&pipeline.commands[0])? {
                return self.run_builtin_command(&pipeline.commands[0]);
            }
        }

        let mut commands: Vec<Command> = Vec::new();
        let mut indices_to_skip: Vec<usize> = Vec::new(); // so we don't have to run is_builtin_command again in our second pass
        // handle the first command first to setup proper pipe chain
        commands.push(self.create_command(&pipeline.commands[0])?);

        /*for i in 1..pipeline.commands.len() {
            if !self.is_builtin_command(&pipeline.commands[i])? {
                commands.push(self.create_command(&pipeline.commands[i])?);
            }
            else {indices_to_skip.push(i);}
        }*/
        

        if foreground {
            match commands[0].status() {
                Ok(_) => {}
                Err(_) => {return Err("Command not found!")}
            }
        }
        else {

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