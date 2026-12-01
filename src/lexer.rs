

enum WordPart {
    Literal(String),
    Var(String),   
}

enum Token {
    Word(Vec<WordPart>),
    Pipe, Semi, And, Or, Amp,
    RedirIn, RedirOut, RedirAppend,
}

