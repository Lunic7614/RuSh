use std::{collections::HashMap, env, process::*};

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

    fn pipeline(&mut self, pipeline: Pipeline, foreground: bool) -> Result<(), &'static str> {
        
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
            self.pipeline(and_or.first, foreground); // this should auto set $?
            // note that due to the if condition, foreground only matters for ^
            // the loop below will never run if foreground == false
            for (op, pipeline) in and_or.rest {
                // assume that every pipeline call sets $? appropriately
                match op {
                    AndOrOp::And => {
                        if self.exit_code().eq("0") {
                            self.pipeline(pipeline, foreground);
                        }
                    }
                    AndOrOp::Or => {
                        if self.exit_code().ne("0") {
                            self.pipeline(pipeline, foreground);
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