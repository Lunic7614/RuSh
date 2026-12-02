use std::{iter::Peekable, str::Chars};


pub enum Quotation{
    None, Single, Double
}

pub enum WordPart {
    Literal(String),
    Var(String, Quotation),   
}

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
        
    }  
}

pub fn lex(curr_line: String) -> Result<Vec<Token>, &'static str> {
    let mut tokens:Vec<Token> = Vec::new();
    let mut lexer: Lexer = Lexer::new(&curr_line);
    while lexer.input.peek().is_some() {
        let curr_char = lexer.input.peek().unwrap(); // safe since we know it exists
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
            _ => {
                tokens.push(lexer.read_word()?); // propagate lexer errors to the terminal
            }
        }
    }

    return Ok(tokens);
}