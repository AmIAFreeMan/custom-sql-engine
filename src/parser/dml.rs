use super::{InsertVal, Parser, SqlCommand};
use crate::lexer::Token;
use crate::types::SqlValue;
use std::fs;
use std::path::Path;

impl Parser {
    pub(super) fn parse_dml(&mut self) -> Result<SqlCommand, String> {
        let kw = match self.peek() {
            Some(Token::Word(w)) => w.to_uppercase(),
            _ => return Err("Expected DML keyword".into()),
        };

        match kw.as_str() {
            "INSERT" => self.parse_insert(),
            "UPDATE" => self.parse_update(),
            "DELETE" => self.parse_delete(),
            _ => Err("Invalid DML statement".into()),
        }
    }

    fn parse_insert(&mut self) -> Result<SqlCommand, String> {
        self.consume_keyword("INSERT")?;
        self.consume_keyword("INTO")?;
        let table_name = self.consume_word("table name")?;

        let columns = if matches!(self.peek(), Some(Token::LParen)) {
            self.next();
            let mut cols = Vec::new();
            loop {
                cols.push(self.consume_word("column name")?);
                match self.peek() {
                    Some(Token::Comma) => { self.next(); }
                    Some(Token::RParen) => { self.next(); break; }
                    _ => return Err("Expected ',' or ')' in column list".into()),
                }
            }
            Some(cols)
        } else {
            None
        };

        self.consume_keyword("VALUES")?;
        let mut rows = Vec::new();
        loop {
            if !matches!(self.next(), Some(Token::LParen)) {
                return Err("Expected '(' in VALUES tuple".into());
            }
            let mut tuple = Vec::new();
            loop {
                tuple.push(self.parse_insert_val()?);
                match self.peek() {
                    Some(Token::Comma) => { self.next(); }
                    Some(Token::RParen) => { self.next(); break; }
                    _ => return Err("Expected ',' or ')' in VALUES tuple".into()),
                }
            }
            rows.push(tuple);
            if matches!(self.peek(), Some(Token::Comma)) {
                self.next();
            } else {
                break;
            }
        }

        Ok(SqlCommand::Insert { table_name, columns, rows })
    }

    fn parse_insert_val(&mut self) -> Result<InsertVal, String> {
        if self.peek_keyword("DEFAULT") {
            self.next();
            return Ok(InsertVal::DefaultVal);
        }
        match self.peek() {
            Some(Token::StringLiteral(s)) => {
                let path_str = s.clone();
                self.next();
                if Path::new(&path_str).is_file() {
                    let bytes = fs::read(&path_str)
                        .map_err(|e| format!("Failed reading '{}': {}", path_str, e))?;
                    Ok(InsertVal::Value(SqlValue::Blob(bytes)))
                } else {
                    Ok(InsertVal::Value(SqlValue::Text(path_str)))
                }
            }
            _ => Ok(InsertVal::Value(self.parse_literal()?)),
        }
    }

    fn parse_update(&mut self) -> Result<SqlCommand, String> {
        self.consume_keyword("UPDATE")?;
        let table_name = self.consume_word("table name")?;
        self.consume_keyword("SET")?;

        let mut assignments = Vec::new();
        loop {
            let col = self.consume_word("column name in SET")?;
            if !matches!(self.next(), Some(Token::Eq)) {
                return Err("Expected '=' in SET clause".into());
            }
            let val = self.parse_literal()?;
            assignments.push((col, val));
            if matches!(self.peek(), Some(Token::Comma)) {
                self.next();
            } else {
                break;
            }
        }

        let where_expr = if self.peek_keyword("WHERE") {
            self.next();
            Some(self.parse_or_expr()?)
        } else {
            None
        };

        Ok(SqlCommand::Update { table_name, assignments, where_expr })
    }

    fn parse_delete(&mut self) -> Result<SqlCommand, String> {
        self.consume_keyword("DELETE")?;
        self.consume_keyword("FROM")?;
        let table_name = self.consume_word("table name")?;
        let where_expr = if self.peek_keyword("WHERE") {
            self.next();
            Some(self.parse_or_expr()?)
        } else {
            None
        };

        Ok(SqlCommand::Delete { table_name, where_expr })
    }
}