mod ddl;
mod dml;
mod select;

use crate::lexer::{tokenize, Token};
use crate::types::{Column, CompareOp, SqlValue};

#[derive(Debug, Clone)]
pub enum AggregateKind {
    CountStar,
    Count(String),
    Sum(String),
    Avg(String),
    Min(String),
    Max(String),
}

#[derive(Debug, Clone)]
pub enum SelectItem {
    Wildcard,
    Column { name: String, alias: Option<String> },
    Aggregate { agg: AggregateKind, alias: Option<String> },
}

#[derive(Debug, Clone)]
pub enum Expr {
    Cmp { column: String, op: CompareOp, value: SqlValue },
    Like { column: String, pattern: String, negated: bool },
    Between { column: String, low: SqlValue, high: SqlValue, negated: bool },
    InList { column: String, values: Vec<SqlValue>, negated: bool },
    IsNull { column: String, negated: bool },
    Not(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone)]
pub struct OrderByClause {
    pub column: String,
    pub descending: bool,
}

#[derive(Debug, Clone)]
pub enum AlterTableAction {
    AddColumn(Column),
    DropColumn(String),
    RenameTo(String),
}

#[derive(Debug, Clone)]
pub enum InsertVal {
    Value(SqlValue),
    DefaultVal,
}

#[derive(Debug, Clone)]
pub enum SqlCommand {
    Help,
    Exit,
    Begin,
    Commit,
    Rollback,
    Explain(Box<SqlCommand>),
    ShowTables,
    DescribeTable { table_name: String },
    DropTable { table_name: String, if_exists: bool },
    TruncateTable { table_name: String },
    AlterTable { table_name: String, action: AlterTableAction },
    CreateTable { table_name: String, if_not_exists: bool, columns: Vec<Column> },
    Insert { table_name: String, columns: Option<Vec<String>>, rows: Vec<Vec<InsertVal>> },
    Select {
        table_name: String,
        distinct: bool,
        items: Vec<SelectItem>,
        where_expr: Option<Expr>,
        group_by: Option<String>,
        having_expr: Option<Expr>,
        order_by: Option<OrderByClause>,
        limit: Option<usize>,
        offset: Option<usize>,
    },
    Update { table_name: String, assignments: Vec<(String, SqlValue)>, where_expr: Option<Expr> },
    Delete { table_name: String, where_expr: Option<Expr> },
}

pub fn parse_sql(sql: &str) -> Result<SqlCommand, String> {
    let tokens = tokenize(sql)?;
    if tokens.is_empty() {
        return Err("Empty SQL statement".into());
    }
    let mut p = Parser::new(tokens);
    let cmd = p.parse_command()?;
    if matches!(p.peek(), Some(Token::Semi)) {
        p.next();
    }
    if p.peek().is_some() {
        return Err("Unexpected trailing tokens in SQL statement".into());
    }
    Ok(cmd)
}

pub(super) struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub(super) fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    pub(super) fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    pub(super) fn next(&mut self) -> Option<Token> {
        let tok = self.tokens.get(self.pos).cloned();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    pub(super) fn peek_keyword(&self, kw: &str) -> bool {
        matches!(self.peek(), Some(Token::Word(w)) if w.eq_ignore_ascii_case(kw))
    }

    pub(super) fn consume_keyword(&mut self, kw: &str) -> Result<(), String> {
        if self.peek_keyword(kw) {
            self.next();
            Ok(())
        } else {
            Err(format!("Expected keyword '{}'", kw))
        }
    }

    pub(super) fn consume_word(&mut self, label: &str) -> Result<String, String> {
        match self.next() {
            Some(Token::Word(w)) => Ok(w),
            _ => Err(format!("Expected {}", label)),
        }
    }

    pub(super) fn parse_literal(&mut self) -> Result<SqlValue, String> {
        match self.next() {
            Some(Token::Number(n)) => Ok(SqlValue::Int(n)),
            Some(Token::Float(f)) => Ok(SqlValue::Float(f)),
            Some(Token::StringLiteral(s)) => Ok(SqlValue::Text(s)),
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("NULL") => Ok(SqlValue::Null),
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("TRUE") => Ok(SqlValue::Bool(true)),
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("FALSE") => Ok(SqlValue::Bool(false)),
            Some(Token::Word(w)) => Ok(SqlValue::Text(w)),
            _ => Err("Expected literal value".into()),
        }
    }

    fn parse_command(&mut self) -> Result<SqlCommand, String> {
        let first = match self.peek() {
            Some(Token::Word(w)) => w.to_uppercase(),
            _ => return Err("Expected SQL command".into()),
        };

        match first.as_str() {
            "HELP" => { self.next(); Ok(SqlCommand::Help) }
            "EXIT" | "QUIT" => { self.next(); Ok(SqlCommand::Exit) }
            "BEGIN" => {
                self.next();
                if self.peek_keyword("TRANSACTION") { self.next(); }
                Ok(SqlCommand::Begin)
            }
            "COMMIT" => { self.next(); Ok(SqlCommand::Commit) }
            "ROLLBACK" => { self.next(); Ok(SqlCommand::Rollback) }
            "EXPLAIN" => {
                self.next();
                let inner = self.parse_command()?;
                Ok(SqlCommand::Explain(Box::new(inner)))
            }
            "SHOW" | "DESCRIBE" | "DESC" | "DROP" | "TRUNCATE" | "ALTER" | "CREATE" => {
                self.parse_ddl()
            }
            "INSERT" | "UPDATE" | "DELETE" => self.parse_dml(),
            "SELECT" => self.parse_select(),
            other => Err(format!("Unknown or unsupported SQL command: '{}'", other)),
        }
    }
}