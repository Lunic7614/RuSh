use std::{collections::{HashMap, HashSet}, env, fs::File, process::*};

use crate::{lexer::WordPart, parser::*};

#[derive(Debug)]
struct Variable {
    value: String,
    env_var: bool // check if the variable should be treated as an environment variable
}

pub struct Executor {
    variables: HashMap<String, Variable>,
    waiting_processes: Vec<Child>,
}

impl Executor {
    pub fn new() -> Self {
        let mut curr_inst = Executor { variables: HashMap::new(), waiting_processes: Vec::new() };
        // load in environment variables so we can edit them later
        for (var, val) in env::vars_os().map(|(var_os, val_os)| (var_os.to_string_lossy().to_string(), val_os.to_string_lossy().to_string()) ) {
            curr_inst.variables.insert(var, Variable { value: val, env_var: true });
        }
        curr_inst.variables.insert("?".to_owned(), Variable { value: "0".to_owned(), env_var: false }); // want $? to be 0 by default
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
                            parsed_word.push_str(&var_val.value);
                        }
                        None => {
                            // do nothing on non-existent vars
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
            Ok(command_name.eq("cd") || command_name.eq("exit") || command_name.eq("export"))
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
            "export" => {
                // we won't mimic full shell behaviour and will instead
                // only allow exporting pre-existing vars
                if builtin.argv.len() != 2 {
                    return Err("ERROR: export Can Only Accept One Parameter!");
                }
                else {
                    let var_name = self.parse_word(builtin.argv[1].clone());
                    match self.variables.get(&var_name) {
                        Some(value) => { 
                            self.variables.insert(var_name, Variable { value: value.value.clone(), env_var: true });
                            Ok(())    
                        }
                        None => {
                            Err("Unknown variable!")
                        }
                    }
                }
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
            out_command.env_clear();
            // ironically here val is of type variable lol
            for (var, val) in self.variables.iter() {
                if val.env_var {
                    //println!("{} is {:?}", var, val);
                    out_command.env(var, val.value.clone());
                }
            }
            // assignments paired with a command are treated as environment variables for that command
            let env_vars = self.assignment_set(&command.assignments)?;
            for (var, val) in env_vars{
                out_command.env(var, val);
            }
            Ok(out_command)
        }
    }

    fn apply_redirects(&mut self, command: &mut Command, redirects: &Vec<Redirect>) -> Result<(), &'static str> {
        for redirect in redirects {
            match redirect.kind {
                RedirKind::In => {
                    let in_file = File::open(self.parse_word(redirect.target.clone()));
                    match in_file {
                        Ok(input) => {
                            command.stdin(input);
                        }
                        Err(_) => {
                            return Err("Could not open file!");
                        }
                    }
                }
                RedirKind::Out => {
                    let out_file = File::create(self.parse_word(redirect.target.clone()));
                    match out_file {
                        Ok(output) => {
                            command.stdout(output);
                        } 
                        Err(_) => {
                            return Err("Could not create file!");
                        }
                    }
                }
                RedirKind::Append => {
                    let append_file = File::options().append(true).create(true).open(self.parse_word(redirect.target.clone()));
                    match append_file {
                        Ok(output) => {
                            command.stdout(output);
                        }
                        Err(_) => {
                            return  Err("Could not append to file!");
                        }
                    }
                }
            }
        }

        Ok(())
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
                    //self.variables.insert(var_name, value);
                    match self.variables.get(&var_name) {
                        Some(prev_val) => {
                            // perserve env_var status if the variable already exists
                            self.variables.insert(var_name, Variable { value, env_var: prev_val.env_var });
                        }
                        None => {
                            self.variables.insert(var_name, Variable { value, env_var: false });
                        }
                    }
                }
                self.variables.insert("?".to_owned(), Variable { value: "0".to_owned(), env_var: false }); // assignment statements have exit code 0
                return Ok(())
            }
            else if self.is_builtin_command(&pipeline.commands[0])? {
                return self.run_builtin_command(&pipeline.commands[0]);
            }
        }

        let mut commands: Vec<Option<Command>> = Vec::new();
        // handle the first command first to setup proper pipe chain
        commands.push(Some(self.create_command(&pipeline.commands[0])?));

        for i in 1..pipeline.commands.len() {
            if !self.is_builtin_command(&pipeline.commands[i])? {
                commands.push(Some(self.create_command(&pipeline.commands[i])?));
            }
            else {commands.push(None);}
        }
        
        // AI-Generated code block below

        let last = commands.len() - 1;
        let mut curr_children: Vec<Child> = Vec::new(); // only for this current run. Need the ability to distinguish for running foreground jobs
        // only background jobs go on the waiting_processes Vec
        let mut prev_stdout: Option<ChildStdout> = None;
        let mut last_failed = false;

        for (i, (stage, simple)) in commands.into_iter().zip(&pipeline.commands).enumerate() {
            let Some(mut cmd) = stage else {
                prev_stdout = None;                    // a skipped stage produces no output
                continue;
            };

            // 1. pipe wiring
            match prev_stdout.take() {
                Some(out) => { cmd.stdin(Stdio::from(out)); }
                None if i > 0 => { cmd.stdin(Stdio::null()); }   // upstream gave us no pipe: empty input
                None => {}                                        // first stage: inherit the terminal
            }
            if i < last { cmd.stdout(Stdio::piped()); }

            // 2. this stage's own redirects, after the wiring so they override it
            self.apply_redirects(&mut cmd, &simple.redirects)?;

            // 3. spawn
            match cmd.spawn() {
                Ok(mut child) => {
                    prev_stdout = child.stdout.take();
                    curr_children.push(child);
                }
                Err(_) => {
                    eprintln!("Command not found"); //hate that I have to do this in the backend.
                    self.variables.insert("?".to_owned(), Variable { value: "127".to_owned(), env_var: false });
                    if i == last {last_failed=true}
                }
            }            
        }

        // AI-generated code ends here
        let mut out: Result<(), &'static str> = Ok(());
    
        if foreground {
            for mut child in curr_children {
                match child.wait() {
                    Ok(exit_stat) => {
                        let status = exit_stat.code().unwrap_or(-1);
                        self.variables.insert("?".to_owned(), Variable { value: status.to_string(), env_var: false });
                    }
                    Err(_) => {
                        out = Err("Child not running?!");
                    }
                }
            }
            if last_failed {
                self.variables.insert("?".to_owned(), Variable { value: "127".to_owned(), env_var: false });
            }
        }
        else {
            self.waiting_processes.append(&mut curr_children);
        }

        out
    }

    fn exit_code(&mut self) -> String {
        return self.variables.get("?").unwrap().value.clone();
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
        // first run background jobs:
        self.waiting_processes.retain_mut(|job| match job.try_wait() {
            Ok(None) => true,                  // still running: keep it
            Ok(Some(_status)) => false,        // finished: drop it (print "Done" here if you like)
            Err(e) => { eprintln!("job check failed: {e}"); false }
        });
        for (and_or, foreground) in input.items {
            self.and_or(and_or, foreground)?;
        }
        Ok(())
    }
}