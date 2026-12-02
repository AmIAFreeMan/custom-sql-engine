use super::{AlterTableAction, Parser, SqlCommand};
use crate::lexer::Token;
use crate::types::{Column, DataType};

impl Parser {
    pub(super) fn parse_ddl(&mut self) -> Result<SqlCommand, String> {
        let kw = match self.peek() {
            Some(Token::Word(w)) => w.to_uppercase(),
            _ => return Err("Expected DDL keyword".into()),
        };

        match kw.as_str() {
            "SHOW" => {
                self.consume_keyword("SHOW")?;
                self.consume_keyword("TABLES")?;
                Ok(SqlCommand::ShowTables)
            }
            "DESCRIBE" | "DESC" => {
                self.next();
                let table_name = self.consume_word("table name")?;
                Ok(SqlCommand::DescribeTable { table_name })
            }
            "DROP" => self.parse_drop(),
            "TRUNCATE" => {
                self.next();
                if self.peek_keyword("TABLE") { self.next(); }
                let table_name = self.consume_word("table name")?;
                Ok(SqlCommand::TruncateTable { table_name })
            }
            "ALTER" => self.parse_alter(),
            "CREATE" => self.parse_create(),
            _ => Err("Invalid DDL statement".into()),
        }
    }

    fn parse_drop(&mut self) -> Result<SqlCommand, String> {
        self.consume_keyword("DROP")?;
        self.consume_keyword("TABLE")?;
        let mut if_exists = false;
        if self.peek_keyword("IF") {
            self.next();
            self.consume_keyword("EXISTS")?;
            if_exists = true;
        }
        let table_name = self.consume_word("table name")?;
        Ok(SqlCommand::DropTable { table_name, if_exists })
    }

    fn parse_alter(&mut self) -> Result<SqlCommand, String> {
        self.consume_keyword("ALTER")?;
        self.consume_keyword("TABLE")?;
        let table_name = self.consume_word("table name")?;

        let action = if self.peek_keyword("ADD") {
            self.next();
            if self.peek_keyword("COLUMN") { self.next(); }
            AlterTableAction::AddColumn(self.parse_column_def()?)
        } else if self.peek_keyword("DROP") {
            self.next();
            if self.peek_keyword("COLUMN") { self.next(); }
            AlterTableAction::DropColumn(self.consume_word("column name")?)
        } else if self.peek_keyword("RENAME") {
            self.next();
            self.consume_keyword("TO")?;
            AlterTableAction::RenameTo(self.consume_word("new table name")?)
        } else {
            return Err("Expected ADD, DROP, or RENAME in ALTER TABLE".into());
        };

        Ok(SqlCommand::AlterTable { table_name, action })
    }

    fn parse_column_def(&mut self) -> Result<Column, String> {
        let col_name = self.consume_word("column name")?;
        let type_word = self.consume_word("data type")?;
        let data_type = DataType::from_str(&type_word)
            .ok_or_else(|| format!("Unknown data type '{}'", type_word))?;

        let default_value = if self.peek_keyword("DEFAULT") {
            self.next();
            Some(self.parse_literal()?)
        } else {
            None
        };

        Ok(Column { name: col_name, data_type, default_value })
    }

    fn parse_create(&mut self) -> Result<SqlCommand, String> {
        self.consume_keyword("CREATE")?;
        self.consume_keyword("TABLE")?;

        let mut if_not_exists = false;
        if self.peek_keyword("IF") {
            self.next();
            self.consume_keyword("NOT")?;
            self.consume_keyword("EXISTS")?;
            if_not_exists = true;
        }

        let table_name = self.consume_word("table name")?;
        if !matches!(self.next(), Some(Token::LParen)) {
            return Err("Expected '(' after table name".into());
        }

        let mut columns = Vec::new();
        loop {
            columns.push(self.parse_column_def()?);
            match self.peek() {
                Some(Token::Comma) => { self.next(); }
                Some(Token::RParen) => { self.next(); break; }
                _ => return Err("Expected ',' or ')' in column list".into()),
            }
        }

        if columns.is_empty() {
            return Err("Table must have at least one column".into());
        }

        Ok(SqlCommand::CreateTable { table_name, if_not_exists, columns })
    }
}