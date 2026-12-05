use std::{iter::Peekable, str::Chars};

#[derive(Debug, PartialEq, Clone)]
pub enum Quotation{
    None, Single, Double
}
#[derive(Debug, PartialEq, Clone)]
pub enum WordPart {
    Literal(String, Quotation),
    Var(String, Quotation),   
}
#[derive(Debug, PartialEq)]
pub enum Token {
    Word(Vec<WordPart>),
    Pipe, Semi, And, Or, Amp,
    RedirIn, RedirOut, RedirAppend,
}

struct Lexer<'a> {
    input: Peekable<Chars<'a>>
}

impl<'a> Lexer<'a> {
    fn new(user_input: &'a String) -> Self{
        Lexer {input: user_input.chars().peekable()}
    }

    fn read_pipe_or(&mut self) -> Token{
        self.input.next(); // consume the |
        let next = self.input.peek();
        if next.is_some() {
            match next.unwrap() {
                '|' => {
                    self.input.next(); // consume the second |
                    Token::Or
                }
                _ => {
                    Token::Pipe
                }
            }
        }
        else {
            Token::Pipe
        }
    }

    fn read_amp_and(&mut self) -> Token{
        self.input.next(); // consume the &
        let next = self.input.peek();
        if next.is_some() {
            match next.unwrap() {
                '&' => {
                    self.input.next(); // consume the second &
                    Token::And
                }
                _ => {
                    Token::Amp
                }
            }
        }
        else {
            Token::Amp
        }
    }

    fn read_outredirect(&mut self) -> Token{
        self.input.next(); // consume the >
        let next = self.input.peek();
        if next.is_some() {
            match next.unwrap() {
                '>' => {
                    self.input.next(); // consume the second >
                    Token::RedirAppend
                }
                _ => {
                    Token::RedirOut
                }
            }
        }
        else {
            Token::RedirOut
        }
    }

    fn read_word(&mut self) -> Result<Token, &'static str> {
        const NONWORDS: &str = "|<>&;";
        let first = self.input.peek().unwrap(); // safe to unwrap since caller verified it exists
        match first {
            /*'\'' => {
                let single_quote = self.read_single_quote()?;
                let mut temp_vec = Vec::new();
                temp_vec.push(single_quote);
                Ok(Token::Word(temp_vec))
            }
            '"' => {
                let double_quote = self.read_double_quote()?;
                Ok(Token::Word(double_quote))
            }*/
            _ => {
                // loose word, so terminates at space or beginning of possible new token
                let mut parts: Vec<WordPart> = Vec::new();
                if *first =='$' {
                    parts.push(self.read_var(Quotation::None));
                    
                }
                let mut current_part: String = String::new();
                while self.input.peek().is_some() && !(NONWORDS.contains(*self.input.peek().unwrap()) || self.input.peek().unwrap().is_ascii_whitespace()) {
                    match self.input.peek().unwrap() {
                        '$' => {
                            if !current_part.is_empty() {
                                // save the pre-exisitng read-in word then attempt to read in the variable
                                parts.push(WordPart::Literal(current_part.clone(), Quotation::None));
                                current_part.clear();
                            }
                            parts.push(self.read_var(Quotation::None));
                        }
                        '\'' => {
                            if !current_part.is_empty() {
                                // save the pre-exisitng read-in word then attempt to read in the single quoted str
                                parts.push(WordPart::Literal(current_part.clone(), Quotation::None));
                                current_part.clear();
                            }
                            let single_quote = self.read_single_quote()?;
                            parts.push(single_quote);
                        }
                        '"' => {
                            if !current_part.is_empty() {
                                // save the pre-exisitng read-in word then attempt to read in the double quoted str
                                parts.push(WordPart::Literal(current_part.clone(), Quotation::None));
                                current_part.clear();
                            }
                            let mut double_quote = self.read_double_quote()?;
                            parts.append(&mut double_quote);
                        }
                        _ => { current_part.push(self.input.next().unwrap()); }
                    }
                }
                if !current_part.is_empty() {parts.push(WordPart::Literal(current_part.clone(), Quotation::None));}
                return Ok(Token::Word(parts));
            }
        }
    }  

    fn read_var(&mut self, quote_status: Quotation) -> WordPart {
        self.input.next(); // consume the $
        let next = self.input.peek();
        if next.is_some() {
            if next.unwrap().is_alphabetic() || *next.unwrap() == '_' {
                let mut ident: String = String::new();
                // valid identifier parts are alphanumerics and _
                while self.input.peek().is_some() && (self.input.peek().unwrap().is_alphanumeric() || *self.input.peek().unwrap() == '_'){
                    ident.push(self.input.next().unwrap());
                }
                WordPart::Var(ident, quote_status)
            }
            else if next.unwrap().is_numeric() || "?$!#@*-".contains(*next.unwrap()) {
                WordPart::Var(self.input.next().unwrap().to_string(), quote_status)
            }
            // maybe implemented braced vars later
            /*else if next.unwrap().eq(&'{') {
                let ident: String = String::new();

                WordPart::Var(ident, quote_status)
            }*/
            else {
                WordPart::Literal("$".to_owned(), quote_status)
            }
        }
        else {
            WordPart::Literal("$".to_owned(), quote_status)
        }
    }

    fn read_single_quote(&mut self) -> Result<WordPart, &'static str> {
        self.input.next(); // consume the '
        let mut proper_termination = false; // to verify at the end whether an error should be thrown
        let mut enquoted_str = String::new();
        while self.input.peek().is_some() {
            let curr = self.input.next().unwrap();
            if curr == '\'' {
                proper_termination = true;
                break;
            }
            else {
                enquoted_str.push(curr);
            }
        }
        if proper_termination {
            return Ok(WordPart::Literal(enquoted_str, Quotation::Single));
        }
        else {
            return Err("Improper Termination")
        }
    }

    fn read_double_quote(&mut self) -> Result<Vec<WordPart>, &'static str> {
        self.input.next(); // consume the "
        let mut proper_termination = false; // to verify at the end whether an error should be thrown
        let mut parts: Vec<WordPart> = Vec::new();
        let mut current_part: String = String::new();
        while self.input.peek().is_some() {
            match *self.input.peek().unwrap() {
                '$' => {
                    if !current_part.is_empty() {
                        // save the pre-exisitng read-in word then attempt to read in the variable
                        parts.push(WordPart::Literal(current_part.clone(), Quotation::Double));
                        current_part.clear();
                    }
                    parts.push(self.read_var(Quotation::Double));
                }
                '"' => {
                    proper_termination = true;
                    if !current_part.is_empty() || parts.is_empty() {
                        parts.push(WordPart::Literal(current_part.clone(), Quotation::Double));
                        current_part.clear();
                    }
                    self.input.next(); // consume the closing "
                    break;
                }
                '\\' => {
                    self.input.next(); // consume the escape character
                    if self.input.peek().is_none() {
                        return Err("Incomplete String!")
                    }
                    else {
                        let next = self.input.peek().unwrap();
                        match next {
                            '"' => {current_part.push('"');} 
                            '$' => {current_part.push('$');}
                            '\\' => {current_part.push('\\');}
                            _ => {
                                current_part.push('\\'); // the \ was actually just a part of the string, not an escape char
                                continue; // we only read the one char, so we don't want to accidentally stomp over the next one
                            }
                        }
                        self.input.next(); // consume the escaped character
                    }
                }
                _ => {
                    current_part.push(self.input.next().unwrap());
                }
            }
        }
        if !proper_termination {
            Err("Incomplete double quote!")
        }
        else {
            Ok(parts)
        }
    }
}

pub fn lex(curr_line: String) -> Result<Vec<Token>, &'static str> {
    let mut tokens:Vec<Token> = Vec::new();
    let mut lexer: Lexer = Lexer::new(&curr_line);
    while lexer.input.peek().is_some() {
        let curr_char = lexer.input.peek().unwrap(); // safe since we know it exists
        // skip whitespace
        if curr_char.is_ascii_whitespace() {
            lexer.input.next();
            continue;
        }
        match curr_char {
            '|' => {
                tokens.push(lexer.read_pipe_or());
            }
            '&' => {
                tokens.push(lexer.read_amp_and());
            }
            '<' => {
                // don't need a separate method for this one since it's just a single char
                lexer.input.next(); // consume the <
                tokens.push(Token::RedirIn);
            }
            '>' => {
                tokens.push(lexer.read_outredirect());
            }
            ';' => {
                // don't need a separate method for this one since it's just a single char
                lexer.input.next(); // consume the ;
                tokens.push(Token::Semi);
            }
            _ => {
                tokens.push(lexer.read_word()?); // propagate lexer errors to the terminal
            }
        }
    }

    return Ok(tokens);
}



/******************************************************************************
 * AI GENRATED TEST SUITE BELOW:
 ******************************************************************************/
 #[cfg(test)]
mod tests {
    use super::*; // pulls in everything from the parent module, private items included

    // ------------------------------------------------------------------
    // Helpers: shorthand constructors so the expected values stay readable
    // ------------------------------------------------------------------

    /// unquoted literal text
    fn lit(s: &str) -> WordPart {
        WordPart::Literal(s.to_string(), Quotation::None)
    }
    /// literal text that came from single quotes
    fn sq(s: &str) -> WordPart {
        WordPart::Literal(s.to_string(), Quotation::Single)
    }
    /// literal text that came from double quotes
    fn dq(s: &str) -> WordPart {
        WordPart::Literal(s.to_string(), Quotation::Double)
    }
    /// unquoted variable reference
    fn var(s: &str) -> WordPart {
        WordPart::Var(s.to_string(), Quotation::None)
    }
    /// variable reference inside double quotes
    fn dvar(s: &str) -> WordPart {
        WordPart::Var(s.to_string(), Quotation::Double)
    }
    /// a word made of the given parts
    fn word(parts: Vec<WordPart>) -> Token {
        Token::Word(parts)
    }
    /// the common case: a word that is a single unquoted literal
    fn w(s: &str) -> Token {
        word(vec![lit(s)])
    }
    /// lex and unwrap, so a test fails with a clear message if lexing errors
    fn lex_ok(input: &str) -> Vec<Token> {
        lex(input.to_string()).expect("lexing should have succeeded")
    }
    /// true if lexing the input produces an error
    fn lex_fails(input: &str) -> bool {
        lex(input.to_string()).is_err()
    }

    // ------------------------------------------------------------------
    // Basics and whitespace
    // ------------------------------------------------------------------

    #[test]
    fn basics_empty_input_gives_no_tokens() {
        assert!(lex_ok("").is_empty());
    }

    #[test]
    fn basics_whitespace_only_gives_no_tokens() {
        assert!(lex_ok("   \t  ").is_empty());
    }

    #[test]
    fn basics_single_word() {
        assert_eq!(lex_ok("echo"), vec![w("echo")]);
    }

    #[test]
    fn basics_multiple_words() {
        assert_eq!(
            lex_ok("echo hello world"),
            vec![w("echo"), w("hello"), w("world")]
        );
    }

    #[test]
    fn basics_extra_whitespace_and_tabs_are_ignored() {
        assert_eq!(lex_ok("  echo \t hi  "), vec![w("echo"), w("hi")]);
    }

    // ------------------------------------------------------------------
    // Operators
    // ------------------------------------------------------------------

    #[test]
    fn op_pipe_with_spaces() {
        assert_eq!(lex_ok("a | b"), vec![w("a"), Token::Pipe, w("b")]);
    }

    #[test]
    fn op_pipe_without_spaces() {
        assert_eq!(lex_ok("ls|wc"), vec![w("ls"), Token::Pipe, w("wc")]);
    }

    #[test]
    fn op_or() {
        assert_eq!(lex_ok("a || b"), vec![w("a"), Token::Or, w("b")]);
    }

    #[test]
    fn op_and() {
        assert_eq!(lex_ok("a && b"), vec![w("a"), Token::And, w("b")]);
    }

    #[test]
    fn op_ampersand_for_background() {
        assert_eq!(
            lex_ok("sleep 5 &"),
            vec![w("sleep"), w("5"), Token::Amp]
        );
    }

    #[test]
    fn op_semicolon_with_and_without_spaces() {
        assert_eq!(lex_ok("a;b"), vec![w("a"), Token::Semi, w("b")]);
        assert_eq!(lex_ok("a ; b"), vec![w("a"), Token::Semi, w("b")]);
    }

    #[test]
    fn op_redirect_out_without_spaces() {
        assert_eq!(
            lex_ok("echo hi>out"),
            vec![w("echo"), w("hi"), Token::RedirOut, w("out")]
        );
    }

    #[test]
    fn op_redirect_append() {
        assert_eq!(
            lex_ok("echo hi >> log"),
            vec![w("echo"), w("hi"), Token::RedirAppend, w("log")]
        );
    }

    #[test]
    fn op_redirect_in() {
        assert_eq!(
            lex_ok("sort < in.txt"),
            vec![w("sort"), Token::RedirIn, w("in.txt")]
        );
    }

    #[test]
    fn op_runs_are_split_greedily() {
        assert_eq!(
            lex_ok("a|||b"),
            vec![w("a"), Token::Or, Token::Pipe, w("b")]
        );
        assert_eq!(
            lex_ok("a&&&b"),
            vec![w("a"), Token::And, Token::Amp, w("b")]
        );
        assert_eq!(
            lex_ok("a>>>b"),
            vec![w("a"), Token::RedirAppend, Token::RedirOut, w("b")]
        );
    }

    // ------------------------------------------------------------------
    // Variables (unquoted)
    // ------------------------------------------------------------------

    #[test]
    fn var_bare() {
        assert_eq!(lex_ok("$HOME"), vec![word(vec![var("HOME")])]);
    }

    #[test]
    fn var_between_literals() {
        assert_eq!(
            lex_ok("foo$BAR.txt"),
            vec![word(vec![lit("foo"), var("BAR"), lit(".txt")])]
        );
    }

    #[test]
    fn var_two_in_a_row() {
        assert_eq!(lex_ok("$A$B"), vec![word(vec![var("A"), var("B")])]);
    }

    #[test]
    fn var_name_may_start_with_underscore_and_contain_digits() {
        assert_eq!(lex_ok("$_x1"), vec![word(vec![var("_x1")])]);
    }

    #[test]
    fn var_name_stops_at_non_identifier_character() {
        assert_eq!(
            lex_ok("$a-b"),
            vec![word(vec![var("a"), lit("-b")])]
        );
    }

    #[test]
    fn var_digit_takes_exactly_one_character() {
        assert_eq!(lex_ok("$1a"), vec![word(vec![var("1"), lit("a")])]);
        assert_eq!(lex_ok("$10"), vec![word(vec![var("1"), lit("0")])]);
    }

    #[test]
    fn var_special_question_mark() {
        assert_eq!(lex_ok("$?"), vec![word(vec![var("?")])]);
        assert_eq!(
            lex_ok("$?abc"),
            vec![word(vec![var("?"), lit("abc")])]
        );
    }

    #[test]
    fn var_lone_dollar_at_end_is_literal() {
        assert_eq!(
            lex_ok("echo $"),
            vec![w("echo"), word(vec![lit("$")])]
        );
    }

    #[test]
    fn var_dollar_before_space_is_literal() {
        assert_eq!(lex_ok("$ x"), vec![word(vec![lit("$")]), w("x")]);
    }

    #[test]
    fn var_ends_at_operator() {
        assert_eq!(
            lex_ok("$A|b"),
            vec![word(vec![var("A")]), Token::Pipe, w("b")]
        );
    }

    // ------------------------------------------------------------------
    // Single quotes
    // ------------------------------------------------------------------

    #[test]
    fn sq_keeps_whitespace() {
        assert_eq!(
            lex_ok("'hello world'"),
            vec![word(vec![sq("hello world")])]
        );
    }

    #[test]
    fn sq_does_not_expand_variables() {
        assert_eq!(lex_ok("'$HOME'"), vec![word(vec![sq("$HOME")])]);
    }

    #[test]
    fn sq_operators_are_plain_text() {
        assert_eq!(
            lex_ok("'a | b > c'"),
            vec![word(vec![sq("a | b > c")])]
        );
    }

    #[test]
    fn sq_empty_still_produces_a_part() {
        assert_eq!(lex_ok("''"), vec![word(vec![sq("")])]);
    }

    #[test]
    fn sq_backslash_is_literal() {
        assert_eq!(lex_ok(r"'a\nb'"), vec![word(vec![sq(r"a\nb")])]);
    }

    #[test]
    fn sq_may_contain_a_newline() {
        assert_eq!(lex_ok("'a\nb'"), vec![word(vec![sq("a\nb")])]);
    }

    // ------------------------------------------------------------------
    // Double quotes
    // ------------------------------------------------------------------

    #[test]
    fn dq_keeps_whitespace() {
        assert_eq!(
            lex_ok("\"hello world\""),
            vec![word(vec![dq("hello world")])]
        );
    }

    #[test]
    fn dq_closing_quote_is_consumed() {
        // if the closing quote is left in the stream, it gets read as a new opening quote
        assert_eq!(
            lex_ok("\"a\" b"),
            vec![word(vec![dq("a")]), w("b")]
        );
    }

    #[test]
    fn dq_expands_variable_in_the_middle() {
        assert_eq!(
            lex_ok("\"bar $baz\""),
            vec![word(vec![dq("bar "), dvar("baz")])]
        );
    }

    #[test]
    fn dq_variable_followed_by_text() {
        assert_eq!(
            lex_ok("\"$X!\""),
            vec![word(vec![dvar("X"), dq("!")])]
        );
    }

    #[test]
    fn dq_variable_only() {
        assert_eq!(lex_ok("\"$X\""), vec![word(vec![dvar("X")])]);
    }

    #[test]
    fn dq_empty_still_produces_a_part() {
        // `echo ""` must pass one empty argument, so the word can't vanish
        assert_eq!(lex_ok("\"\""), vec![word(vec![dq("")])]);
    }

    #[test]
    fn dq_lone_dollar_is_literal() {
        assert_eq!(lex_ok("\"$\""), vec![word(vec![dq("$")])]);
    }

    #[test]
    fn dq_operators_are_plain_text() {
        assert_eq!(lex_ok("\"a|b\""), vec![word(vec![dq("a|b")])]);
    }

    #[test]
    fn dq_escaped_quote() {
        assert_eq!(lex_ok(r#""a\"b""#), vec![word(vec![dq("a\"b")])]);
    }

    #[test]
    fn dq_escaped_dollar_is_not_a_variable() {
        assert_eq!(lex_ok(r#""\$HOME""#), vec![word(vec![dq("$HOME")])]);
    }

    #[test]
    fn dq_escaped_backslash() {
        assert_eq!(lex_ok(r#""a\\b""#), vec![word(vec![dq(r"a\b")])]);
    }

    #[test]
    fn dq_unknown_escape_keeps_the_backslash() {
        assert_eq!(lex_ok(r#""a\nb""#), vec![word(vec![dq(r"a\nb")])]);
    }

    // ------------------------------------------------------------------
    // Mixed quoting inside a single word
    // ------------------------------------------------------------------

    #[test]
    fn mixed_literal_then_double_quote() {
        // one word, not two: the quoted region has to be glued onto `foo`
        assert_eq!(
            lex_ok("foo\"bar baz\""),
            vec![word(vec![lit("foo"), dq("bar baz")])]
        );
    }

    #[test]
    fn mixed_literal_then_double_quote_with_variable() {
        assert_eq!(
            lex_ok("foo\"bar $baz\""),
            vec![word(vec![lit("foo"), dq("bar "), dvar("baz")])]
        );
    }

    #[test]
    fn mixed_double_quote_then_literal() {
        assert_eq!(
            lex_ok("\"a\"b"),
            vec![word(vec![dq("a"), lit("b")])]
        );
    }

    #[test]
    fn mixed_adjacent_single_quotes() {
        assert_eq!(
            lex_ok("'a''b'"),
            vec![word(vec![sq("a"), sq("b")])]
        );
    }

    #[test]
    fn mixed_all_three_styles() {
        assert_eq!(
            lex_ok("'a'\"b\"c"),
            vec![word(vec![sq("a"), dq("b"), lit("c")])]
        );
    }

    #[test]
    fn mixed_quoted_word_next_to_operator() {
        assert_eq!(
            lex_ok("'a'|b"),
            vec![word(vec![sq("a")]), Token::Pipe, w("b")]
        );
    }

    #[test]
    fn mixed_operator_inside_quotes_does_not_split() {
        assert_eq!(
            lex_ok("echo \"a|b\""),
            vec![w("echo"), word(vec![dq("a|b")])]
        );
    }

    // ------------------------------------------------------------------
    // Words that look like assignments (the lexer treats them as plain words;
    // the parser decides whether they are assignments)
    // ------------------------------------------------------------------

    #[test]
    fn assign_looking_word_is_a_plain_word() {
        assert_eq!(lex_ok("FOO=bar cmd"), vec![w("FOO=bar"), w("cmd")]);
    }

    #[test]
    fn assign_with_quoted_value() {
        assert_eq!(
            lex_ok("FOO=\"a b\""),
            vec![word(vec![lit("FOO="), dq("a b")])]
        );
    }

    #[test]
    fn assign_with_variable_value() {
        assert_eq!(
            lex_ok("FOO=$X"),
            vec![word(vec![lit("FOO="), var("X")])]
        );
    }

    #[test]
    fn equals_sign_inside_an_argument() {
        assert_eq!(
            lex_ok("ls --color=auto"),
            vec![w("ls"), w("--color=auto")]
        );
    }

    // ------------------------------------------------------------------
    // Errors (these are the "incomplete input" cases)
    // ------------------------------------------------------------------

    #[test]
    fn err_unterminated_single_quote() {
        assert!(lex_fails("echo 'abc"));
    }

    #[test]
    fn err_unterminated_double_quote() {
        assert!(lex_fails("echo \"abc"));
    }

    #[test]
    fn err_double_quote_ending_in_backslash() {
        assert!(lex_fails(r#""abc\"#));
    }

    #[test]
    fn err_double_quote_ending_in_dollar() {
        assert!(lex_fails("\"abc $"));
    }

    #[test]
    fn err_is_reported_even_after_valid_tokens() {
        assert!(lex_fails("echo hi | grep 'oops"));
    }

    // ------------------------------------------------------------------
    // A realistic full line
    // ------------------------------------------------------------------

    #[test]
    fn full_realistic_line() {
        assert_eq!(
            lex_ok("echo \"hello $USER\" | grep h > out.txt && echo done"),
            vec![
                w("echo"),
                word(vec![dq("hello "), dvar("USER")]),
                Token::Pipe,
                w("grep"),
                w("h"),
                Token::RedirOut,
                w("out.txt"),
                Token::And,
                w("echo"),
                w("done"),
            ]
        );
    }
}