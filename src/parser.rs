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

pub(crate) 

type Word = Vec<WordPart>;            // reuse the lexer's type; unwrap Token::Word in the parser

#[derive(Debug, PartialEq)]
pub struct Assignment { pub name: String, pub value: Word }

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

#[derive(Debug, PartialEq)]
pub enum RedirKind { In, Out, Append }

#[derive(Debug, PartialEq)]
pub struct Redirect { pub kind: RedirKind, pub target: Word }

fn redir_first(curr_tok: &Token) -> bool {
    return matches!(curr_tok, Token::RedirIn) || matches!(curr_tok, Token::RedirOut) || matches!(curr_tok, Token::RedirAppend);
}

#[derive(Debug, PartialEq)]
pub struct SimpleCommand {
    pub assignments: Vec<Assignment>,
    pub argv: Vec<Word>,                  // argv[0] is the command name (may be empty if assignments only)
    pub redirects: Vec<Redirect>,
}

// technically don't need to call assg_first since that's a superset of curr_tok being a Word
fn command_first(curr_tok: &Token) -> bool {
    return matches!(curr_tok, Token::Word(_)) || redir_first(curr_tok);
}

#[derive(Debug, PartialEq)]
pub struct Pipeline { pub commands: Vec<SimpleCommand> }          // at least one

fn pipeline_first(curr_tok: &Token) -> bool {
    return command_first(curr_tok);
}

#[derive(Debug, PartialEq)]
pub enum AndOrOp { And, Or }

#[derive(Debug, PartialEq)]
pub struct AndOr { pub first: Pipeline, pub rest: Vec<(AndOrOp, Pipeline)> }

fn and_or_first(curr_tok: &Token) -> bool {
    return pipeline_first(curr_tok);
}

#[derive(Debug, PartialEq)]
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