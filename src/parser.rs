use crate::lexer::*;

type Word = Vec<WordPart>;            // reuse the lexer's type; unwrap Token::Word in the parser

struct Assignment { name: String, value: Word }
enum RedirKind { In, Out, Append }
struct Redirect { kind: RedirKind, target: Word }

struct SimpleCommand {
    assignments: Vec<Assignment>,
    argv: Vec<Word>,                  // argv[0] is the command name (may be empty if assignments only)
    redirects: Vec<Redirect>,
}
struct Pipeline { commands: Vec<SimpleCommand> }          // at least one

enum AndOrOp { And, Or }
struct AndOr { first: Pipeline, rest: Vec<(AndOrOp, Pipeline)> }

struct Sequence { items: Vec<(AndOr, bool)> }             // bool = run in background