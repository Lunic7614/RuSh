/**
 * Module: execution.rs
 * Author: Isa Abdulrazaq
 * Purpose: Handles the actual execution of shell commands.
 *          Note that this does not only refer to running programs (either from their absolute path or using the $PATH variable),
 *          but also maintaining a pseudo-symbol table (we're only supporting one scope here so there's no nuance to it) of variables,
 *          managing redirects by reading from or creating the appropriate files, as well as running some built-in commands (cd, exit, export)
 *          Makes extensive use of the standard library's Command struct
 */

use std::{collections::{HashMap, HashSet}, env, fs::File, process::*};

use crate::{lexer::WordPart, parser::*};

/**
 * Need some way to distinguish environment variables from standard shell ones and this seemed to be the cleaner solution
 * versus making the symbol table hold a (String, bool) tuple
 */
#[derive(Debug)]
struct Variable {
    value: String,
    env_var: bool // check if the variable should be treated as an environment variable
}

/**
 * Note that unlike the Parser and Lexer structs, the shell is expected to create and maintain one instance of an executor
 * This is because it holds both the symbol table (labeled variables here) and a list of any background processes that have yet to finish executing.
 */
pub struct Executor {
    variables: HashMap<String, Variable>,
    waiting_processes: Vec<Child>,
}

impl Executor {
    /**
     * Contructor. Imports the OS's environment variables and stores them in the symbol table, along with initializing $? (which defaults to 0 one most shells on startup)
     * Arguments:
     *  None.
     * Returns:
     *  An instance of the Executor struct with the OS's environment variables and $? pre-filled in
     * No pre/post-conditons.
     */
    pub fn new() -> Self {
        let mut curr_inst = Executor { variables: HashMap::new(), waiting_processes: Vec::new() };
        // load in environment variables so we can edit them later
        for (var, val) in env::vars_os().map(|(var_os, val_os)| (var_os.to_string_lossy().to_string(), val_os.to_string_lossy().to_string()) ) {
            curr_inst.variables.insert(var, Variable { value: val, env_var: true });
        }
        curr_inst.variables.insert("?".to_owned(), Variable { value: "0".to_owned(), env_var: false }); // want $? to be 0 by default
        curr_inst
    }

    /**
     * ironically does not set the assignments. Instead, this method generates a Set of (variable_name, value) pairs.
     * The assignment is then done by the caller (this is because an assignment before a command actually sets env_vars for that command, but not globally for the shell)
     * This distinction is why collecting the values of the variables was split off into this seperate function.
     * Expands the RHS of the assignment using the shell's symbol table
     * Arguments:
     *  self -> a borrowed reference since we need to use the values in self.variables more than once
     *  assignments - a borrowed reference to a list of assignment statements. These statements already have the LHS and RHS split (see parser.rs)
     *                but we still need to expand out any variables on the RHS
     * Returns:
     *  A HashSet containing the assignment pairs. The reason it is a set is because one assignment overrides the previous and this ensures that behaviour
     * No pre/post-conditions.
     */
    fn assignment_set(&self, assignments: &Vec<Assignment>) -> HashSet<(String, String)> {
        let mut set = HashSet::new(); // why did I do this instead of just a hashmap? don't ask idk
        for assignment in assignments {
            let name = assignment.name.clone();
            let value: String = self.parse_word(assignment.value.clone());
            set.insert((name, value));
        }

        set
    }

    /**
     * Helper method to expand out the content of a Word (which, remember, is a Vec<WordPart>) into a string.
     * Reads into the symbol table to substitue variables where necessary.
     * If no such variable exists, it is substituted with an empty string (mimics real shell behaviour as far my testing shows)
     * Arguments:
     *  self -> borrowed reference since we need to use the values in self.variables more than once
     *  word -> a list of WordParts. Literals are just replaced with the string literal within, while variables are read in from the symbol table
     * Returns:
     *  The expanded out string with any necessary substitutions made.
     * No pre/post-conditions.
     */
    fn parse_word(&self, word: Word) -> String{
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

    /**
     * Helper method to check if a SimpleCommand's first argument (the command name) refers to a built-in command.
     * This is becaue built-ins need to be handled by the shell rather than being external programs spawned with the Command struct.
     * Of course, if the AST node doesn't actually contain any commands, it vacuously returns false.
     * Arguments:
     *  self -> borrowed reference since we need to use the values in self.variables more than once
     *  command -> a SimpleCommand AST node that contains the command which will be identified
     * Returns:
     *  True if command.argv[0] is a built in
     * No pre/post-conditions.
     */
    fn is_builtin_command(&self, command: &SimpleCommand) -> bool {
        if command.argv.len() > 0 {
            let command_name: String = self.parse_word(command.argv[0].clone());
            // would have prefered to do this the right way with an array of constants but Rust was being an ass about it
            // so I guess we'll have to do it the dumb way
            command_name.eq("cd") || command_name.eq("exit") || command_name.eq("export")
        }
        else {false}
    }

    /**
     * Actually runs the built-in. Built-ins need to be handled by the shell rather than being external programs spawned with the Command struct.
     * Currently supported built-ins: cd [changes directory], exit [closes the shell, same as ctrl+d], export [sets variables to be environment variables].
     * Note that there is a caveat: export doesn't fully support the same operations as in other shells like Bash. RuSh only allows you to export pre-existing shell variables.
     * In fact, this method will throw an error if the variable you are attempting to export doesn't exist. This means you cannot do `export abc=xyz`
     * but you can do
     * abc=xyz
     * export abc
     * cd and exit work as expected
     * Arguments:
     *  self -> a mutable borrowed reference. This is because we modify the variable table (export changes the env_var flag).
     *          This method also calls methods that require self to be borrowed, i.e parse_word()
     *  builtin -> The SimpleCommand AST node corresponding to the built-in command. Should represent a command that mimics the equivalent bash execution as faithfully as possible
     * Returns:
     *  None.
     *  Throws an error if you attempt to cd with multiple arguments, export an unknown variable or multiple variables at once, or another internal operation fails.
     * Pre-Conditions:
     *  Assumes that builtin is in fact a built-in command. If it isn't, you get the "Unknown Builtin???" error, which should otherwise never occur
     * Post-Conditions:
     *  cd changes the current working directory
     *  exit closes the shell
     *  export updates the symbol table
     */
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

    /**
     * Constructs a Command struct based of the given SimpleCommand AST node.
     * Passes in the relevant command arguments (which themselves are allowed to be shell variables that get expanded),
     * environment variables from the shell as well as the env variables set by the assignment statements in the AST node itself
     * Note that the redirects are not applied here, but rather in apply_redirects(). This is due to how setting up the pipes works
     * Arguments:
     *  self -> borrowed reference since we need to use the values in self.variables more than once (expanding vars)
     *  command -> a borrowed reference to the command we wish to create a Command object for. Holds the program name,
     *             arguments, environment variable assignments and redirects associated with the command.
     * Returns:
     *  A Command object set with the shell's env vars, the SimpleCommand's env vars, and the appropriate arguments
     *  If no command is given, throw an error
     * Pre-Conditions:
     *  command has an actual command associated with it (argv.len() > 0)
     * Post-Conditions:
     *  None. 
     */
    fn create_command(&self, command: &SimpleCommand) -> Result<Command, &'static str> {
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
            let env_vars = self.assignment_set(&command.assignments);
            for (var, val) in env_vars{
                out_command.env(var, val);
            }
            Ok(out_command)
        }
    }

    /**
     * Changes the stdin and stdout of the given Command struct to match the given redirects.
     * Note that if multiple redirects in a given direction are applied, the relevant files are opened or created for each
     * but only the last actually applies its redirect.
     * Arguments:
     *  self -> borrowed reference since we need to use the values in self.variables more than once (expanding vars)
     *  command -> a mutable reference to a Command struct. Needs to be mutable as we're changing it's associated stdin and stdout
     *  redirects -> a list of redirects to apply to command
     * Returns:
     *  None.
     *  Throws an error if file operations fail.
     * Pre-Conditions:
     *  Ideally, command should have had it's pipe already setup before hand as this will overwrite them (by design)
     * Post-Coniditons:
     *  the Command struct command is referencing has its input and output redirected appropriately
     */
    fn apply_redirects(&self, command: &mut Command, redirects: &Vec<Redirect>) -> Result<(), &'static str> {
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

    /**
     * Easily the most complex method in the module. Runs an entire supplied Pipeline AST node.
     * This means that both singular SimpleCommands and actual Pipelines run through here.
     * branches off if pipeline ends up being one command, as two types of executions can only occur under such a case:
     *  - builtins (they cannot run if they are in the middle of a pipeline)
     *  - shell variable assignment statements (these persist as opposed to the env var assignments when coupled with a command)
     * Otherwise, sets up pipes linking each Command with the next, then once that is done applies the appropriate redirects
     * Arguments:
     *  self -> a mutable borrowed reference. This is because we modify the variable table (export changes the env_var flag).
     *          This method also calls methods that require self to be borrowed, i.e parse_word()
     *  pipeline -> A Pipeline AST node consisting of a list of SimpleCommands to execute
     *  foreground -> whether to run the entire pipeline quietly in the background or in the foreground as normal
     * Returns:
     *  None.
     *  Propogates errors from self.create_commands(), command not found or a child process failing to start
     * Pre-Conditions:
     *  None.
     * Post-Conditions:
     *  all commands in pipeline have been executed
     * Note: RuSh does not currently support process groups so "background" operations are very rudimentary and may not 100% match other shell's behaviour
     */
    fn pipeline(&mut self, pipeline: Pipeline, foreground: bool) -> Result<(), &'static str> {
        // the nice thing is that builtins only run if they're the first thing
        // if they're in the middle of a pipe sequence, they're just ignored (sort of)
        if pipeline.commands.len() == 1 {
            if pipeline.commands[0].argv.len() == 0 {
                // assignment statements only change the variables "symbol table" if they aren't associated with a command or pipeline
                // i.e yes=no | less will NOT assing the value "no"  to the variable $yes
                let assign_set = self.assignment_set(&pipeline.commands[0].assignments);
                for (var_name, value) in assign_set {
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
            else if self.is_builtin_command(&pipeline.commands[0]) {
                return self.run_builtin_command(&pipeline.commands[0]);
            }
        }

        let mut commands: Vec<Option<Command>> = Vec::new();
        // handle the first command first to setup proper pipe chain
        commands.push(Some(self.create_command(&pipeline.commands[0])?));
        // push None for builtins since we still need the indices of commands and pipeline.commands to match
        // so that we can properly pipe later
        for i in 1..pipeline.commands.len() {
            if !self.is_builtin_command(&pipeline.commands[i]) {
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

        // Need to save error status as a variable since we don't want to immediately abort upon encountering one
        // but instead simply make note of it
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
            // will try to get status for them next time a command is executed
            self.waiting_processes.append(&mut curr_children);
        }

        out
    }

    /**
     * Helper method to get the last command's exit code
     * Literally just searches for the value of $?
     * Arguments:
     *  self - borrowed reference since we don't want the function to own it and we want to read in self.variables
     * Returns:
     *  The value of $?
     * Pre-Conditions:
     *  $? has been set
     * Post-Conditions:
     *  None.
     */
    fn exit_code(&self) -> String {
        return self.variables.get("?").unwrap().value.clone();
    }

    /**
     * Runs a sequence of pipelines based on the previous pipelines exit code
     * for pipeline1 && pipeline2, pipeline2 only runs if pipeline1 succeeded (exit code of 0)
     * for pipeline1 || pipeline2, pipeline 2 only runs if pipeline2 failed (non-zero exit code)
     * Note: since RuSh does not currently support process groups, these kinds of operations cannot run in the background
     * Arguments:
     *  self -> a mutable borrowed reference. This is because we call methods that modify the Executor's state (pipeline() which makes changes to the variables)
     *  and_or -> The AST node that is being executed
     *  foreground -> whether the process should run in the foreground or background
     * Returns:
     *  None.
     *  Propogates errors from self.pipeline()
     * Pre-Conditions:
     *  None
     * Post-Conditions:
     *  The pipelines in the AST node are executed based on the above description
     */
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

    /**
     * The front-facing user interface for the executor. Executes an entire Sequence AST node.
     * Also runs any pre-existing background jobs from previous calls
     * Arguments:
     *  self -> needs to be mutable as running the background jobs mutates the waiting_processes Vec
     *          and the command executions mutate the variables HashMap symbol table
     *  input -> The AST representing the entire sequence of commands that will be executed
     * Returns:
     *  None.
     *  Propogates the errors from the various sub functions that walk the AST
     * Pre-Conditions:
     *  None.
     * Post-Conditions:
     *  Completed jobs are removed from the waiting_processes Vec
     *  executes the commands in the AST
     */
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