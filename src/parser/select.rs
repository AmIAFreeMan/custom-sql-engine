use super::{AggregateKind, Expr, OrderByClause, Parser, SelectItem, SqlCommand};
use crate::lexer::Token;
use crate::types::{CompareOp, SqlValue};

impl Parser {
    pub(super) fn parse_select(&mut self) -> Result<SqlCommand, String> {
        self.consume_keyword("SELECT")?;

        let distinct = if self.peek_keyword("DISTINCT") {
            self.next();
            true
        } else {
            false
        };

        let mut items = Vec::new();
        loop {
            items.push(self.parse_select_item()?);
            if matches!(self.peek(), Some(Token::Comma)) {
                self.next();
            } else {
                break;
            }
        }

        self.consume_keyword("FROM")?;
        let table_name = self.consume_word("table name")?;

        let where_expr = if self.peek_keyword("WHERE") {
            self.next();
            Some(self.parse_or_expr()?)
        } else {
            None
        };

        let group_by = if self.peek_keyword("GROUP") {
            self.next();
            self.consume_keyword("BY")?;
            Some(self.consume_word("column name in GROUP BY")?)
        } else {
            None
        };

        let having_expr = if self.peek_keyword("HAVING") {
            self.next();
            Some(self.parse_or_expr()?)
        } else {
            None
        };

        let order_by = if self.peek_keyword("ORDER") {
            self.next();
            self.consume_keyword("BY")?;
            let column = self.consume_word("column name in ORDER BY")?;
            let descending = if self.peek_keyword("DESC") {
                self.next();
                true
            } else {
                if self.peek_keyword("ASC") {
                    self.next();
                }
                false
            };
            Some(OrderByClause { column, descending })
        } else {
            None
        };

        let limit = if self.peek_keyword("LIMIT") {
            self.next();
            match self.next() {
                Some(Token::Number(n)) if n >= 0 => Some(n as usize),
                _ => return Err("Expected non-negative integer after LIMIT".into()),
            }
        } else {
            None
        };

        let offset = if self.peek_keyword("OFFSET") {
            self.next();
            match self.next() {
                Some(Token::Number(n)) if n >= 0 => Some(n as usize),
                _ => return Err("Expected non-negative integer after OFFSET".into()),
            }
        } else {
            None
        };

        Ok(SqlCommand::Select {
            table_name,
            distinct,
            items,
            where_expr,
            group_by,
            having_expr,
            order_by,
            limit,
            offset,
        })
    }

    fn parse_select_item(&mut self) -> Result<SelectItem, String> {
        if matches!(self.peek(), Some(Token::Star)) {
            self.next();
            return Ok(SelectItem::Wildcard);
        }

        let name_or_fn = self.consume_word("column or function name")?;
        if matches!(self.peek(), Some(Token::LParen)) {
            self.next();
            let agg = self.parse_aggregate_body(&name_or_fn)?;
            let alias = self.parse_optional_alias()?;
            Ok(SelectItem::Aggregate { agg, alias })
        } else {
            let alias = self.parse_optional_alias()?;
            Ok(SelectItem::Column {
                name: name_or_fn,
                alias,
            })
        }
    }

    fn parse_aggregate_body(&mut self, fn_name: &str) -> Result<AggregateKind, String> {
        let agg = match fn_name.to_uppercase().as_str() {
            "COUNT" => {
                if matches!(self.peek(), Some(Token::Star)) {
                    self.next();
                    AggregateKind::CountStar
                } else {
                    AggregateKind::Count(self.consume_word("column name")?)
                }
            }
            "SUM" => AggregateKind::Sum(self.consume_word("column name")?),
            "AVG" => AggregateKind::Avg(self.consume_word("column name")?),
            "MIN" => AggregateKind::Min(self.consume_word("column name")?),
            "MAX" => AggregateKind::Max(self.consume_word("column name")?),
            other => return Err(format!("Unknown function '{}'", other)),
        };
        if !matches!(self.next(), Some(Token::RParen)) {
            return Err("Expected ')' after function argument".into());
        }
        Ok(agg)
    }

    fn parse_optional_alias(&mut self) -> Result<Option<String>, String> {
        if self.peek_keyword("AS") {
            self.next();
            Ok(Some(self.consume_word("alias")?))
        } else if matches!(self.peek(), Some(Token::Word(w)) if !is_clause_kw(w)) {
            Ok(Some(self.consume_word("alias")?))
        } else {
            Ok(None)
        }
    }

    pub(super) fn parse_or_expr(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and_expr()?;
        while self.peek_keyword("OR") {
            self.next();
            left = Expr::Or(Box::new(left), Box::new(self.parse_and_expr()?));
        }
        Ok(left)
    }

    fn parse_and_expr(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_not_expr()?;
        while self.peek_keyword("AND") {
            self.next();
            left = Expr::And(Box::new(left), Box::new(self.parse_not_expr()?));
        }
        Ok(left)
    }

    fn parse_not_expr(&mut self) -> Result<Expr, String> {
        if self.peek_keyword("NOT") {
            self.next();
            Ok(Expr::Not(Box::new(self.parse_not_expr()?)))
        } else {
            self.parse_primary_expr()
        }
    }

    fn parse_compare_op(&mut self) -> Result<CompareOp, String> {
        match self.next() {
            Some(Token::Eq) => Ok(CompareOp::Eq),
            Some(Token::Ne) => Ok(CompareOp::Ne),
            Some(Token::Lt) => Ok(CompareOp::Lt),
            Some(Token::Gt) => Ok(CompareOp::Gt),
            Some(Token::Le) => Ok(CompareOp::Le),
            Some(Token::Ge) => Ok(CompareOp::Ge),
            _ => Err("Expected comparison operator in condition".into()),
        }
    }

    fn parse_primary_expr(&mut self) -> Result<Expr, String> {
        if matches!(self.peek(), Some(Token::LParen)) {
            self.next();
            let expr = self.parse_or_expr()?;
            if !matches!(self.next(), Some(Token::RParen)) {
                return Err("Expected ')' in expression".into());
            }
            return Ok(expr);
        }

        let column = self.consume_word("column name")?;

        if matches!(self.peek(), Some(Token::LParen)) {
            self.next();
            let agg = self.parse_aggregate_body(&column)?;
            let op = self.parse_compare_op()?;
            let value = self.parse_literal()?;
            return Ok(Expr::Cmp {
                column: format_agg_label(&agg),
                op,
                value,
            });
        }

        if self.peek_keyword("IS") {
            self.next();
            let negated = if self.peek_keyword("NOT") {
                self.next();
                true
            } else {
                false
            };
            self.consume_keyword("NULL")?;
            return Ok(Expr::IsNull { column, negated });
        }

        let negated = if self.peek_keyword("NOT") {
            self.next();
            true
        } else {
            false
        };

        if self.peek_keyword("LIKE") {
            self.next();
            let pattern = match self.parse_literal()? {
                SqlValue::Text(s) => s,
                other => other.to_string(),
            };
            return Ok(Expr::Like {
                column,
                pattern,
                negated,
            });
        }

        if self.peek_keyword("BETWEEN") {
            self.next();
            let low = self.parse_literal()?;
            self.consume_keyword("AND")?;
            let high = self.parse_literal()?;
            return Ok(Expr::Between {
                column,
                low,
                high,
                negated,
            });
        }

        if self.peek_keyword("IN") {
            self.next();
            if !matches!(self.next(), Some(Token::LParen)) {
                return Err("Expected '(' after IN".into());
            }
            let mut values = Vec::new();
            loop {
                values.push(self.parse_literal()?);
                match self.peek() {
                    Some(Token::Comma) => {
                        self.next();
                    }
                    Some(Token::RParen) => {
                        self.next();
                        break;
                    }
                    _ => return Err("Expected ',' or ')' in IN list".into()),
                }
            }
            return Ok(Expr::InList {
                column,
                values,
                negated,
            });
        }

        if negated {
            return Err("Unexpected NOT in predicate".into());
        }

        let op = self.parse_compare_op()?;
        Ok(Expr::Cmp {
            column,
            op,
            value: self.parse_literal()?,
        })
    }
}

fn format_agg_label(agg: &AggregateKind) -> String {
    match agg {
        AggregateKind::CountStar => "COUNT(*)".into(),
        AggregateKind::Count(c) => format!("COUNT({})", c),
        AggregateKind::Sum(c) => format!("SUM({})", c),
        AggregateKind::Avg(c) => format!("AVG({})", c),
        AggregateKind::Min(c) => format!("MIN({})", c),
        AggregateKind::Max(c) => format!("MAX({})", c),
    }
}

fn is_clause_kw(w: &str) -> bool {
    matches!(
        w.to_uppercase().as_str(),
        "FROM" | "WHERE" | "GROUP" | "HAVING" | "ORDER" | "LIMIT" | "OFFSET"
    )
}