use std::{iter::Peekable, sync::LazyLock, vec::IntoIter};

use crate::lexer::{*};
use regex::*;

/**
 * Grammar:
 * sequence  := and_or ( (';' | '&') and_or )* [';' | '&']
 * and_or    := pipeline ( ('&&' | '||') pipeline )*
 * pipeline  := command ( '|' command )*
 * command   := prefix* [ WORD suffix* ]
 * prefix    := ASSIGNMENT_WORD | redirect
 * suffix    := WORD | redirect
 * redirect  := ('<' | '>' | '>>') WORD
 */


/****************************************************************************************************** 
 *                                       AST NODES                                                    *
 *****************************************************************************************************/

type Word = Vec<WordPart>;            // reuse the lexer's type; unwrap Token::Word in the parser

pub struct Assignment { name: String, value: Word }

static ASSG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("^[A-Za-z_][A-Za-z0-9_]*=").unwrap()
});

// this one needs to be special since technically WORD is the only element in assignment's first set
// but it only holds if there's an equal sign in the word (remember, the entire assginment statement is technically a word)
fn assg_first(curr_tok: &Token) -> bool {
    if let Token::Word(part_vec) = curr_tok{
        // testing in bash reveals that it only checks if the first WordPart has an equal sign
        // if there's a quote or variable before it, it attempts to run the entire thing as a command
        let first = &part_vec[0];
        if let WordPart::Literal(string_with_eq, quotation) = first {
            // since = in quotes is just a literal
            // also need to make sure the component before that is a valid identifier
            return matches!(quotation, Quotation::None) && ASSG_RE.is_match(string_with_eq)
        }
    }
    false
}

pub enum RedirKind { In, Out, Append }
pub struct Redirect { kind: RedirKind, target: Word }

fn redir_first(curr_tok: &Token) -> bool {
    return matches!(curr_tok, Token::RedirIn) || matches!(curr_tok, Token::RedirOut) || matches!(curr_tok, Token::RedirAppend);
}

pub struct SimpleCommand {
    assignments: Vec<Assignment>,
    argv: Vec<Word>,                  // argv[0] is the command name (may be empty if assignments only)
    redirects: Vec<Redirect>,
}

// technically don't need to call assg_first since that's a superset of curr_tok being a Word
fn command_first(curr_tok: &Token) -> bool {
    return matches!(curr_tok, Token::Word(_)) || redir_first(curr_tok);
}

pub struct Pipeline { commands: Vec<SimpleCommand> }          // at least one

fn pipeline_first(curr_tok: &Token) -> bool {
    return command_first(curr_tok);
}

enum AndOrOp { And, Or }
pub struct AndOr { first: Pipeline, rest: Vec<(AndOrOp, Pipeline)> }

fn and_or_first(curr_tok: &Token) -> bool {
    return pipeline_first(curr_tok);
}

pub struct Sequence { pub items: Vec<(AndOr, bool)> }             // bool = run in foreground

struct Parser {
    tokens: Peekable<IntoIter<Token>>
}

impl Parser  {
    fn new(toks: Vec<Token>) -> Self {
        Parser { tokens: toks.into_iter().peekable() }
    }
    
    fn consume(&mut self, expected_token: Token) -> Result<(), &'static str> {
        if self.tokens.next().unwrap() != expected_token {
            return Err("Bad Token!")
        }
        Ok(())
    }

    fn word(&mut self) -> Result<Word, &'static str> {
        if let Some(word) = self.tokens.next() && let Token::Word(content) = word {
            Ok(content)
        }
        else { Err("Unexpected Token") }
    }

    fn assg(&mut self) -> Result<Assignment, &'static str> {
        if let Token::Word(part_vec) = self.tokens.next().unwrap() {
            // variable name will always be before the equal sign in the same wordpart,
            // but the value associated with it will be anything in the same wordpart after the equal
            // concatenated with the rest of the word
            if let WordPart::Literal(ref first_str, _) = part_vec[0] {
                let first_str_split = first_str.split_once("=").unwrap();
                let var_name = first_str_split.0.to_string();
                let mut value_vec: Vec<WordPart> = Vec::new();
                if !first_str_split.1.is_empty() {
                    value_vec.push(WordPart::Literal(first_str_split.1.to_string(), Quotation::None));
                }
                for i in 1..part_vec.len() {
                    value_vec.push(part_vec[i].clone());
                }
                Ok(Assignment { name: var_name, value: value_vec })
            }
            else {
                Err("Impossible! Nobody's ever been able to summon him!")
            }
        }
        else {
            Err("Impossible! Nobody's ever been able to summon him!")
        }
    }

    fn redir(&mut self) -> Result<Redirect, &'static str> {
        match self.tokens.next().unwrap() {
            Token::RedirIn => {
                Ok(Redirect { kind: RedirKind::In, target: self.word()? })
            }
            Token::RedirOut => {
                Ok(Redirect { kind: RedirKind::Out, target: self.word()? })
            }
            Token::RedirAppend => {
                Ok(Redirect { kind: RedirKind::Append, target: self.word()? })
            }
            _ => {
                Err("Impossible! Nobody's ever been able to summon him!")
            }
        }
    }

    fn command(&mut self)  -> Result<SimpleCommand, &'static str> {
        let mut assg: Vec<Assignment> = Vec::new();
        let mut argv: Vec<Word> = Vec::new();
        let mut redirects: Vec<Redirect> = Vec::new();
        /*while let Some(next_tok) = self.tokens.peek() && assg_first(next_tok) {
            assg.push(self.assg()?);
        }
        while let Some(next_tok) = self.tokens.peek() && matches!(next_tok, Token::Word(_)) {
            argv.push(self.word()?);
        }
        while let Some(next_tok) = self.tokens.peek() && redir_first(next_tok) {
            redirects.push(self.redir()?);
        }*/
        // apparently you can have > out COMMAND and it's equivalent to COMMAND > out???
        // confirmed it in bash lol
        while let Some(next_tok) = self.tokens.peek()  {
            if assg_first(next_tok) {
                assg.push(self.assg()?);
            }
            else if redir_first(next_tok) {
                redirects.push(self.redir()?);
            }
            else {
                break;
            }
        }
        // apparently echo hello > file bye puts the string "hello bye" in the file lol
        // so you can have args after a redirect too
        // weird...
        if let Some(next_tok) = self.tokens.peek() && matches!(*next_tok, Token::Word(_)) {
            argv.push(self.word()?);
            while let Some(next_tok) = self.tokens.peek() {
                if matches!(*next_tok, Token::Word(_)) {
                    argv.push(self.word()?);
                }
                else if redir_first(next_tok) {
                    redirects.push(self.redir()?);
                }
                else {
                    break;
                }
            }
        }
        

        return Ok(SimpleCommand { assignments: assg, argv, redirects })
    }

    fn pipeline(&mut self) -> Result<Pipeline, &'static str> {
        let mut commands: Vec<SimpleCommand> = Vec::new();
        if self.tokens.peek().is_none() || !command_first(self.tokens.peek().unwrap()) {
            return Err("Unexpected Token!");
        }
        let first = self.command()?;
        commands.push(first);
        while let Some(next_token) = self.tokens.peek() && *next_token == Token::Pipe {
            self.consume(Token::Pipe)?;
            if self.tokens.peek().is_none() || !command_first(self.tokens.peek().unwrap()) {
                return Err("Unexpected Token!");
            }
            let next = self.command()?;
            commands.push(next);
        }

        return Ok(Pipeline { commands })
    }

    fn and_or(&mut self) -> Result<AndOr,&'static str>  {
        if !pipeline_first(self.tokens.peek().unwrap()) {
            return Err("Unexpected Token!");
        }
        let first = self.pipeline()?;
        let mut rest: Vec<(AndOrOp, Pipeline)> = Vec::new();
        while let Some(next_tok) = self.tokens.peek() {
            match next_tok {
                Token::And => {
                    self.consume(Token::And)?;
                    if self.tokens.peek().is_none() || !pipeline_first(self.tokens.peek().unwrap()) {
                        return Err("Unexpected Token!");
                    }
                    let next_pipeline = self.pipeline()?;
                    rest.push((AndOrOp::And, next_pipeline));
                }
                Token::Or => {
                    self.consume(Token::Or)?;
                    if self.tokens.peek().is_none() || !pipeline_first(self.tokens.peek().unwrap()) {
                        return Err("Unexpected Token!");
                    }
                    let next_pipeline = self.pipeline()?;
                    rest.push((AndOrOp::Or, next_pipeline));
                }
                _ => {
                    break;
                }
            }
        }

        return Ok(AndOr { first, rest })
    }

    fn sequence(&mut self) -> Result<Sequence, &'static str> {
        let mut commands: Vec<(AndOr, bool)> = Vec::new();
        if self.tokens.peek().is_none() {
            return Ok(Sequence { items: Vec::new() }) // blank line is legal
        }
        if !and_or_first(self.tokens.peek().unwrap()) {
            return Err("Unexpected Token!");
        }
        let mut curr_command: AndOr = self.and_or()?;
        let mut curr_command_foreground: bool = true;
        loop {
            let next_tok = self.tokens.peek();
            match next_tok {
                Some(ground_op) => {
                    match ground_op {
                        Token::Semi => {
                            self.consume(Token::Semi)?;
                            curr_command_foreground = true;
                        },
                        Token::Amp => {
                            self.consume(Token::Amp)?;
                            curr_command_foreground = false;
                        }
                        _ => {
                            return Err("Unexpected Token!");
                        }
                    }
                    if let Some(and_or_tok) = self.tokens.peek() && and_or_first(and_or_tok)  {
                        commands.push((curr_command, curr_command_foreground));
                        if self.tokens.peek().is_none() || !and_or_first(self.tokens.peek().unwrap()) {
                            return Err("Unexpected Token!");
                        }
                        curr_command = self.and_or()?;
                        curr_command_foreground = true;
                    }
                },
                None => {
                    // done reading in input
                    commands.push((curr_command, curr_command_foreground));
                    break;
                },
            }
        }

        Ok(Sequence { items: commands })
    }
}

pub fn parse(tokens: Vec<Token>) -> Result<Sequence, &'static str>{
    let mut parser: Parser = Parser::new(tokens);
    return parser.sequence();
}