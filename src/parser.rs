/**
 * Module: parser.rs
 * Author: Isa Abdulrazaq
 * Purpose: A simple recursive descent parser for the subset of shell features RuSh currently supports.
 *          These features include command (program) invocations, redirects (but no stderr redirects yet),
 *          Pipes, variables (assignment and usage), boolean operator based execution (&& and ||),
 *          and running jobs in the background.
 *          See execution.rs for more details on the actual execution of these features
 *          The associated grammar is presented below
 *          This module generates an Abstract Syntax Tree based off the grammar.
 * Side note: All the fields here are public by design. It's more idiomatic in Rust for structs to have public fields
 * rather than getters. Also, they are specifically crate public, which means they are only accessible by code in this "crate"
 * Behaves similarly to Java's package-level access specifier. For the purposes of this project, it's no different than just leaving them public
 * But if this were to be imported as a library by another project (for example), the pub (crate) fields would not be accessible to that project.
 * 
 * A note to those unfamiliar with parser design: First set refers to the set of legal tokens that can be the first token when expanding out a grammar rule.
 * i.e the grammar rule
 * A := aAb | empty_string
 * will have its first set be {a, empty_string} as those are the two legal first characters.
 */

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

pub (crate) type Word = Vec<WordPart>;            // reuse the lexer's type; unwrap Token::Word in the parser

/**
 * Handles a singular assignment statement of the form name=value
 * Note that value is a word here as you can assign quoted strings or literals followed by variables as part of the value
 * i.e abc="x y z"$other_var
 */
#[derive(Debug, PartialEq)]
pub (crate) struct Assignment { pub (crate) name: String, pub (crate) value: Word }

// Regular expression used to determine if a string is an assignment statement
// essentially is asking for a valid identifier followed by an equal sign. What's after the equal sign is irrelevant
static ASSG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("^[A-Za-z_][A-Za-z0-9_]*=").unwrap()
});

/**
 * Determines if a token is in ASSIGNMENT_WORD's First set
 * this one needs to be special since technically WORD is the only element in assignment's first set
 * but it only holds if there's an equal sign in the word (remember, the entire assginment statement is technically a word)
 * Arguments:
 *  curr_tok -> a borrowed reference to the next token on the token stream
 * Returns:
 *  true if the token is in ASSIGNMENT_WORD's First set (and thus the parser should enter the assignment rule's parse function)
 */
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

/**
 * Relatively self explanatory. Used by the Redirect struct to mark which direction the redirct is going in
 */
#[derive(Debug, PartialEq)]
pub (crate) enum RedirKind { In, Out, Append }

/**
 * The AST node for a redirect. Points to where the redirect (either on stdin or stdout)
 * should point to. Target is a word as the target of the redirect can be declared with a variable, quoted string, or combination of those two and literals.
 */
#[derive(Debug, PartialEq)]
pub (crate) struct Redirect { pub (crate) kind: RedirKind, pub (crate) target: Word }

/**
 * Helper method that determines if a token is in Redirect's first set
 * Arguments:
 *  curr_tok -> a borrowed reference to the next token on the token stream
 * Returns:
 *  True if curr_tok in Redirect's First set.
 */
fn redir_first(curr_tok: &Token) -> bool {
    return matches!(curr_tok, Token::RedirIn) || matches!(curr_tok, Token::RedirOut) || matches!(curr_tok, Token::RedirAppend);
}

/**
 * The AST node for a singular command (no pipes, logical operations or foreground/background rules).
 * A command can have multiple assignments, hence the Vec<Assignment>
 * It can also have multiple redirects, hence the Vec for that too.
 * Argv is simply the command name (if any) and it's arguments.
 */
#[derive(Debug, PartialEq)]
pub (crate) struct SimpleCommand {
    pub (crate) assignments: Vec<Assignment>,
    pub (crate) argv: Vec<Word>,                  // argv[0] is the command name (may be empty if assignments only)
    pub (crate) redirects: Vec<Redirect>,
}

/**
 * Helper method that determines if a token is in commmand's (SimpleCommand) First set.
 * technically don't need to call assg_first since that's a superset of curr_tok being a Word
 * Arguments:
 *  curr_tok -> a borrowed reference to the next token on the token stream
 * Returns:
 *  True if curr_tok in command's First set.
 */
fn command_first(curr_tok: &Token) -> bool {
    return matches!(curr_tok, Token::Word(_)) || redir_first(curr_tok);
}

/**
 * The AST node for a pipeline. A pipeline is really just a sequence of commands, with the input of one being 
 * the output of the previous. That part is handled by the executor, so all we need here is a Vec of SimpleCommands
 */
#[derive(Debug, PartialEq)]
pub (crate) struct Pipeline { pub (crate) commands: Vec<SimpleCommand> }          // at least one

/**
 * Helper method that determines if a token is in Pipeline's first set
 * Arguments:
 *  curr_tok -> a borrowed reference to the next token on the token stream
 * Returns:
 *  True if curr_tok in Pipeline's First set.
 */
fn pipeline_first(curr_tok: &Token) -> bool {
    return command_first(curr_tok);
}

/**
 * Why not reuse the Tokens? Because that has a wider scope
 * here we only care about which of the two logical operators is associated with a pipeline
 * so that the executor knows whether to run it based on the previous pipeline's exit code
 */
#[derive(Debug, PartialEq)]
pub (crate) enum AndOrOp { And, Or }

/**
 * The AST node for the and_or rule, which is what supports boolean operation based command execution.
 * i.e cmd1 && cmd2 only runs cmd2 if cmd1 returns 0 (exits successfuly)
 * || does the opposite.
 * Note that since we can have a legal input for the parser just be cmd1, the rest of the commands and their ops
 * are in a seperate vector as Op,Pipeline tuples but the first must be on its own as it cannot be null.
 */
#[derive(Debug, PartialEq)]
pub (crate) struct AndOr { pub (crate) first: Pipeline, pub (crate) rest: Vec<(AndOrOp, Pipeline)> }

/**
 * Helper method that determines if a token is in AndOr's first set
 * Arguments:
 *  curr_tok -> a borrowed reference to the next token on the token stream
 * Returns:
 *  True if curr_tok in AndOr's First set.
 */
fn and_or_first(curr_tok: &Token) -> bool {
    return pipeline_first(curr_tok);
}

/**
 * A Sequence is just a collection of AndOr's along with an indicator as to whether to run them in the foreground or not
 */
#[derive(Debug, PartialEq)]
pub (crate) struct Sequence { pub (crate) items: Vec<(AndOr, bool)> }             // bool = run in foreground

/**
 * Very similar to the design philosophy behind lexer.rs's Lexer struct,
 * we have a Peekable iterator over a sequence of tokens.
 * Thus this parser is LL(1) - one token lookahead.
 * The user does not utilize the parser struct itself and instead simply calls the module's parse() function.
 */
struct Parser {
    tokens: Peekable<IntoIter<Token>>
}

impl Parser  {
    /**
     * Constructor, unlike Lexer, takes ownership over the Vec<Token> (thus it cannot be re-accessed by the caller).
     * Arguments:
     *  toks - a Vector of tokens which will be parsed and turned into a corresponding AST
     * Returns:
     *  A new instance of the Parser struct
     * No pre/post-conditions
     */
    fn new(toks: Vec<Token>) -> Self {
        Parser { tokens: toks.into_iter().peekable() }
    }
    
    /**
     * Simple helper method to consume the next token in the sequence
     * Throws an error if it does not match the expected token type
     * Arguments:
     *  self -> mutable as we are modifying the Peekable<> iterator by consuming tokens
     *  expected_token - The type of token that should be seen after calling tokens.next()
     * Returns:
     *  Nothing if the tokens match
     *  An Error if they do not
     */
    fn consume(&mut self, expected_token: Token) -> Result<(), &'static str> {
        if self.tokens.next().unwrap() != expected_token {
            return Err("Bad Token!")
        }
        Ok(())
    }

    /**
     * Parse rule for a single word. This is effectively a terminal in our grammar, but we also want to save Words
     * as part of the fields of the AST nodes, hence we need a seperate rule for it in order to extract the token and
     * construct a new Word object (see the type alias above) so that it may persist after the parser has been destroyed
     * Arguments:
     *  self -> mutable as we are modifying the Peekable<> iterator by consuming tokens
     * Returns:
     *  The next Word in the input stream, if it is one
     *  An Error if itsn't a Word
     */
    fn word(&mut self) -> Result<Word, &'static str> {
        if let Some(word) = self.tokens.next() && let Token::Word(content) = word {
            Ok(content)
        }
        else { Err("Unexpected Token") }
    }

    /**
     * Parse rule for assignment statements.
     * Deconstructs the first WordPart (the one containing the equal sign) into a portion before and after the =
     * The portion before has already been confirmed as a valid identifier by assg_first(), so we save it as the Assignment's name field
     * Then we have to collect the rest of the content after the = (which may be spread over multiple WordParts)
     * Arguments:
     *  self -> mutable as we are modifying the Peekable<> iterator by consuming tokens
     * Returns:
     *  An assignment statement such that its name is the content of the Word read in from the token stream before the =
     *  and its value is everything in that word after the =
     *  Should theoretically never throw an error (hence the comedic error messages), but just in-case it is called
     *  with nothing left on the input stream, it'll throw an error.
     * Pre-Conditions:
     *  The next Token is in assg_first()
     *  Input stream has been initialized to an array of Tokens
     * Post-Conditions:
     *  The terminals for this rule are removed from the input stream.
     */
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

    /**
     * Parse rule for Redirect statements
     * Identifies the redirect type and then consumes the next word after it to find the target
     * Arguments:
     *  self -> mutable as we are modifying the Peekable<> iterator by consuming tokens
     * Returns:
     *  A redirect statement such that it matches the redirect type at the head of the input stream, with the next token after being the target
     *  Should theoretically never throw an error (hence the comedic error messages), but just in-case it is called
     *  with nothing left on the input stream, it'll throw an error.
     * Pre-Conditions:
     *  The next Token is in redir_first()
     *  Input stream has been initialized to an array of Tokens
     * Post-Conditions:
     *  The terminals for this rule are removed from the input stream.
     */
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

    /**
     * Parser rule for commands. Note that this method also encompasses the prefix and suffix rules.
     * All three grammar rules are rolled into one method since the prefixes and suffixes are really only used to allow for proper
     * shell-like positioning of assignments and redirects (i.e > out COMMAND is legal)
     * Arguments:
     *  self -> mutable as we are modifying the Peekable<> iterator by consuming tokens
     * Returns:
     *  A SimpleCommand statement such that it contains all the legal assignments, command args and redirects in the given input before
     *  we read in a Token that corresponds to a different rule
     *  Throws an Error if it encounters a token that does not match the associated grammar.
     * Pre-Conditions:
     *  The next Token is in command_first()
     *  Input stream has been initialized to an array of Tokens
     * Post-Conditions:
     *  The terminals for this rule are removed from the input stream.
     */
    fn command(&mut self)  -> Result<SimpleCommand, &'static str> {
        let mut assg: Vec<Assignment> = Vec::new();
        let mut argv: Vec<Word> = Vec::new();
        let mut redirects: Vec<Redirect> = Vec::new();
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

    /**
     * Parser rule for pipelines. Essentially just loops over SimpleCommands every time it sees a pipe
     * and stops when it sees a non-pipe.
     * Arguments:
     *  self -> mutable as we are modifying the Peekable<> iterator by consuming tokens
     * Returns:
     *  A Pipeline statement that contains every command up until the next non-pipe token (so &,;, &&, ||)
     *  Throws an Error if it encounters a token that does not match the associated grammar.
     * Pre-Conditions:
     *  The next Token is in pipeline_first()
     *  Input stream has been initialized to an array of Tokens
     * Post-Conditions:
     *  The terminals for this rule are removed from the input stream.
     */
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

    /**
     * Parser rule for AndOr statements
     * Parses the first Pipeline, then matches until it sees a token that isn't && or ||.
     * Note that that isn't an error case, it simply indicates that we are done parsing an AndOr
     * Arguments:
     *  self -> mutable as we are modifying the Peekable<> iterator by consuming tokens
     * Returns:
     *  An AndOr statement such that it contains all the pipelines before a non-AndOrOp, along with their associated operator
     *  so that the executor knows how to execute the pipelines.
     *  Throws an Error if it encounters a token that does not match the associated grammar.
     * Pre-Conditions:
     *  The next Token is in and_or_first()
     *  Input stream has been initialized to an array of Tokens
     * Post-Conditions:
     *  The terminals for this rule are removed from the input stream.
     */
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

    /**
     * Parser rule for a Sequence.
     * A sequence is really just AndOrs followed by whether they run in the background/foreground
     * Arguments:
     *  self -> mutable as we are modifying the Peekable<> iterator by consuming tokens
     * Returns:
     *  A Sequence statement such that it contains all the AndOrs along with their foreground status.
     *  Note that if we only have one AndOr, no supplied status is also perfectly legal
     *  Throws an Error if it encounters a token that does not match the associated grammar.
     * Pre-Conditions:
     *  The next Token is in sequence_first()
     *  Input stream has been initialized to an array of Tokens
     * Post-Conditions:
     *  The terminals for this rule are removed from the input stream.
     */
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
        let mut prev_was_ground_op: bool = false; // stupid way to fix a bug but it's to catch cases where ;; is in the token stream, which is illegal (note that && is fine since it turns into Token::And)
        loop {
            let next_tok = self.tokens.peek();
            match next_tok {
                Some(ground_op) => {
                    match ground_op {
                        Token::Semi => {
                            if prev_was_ground_op {
                                return Err("Unexpected Token!");
                            }
                            self.consume(Token::Semi)?;
                            curr_command_foreground = true;
                            prev_was_ground_op = true;
                        },
                        Token::Amp => {
                            if prev_was_ground_op {
                                return Err("Unexpected Token!");
                            }
                            self.consume(Token::Amp)?;
                            curr_command_foreground = false;
                            prev_was_ground_op = true;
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
                        prev_was_ground_op = false;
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

/**
 * Front facing interface for the parser.
 * Simply supply a vector of tokens and recieve its corresponding AST
 * Propogates errors from the Parser struct's methods
 * Arguments:
 *  tokens - a Vector of Tokens [so sequence of tokens] we wish to parse
 * Returns:
 *  The parsed AST corresponding to tokens
 *  Or an Error if it does not match the grammar
 * No pre/post-conditions.
 */
pub fn parse(tokens: Vec<Token>) -> Result<Sequence, &'static str>{
    let mut parser: Parser = Parser::new(tokens);
    return parser.sequence();
}



/******************************************************************************
 * AI GENRATED TEST SUITE BELOW:
 ******************************************************************************/
 #[cfg(test)]
mod tests {
    use super::*;

    // In your sequence(), the bool in Sequence::items is `true` = FOREGROUND, but the
    // comment on the AST type says "bool = run in background". Decide which you want.
    // If you flip the meaning, just swap these two constants.
    const FG: bool = true;
    const BG: bool = false;

    // ------------------------------------------------------------------
    // Helpers
    // ------------------------------------------------------------------

    fn lit(s: &str) -> WordPart {
        WordPart::Literal(s.to_string(), Quotation::None)
    }
    fn dq(s: &str) -> WordPart {
        WordPart::Literal(s.to_string(), Quotation::Double)
    }
    fn var(s: &str) -> WordPart {
        WordPart::Var(s.to_string(), Quotation::None)
    }
    fn dvar(s: &str) -> WordPart {
        WordPart::Var(s.to_string(), Quotation::Double)
    }
    /// a word that is a single unquoted literal
    fn w(s: &str) -> Word {
        vec![lit(s)]
    }

    /// a plain command: no assignments, no redirects
    fn cmd(args: &[&str]) -> SimpleCommand {
        SimpleCommand {
            assignments: Vec::new(),
            argv: args.iter().map(|a| w(a)).collect(),
            redirects: Vec::new(),
        }
    }
    fn assign(name: &str, value: Word) -> Assignment {
        Assignment { name: name.to_string(), value }
    }
    fn redir(kind: RedirKind, target: &str) -> Redirect {
        Redirect { kind, target: w(target) }
    }
    fn pl(cmds: Vec<SimpleCommand>) -> Pipeline {
        Pipeline { commands: cmds }
    }
    /// an and_or consisting of exactly one single-command pipeline
    fn single(c: SimpleCommand) -> AndOr {
        AndOr { first: pl(vec![c]), rest: Vec::new() }
    }
    /// one entry of Sequence::items
    fn item(c: SimpleCommand, fg: bool) -> (AndOr, bool) {
        (single(c), fg)
    }

    fn parse_str(input: &str) -> Result<Sequence, &'static str> {
        parse(lex(input.to_string()).expect("lexing should have succeeded"))
    }
    fn ok(input: &str) -> Sequence {
        parse_str(input).expect("parsing should have succeeded")
    }
    fn fails(input: &str) -> bool {
        parse_str(input).is_err()
    }
    /// parse input that should be exactly one simple command and return it
    fn only_command(input: &str) -> SimpleCommand {
        let mut sequence = ok(input);
        assert_eq!(sequence.items.len(), 1, "expected exactly one sequence item");
        let (and_or, _) = sequence.items.remove(0);
        assert!(and_or.rest.is_empty(), "expected no && or ||");
        let mut pipeline = and_or.first;
        assert_eq!(pipeline.commands.len(), 1, "expected a single-command pipeline");
        pipeline.commands.remove(0)
    }

    // ------------------------------------------------------------------
    // Blank input
    // ------------------------------------------------------------------

    #[test]
    fn blank_empty_input_is_an_empty_sequence() {
        assert!(ok("").items.is_empty());
    }

    #[test]
    fn blank_whitespace_only_is_an_empty_sequence() {
        assert!(ok("   \t ").items.is_empty());
    }

    // ------------------------------------------------------------------
    // Simple commands
    // ------------------------------------------------------------------

    #[test]
    fn simple_single_word() {
        assert_eq!(ok("ls").items, vec![item(cmd(&["ls"]), FG)]);
    }

    #[test]
    fn simple_command_with_arguments() {
        assert_eq!(
            only_command("echo hello world"),
            cmd(&["echo", "hello", "world"])
        );
    }

    #[test]
    fn simple_arguments_keep_their_word_parts() {
        let expected = SimpleCommand {
            argv: vec![w("echo"), vec![dq("hi "), dvar("X")]],
            ..cmd(&[])
        };
        assert_eq!(only_command("echo \"hi $X\""), expected);
    }

    // ------------------------------------------------------------------
    // Assignments
    // ------------------------------------------------------------------

    #[test]
    fn assign_bare_assignment_has_no_argv() {
        let expected = SimpleCommand {
            assignments: vec![assign("FOO", w("bar"))],
            ..cmd(&[])
        };
        assert_eq!(only_command("FOO=bar"), expected);
    }

    #[test]
    fn assign_before_a_command() {
        let expected = SimpleCommand {
            assignments: vec![assign("FOO", w("bar"))],
            ..cmd(&["cmd", "arg"])
        };
        assert_eq!(only_command("FOO=bar cmd arg"), expected);
    }

    #[test]
    fn assign_several_before_a_command() {
        let expected = SimpleCommand {
            assignments: vec![assign("A", w("1")), assign("B", w("2"))],
            ..cmd(&["cmd"])
        };
        assert_eq!(only_command("A=1 B=2 cmd"), expected);
    }

    #[test]
    fn assign_variable_value() {
        // value is just [Var(X)], with no empty literal in front of it
        let expected = SimpleCommand {
            assignments: vec![assign("FOO", vec![var("X")])],
            ..cmd(&[])
        };
        assert_eq!(only_command("FOO=$X"), expected);
    }

    #[test]
    fn assign_quoted_value() {
        let expected = SimpleCommand {
            assignments: vec![assign("FOO", vec![dq("a b")])],
            ..cmd(&[])
        };
        assert_eq!(only_command("FOO=\"a b\""), expected);
    }

    #[test]
    fn assign_empty_value_has_no_parts() {
        let expected = SimpleCommand {
            assignments: vec![assign("FOO", Vec::new())],
            ..cmd(&[])
        };
        assert_eq!(only_command("FOO="), expected);
    }

    #[test]
    fn assign_value_may_contain_equals_signs() {
        let expected = SimpleCommand {
            assignments: vec![assign("FOO", w("a=b"))],
            ..cmd(&[])
        };
        assert_eq!(only_command("FOO=a=b"), expected);
    }

    #[test]
    fn assign_looking_word_after_command_name_is_an_argument() {
        assert_eq!(
            only_command("echo foo=bar"),
            cmd(&["echo", "foo=bar"])
        );
    }

    #[test]
    fn assign_name_starting_with_a_digit_is_not_an_assignment() {
        assert_eq!(only_command("1x=bar"), cmd(&["1x=bar"]));
    }

    #[test]
    fn assign_name_with_invalid_characters_is_not_an_assignment() {
        assert_eq!(only_command("--color=auto"), cmd(&["--color=auto"]));
        assert_eq!(only_command("a-b=c"), cmd(&["a-b=c"]));
    }

    #[test]
    fn assign_quoted_name_is_not_an_assignment() {
        let expected = SimpleCommand {
            argv: vec![vec![dq("FOO"), lit("=bar")]],
            ..cmd(&[])
        };
        assert_eq!(only_command("\"FOO\"=bar"), expected);
    }

    // ------------------------------------------------------------------
    // Redirects
    // ------------------------------------------------------------------

    #[test]
    fn redirect_out() {
        let expected = SimpleCommand {
            redirects: vec![redir(RedirKind::Out, "out.txt")],
            ..cmd(&["echo", "hi"])
        };
        assert_eq!(only_command("echo hi > out.txt"), expected);
    }

    #[test]
    fn redirect_in() {
        let expected = SimpleCommand {
            redirects: vec![redir(RedirKind::In, "in.txt")],
            ..cmd(&["sort"])
        };
        assert_eq!(only_command("sort < in.txt"), expected);
    }

    #[test]
    fn redirect_append() {
        let expected = SimpleCommand {
            redirects: vec![redir(RedirKind::Append, "log")],
            ..cmd(&["echo", "hi"])
        };
        assert_eq!(only_command("echo hi >> log"), expected);
    }

    #[test]
    fn redirect_several_keep_their_order() {
        let expected = SimpleCommand {
            redirects: vec![
                redir(RedirKind::In, "in"),
                redir(RedirKind::Out, "out"),
            ],
            ..cmd(&["sort"])
        };
        assert_eq!(only_command("sort < in > out"), expected);
    }

    #[test]
    fn redirect_target_is_a_full_word() {
        let expected = SimpleCommand {
            redirects: vec![Redirect { kind: RedirKind::Out, target: vec![var("F")] }],
            ..cmd(&["echo"])
        };
        assert_eq!(only_command("echo > $F"), expected);
    }

    #[test]
    fn redirect_before_the_command_name() {
        // valid in real shells: `> out echo hi`
        let expected = SimpleCommand {
            redirects: vec![redir(RedirKind::Out, "out")],
            ..cmd(&["echo", "hi"])
        };
        assert_eq!(only_command("> out echo hi"), expected);
    }

    #[test]
    fn redirect_between_arguments() {
        // valid in real shells: `echo hi > out more` is `echo hi more > out`
        let expected = SimpleCommand {
            redirects: vec![redir(RedirKind::Out, "out")],
            ..cmd(&["echo", "hi", "more"])
        };
        assert_eq!(only_command("echo hi > out more"), expected);
    }

    #[test]
    fn redirect_missing_target_is_an_error() {
        assert!(fails("ls >"));
        assert!(fails("ls > | wc"));
        assert!(fails("sort <"));
    }

    // ------------------------------------------------------------------
    // Pipelines
    // ------------------------------------------------------------------

    #[test]
    fn pipe_two_stages() {
        let expected = AndOr {
            first: pl(vec![cmd(&["ls"]), cmd(&["wc"])]),
            rest: Vec::new(),
        };
        assert_eq!(ok("ls | wc").items, vec![(expected, FG)]);
    }

    #[test]
    fn pipe_three_stages_with_arguments() {
        let expected = AndOr {
            first: pl(vec![cmd(&["cat", "f"]), cmd(&["grep", "x"]), cmd(&["wc", "-l"])]),
            rest: Vec::new(),
        };
        assert_eq!(ok("cat f | grep x | wc -l").items, vec![(expected, FG)]);
    }

    #[test]
    fn pipe_stage_may_have_its_own_redirect() {
        let second = SimpleCommand {
            redirects: vec![redir(RedirKind::Out, "out")],
            ..cmd(&["grep", "x"])
        };
        let expected = AndOr {
            first: pl(vec![cmd(&["cat", "f"]), second]),
            rest: Vec::new(),
        };
        assert_eq!(ok("cat f | grep x > out").items, vec![(expected, FG)]);
    }

    #[test]
    fn pipe_trailing_pipe_is_an_error() {
        // this is really "incomplete" (needs more input), but it must not panic
        assert!(fails("ls |"));
    }

    #[test]
    fn pipe_leading_pipe_is_an_error() {
        assert!(fails("| ls"));
    }

    #[test]
    fn pipe_two_pipes_in_a_row_is_an_error() {
        assert!(fails("ls | | wc"));
    }

    // ------------------------------------------------------------------
    // && and ||
    // ------------------------------------------------------------------

    #[test]
    fn andor_and() {
        let expected = AndOr {
            first: pl(vec![cmd(&["a"])]),
            rest: vec![(AndOrOp::And, pl(vec![cmd(&["b"])]))],
        };
        assert_eq!(ok("a && b").items, vec![(expected, FG)]);
    }

    #[test]
    fn andor_or() {
        let expected = AndOr {
            first: pl(vec![cmd(&["a"])]),
            rest: vec![(AndOrOp::Or, pl(vec![cmd(&["b"])]))],
        };
        assert_eq!(ok("a || b").items, vec![(expected, FG)]);
    }

    #[test]
    fn andor_chain_keeps_left_to_right_order() {
        let expected = AndOr {
            first: pl(vec![cmd(&["a"])]),
            rest: vec![
                (AndOrOp::And, pl(vec![cmd(&["b"])])),
                (AndOrOp::Or, pl(vec![cmd(&["c"])])),
            ],
        };
        assert_eq!(ok("a && b || c").items, vec![(expected, FG)]);
    }

    #[test]
    fn andor_pipes_bind_tighter() {
        let expected = AndOr {
            first: pl(vec![cmd(&["a"]), cmd(&["b"])]),
            rest: vec![(AndOrOp::And, pl(vec![cmd(&["c"])]))],
        };
        assert_eq!(ok("a | b && c").items, vec![(expected, FG)]);
    }

    #[test]
    fn andor_trailing_operator_is_an_error() {
        // really "incomplete", but it must not panic
        assert!(fails("a &&"));
        assert!(fails("a ||"));
    }

    #[test]
    fn andor_leading_operator_is_an_error() {
        assert!(fails("&& a"));
        assert!(fails("|| a"));
    }

    #[test]
    fn andor_two_operators_in_a_row_is_an_error() {
        assert!(fails("a && && b"));
        assert!(fails("a && || b"));
    }

    // ------------------------------------------------------------------
    // Sequences: ; and &
    // ------------------------------------------------------------------

    #[test]
    fn seq_semicolon() {
        assert_eq!(
            ok("a ; b").items,
            vec![item(cmd(&["a"]), FG), item(cmd(&["b"]), FG)]
        );
    }

    #[test]
    fn seq_semicolon_without_spaces() {
        assert_eq!(
            ok("a;b").items,
            vec![item(cmd(&["a"]), FG), item(cmd(&["b"]), FG)]
        );
    }

    #[test]
    fn seq_trailing_semicolon_is_allowed() {
        assert_eq!(ok("a ;").items, vec![item(cmd(&["a"]), FG)]);
    }

    #[test]
    fn seq_background() {
        assert_eq!(
            ok("sleep 5 &").items,
            vec![item(cmd(&["sleep", "5"]), BG)]
        );
    }

    #[test]
    fn seq_background_applies_only_to_the_command_before_it() {
        assert_eq!(
            ok("a ; b & c").items,
            vec![
                item(cmd(&["a"]), FG),
                item(cmd(&["b"]), BG),
                item(cmd(&["c"]), FG),
            ]
        );
    }

    #[test]
    fn seq_background_then_another_command() {
        assert_eq!(
            ok("a & b").items,
            vec![item(cmd(&["a"]), BG), item(cmd(&["b"]), FG)]
        );
    }

    #[test]
    fn seq_andor_inside_a_sequence() {
        let first = AndOr {
            first: pl(vec![cmd(&["a"])]),
            rest: vec![(AndOrOp::And, pl(vec![cmd(&["b"])]))],
        };
        assert_eq!(
            ok("a && b ; c").items,
            vec![(first, FG), item(cmd(&["c"]), FG)]
        );
    }

    #[test]
    fn seq_leading_separator_is_an_error() {
        assert!(fails("; a"));
        assert!(fails("& a"));
        assert!(fails(";"));
    }

    #[test]
    fn seq_double_separator_is_an_error() {
        assert!(fails("a ;; b"));
    }

    // ------------------------------------------------------------------
    // Full lines
    // ------------------------------------------------------------------

    #[test]
    fn full_realistic_line() {
        let echo = SimpleCommand {
            assignments: vec![assign("FOO", w("1"))],
            argv: vec![w("echo"), vec![dq("hi "), dvar("X")]],
            redirects: Vec::new(),
        };
        let wc = SimpleCommand {
            redirects: vec![redir(RedirKind::Out, "out.txt")],
            ..cmd(&["wc", "-l"])
        };
        let first = AndOr {
            first: pl(vec![echo, wc]),
            rest: vec![(AndOrOp::And, pl(vec![cmd(&["ls"])]))],
        };
        assert_eq!(
            ok("FOO=1 echo \"hi $X\" | wc -l > out.txt && ls ; sleep 5 &").items,
            vec![(first, FG), item(cmd(&["sleep", "5"]), BG)]
        );
    }

    // ------------------------------------------------------------------
    // Building tokens by hand (parser tested without the lexer)
    // ------------------------------------------------------------------

    #[test]
    fn tokens_built_by_hand() {
        let tokens = vec![
            Token::Word(vec![lit("ls")]),
            Token::Pipe,
            Token::Word(vec![lit("wc")]),
        ];
        let expected = AndOr {
            first: pl(vec![cmd(&["ls"]), cmd(&["wc"])]),
            rest: Vec::new(),
        };
        assert_eq!(parse(tokens).unwrap().items, vec![(expected, FG)]);
    }
}