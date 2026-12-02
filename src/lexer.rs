use std::{iter::Peekable, str::Chars};


pub enum Quotation{
    None, Single, Double
}

pub enum WordPart {
    Literal(String, Quotation),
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
        const NONWORDS: &str = "|<>&;";
        let first = self.input.peek().unwrap(); // safe to unwrap since caller verified it exists
        match first {
            '\'' => {
                let single_quote = self.read_single_quote()?;
                let mut temp_vec = Vec::new();
                temp_vec.push(single_quote);
                Ok(Token::Word(temp_vec))
            }
            '"' => {
                let double_quote = self.read_double_quote()?;
                Ok(Token::Word(double_quote))
            }
            _ => {
                // loose word, so terminates at space or beginning of possible new token
                let mut parts: Vec<WordPart> = Vec::new();
                if *first =='$' {
                    parts.push(self.read_var(Quotation::None));
                    
                }
                let mut current_part: String = String::new();
                while self.input.peek().is_some() && (!NONWORDS.contains(*self.input.peek().unwrap()) || self.input.peek().unwrap().is_ascii_whitespace()) {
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
                parts.push(WordPart::Literal(current_part.clone(), Quotation::None));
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
                    parts.push(WordPart::Literal(current_part.clone(), Quotation::Double));
                    current_part.clear();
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