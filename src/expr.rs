use crate::parser::{AggregateKind, Expr};
use crate::types::{like_match, SqlValue, TableSchema};

pub fn eval_expr(expr: &Expr, schema: &TableSchema, row: &[SqlValue]) -> Result<bool, String> {
    match expr {
        Expr::And(l, r) => Ok(eval_expr(l, schema, row)? && eval_expr(r, schema, row)?),
        Expr::Or(l, r) => Ok(eval_expr(l, schema, row)? || eval_expr(r, schema, row)?),
        Expr::Not(inner) => Ok(!eval_expr(inner, schema, row)?),
        Expr::Cmp { column, op, value } => {
            let idx = col_idx(schema, column)?;
            let actual = row.get(idx).cloned().unwrap_or(SqlValue::Null);
            Ok(actual.compare_op(*op, value))
        }
        Expr::IsNull { column, negated } => {
            let idx = col_idx(schema, column)?;
            let is_null = matches!(row.get(idx), Some(SqlValue::Null) | None);
            Ok(if *negated { !is_null } else { is_null })
        }
        Expr::Like { column, pattern, negated } => {
            let idx = col_idx(schema, column)?;
            let matched = match row.get(idx) {
                Some(SqlValue::Text(s)) => like_match(s, pattern),
                Some(v) => like_match(&v.to_string(), pattern),
                None => false,
            };
            Ok(if *negated { !matched } else { matched })
        }
        Expr::Between { column, low, high, negated } => {
            let idx = col_idx(schema, column)?;
            let actual = row.get(idx).cloned().unwrap_or(SqlValue::Null);
            let inside = actual >= *low && actual <= *high;
            Ok(if *negated { !inside } else { inside })
        }
        Expr::InList { column, values, negated } => {
            let idx = col_idx(schema, column)?;
            let actual = row.get(idx).cloned().unwrap_or(SqlValue::Null);
            let found = values.iter().any(|v| actual == *v);
            Ok(if *negated { !found } else { found })
        }
    }
}

pub fn eval_aggregate(
    agg: &AggregateKind,
    schema: &TableSchema,
    rows: &[&[SqlValue]],
) -> Result<SqlValue, String> {
    match agg {
        AggregateKind::CountStar => Ok(SqlValue::Int(rows.len() as i64)),
        AggregateKind::Count(col) => {
            let idx = col_idx(schema, col)?;
            let cnt = rows
                .iter()
                .filter(|r| !matches!(r.get(idx), Some(SqlValue::Null) | None))
                .count();
            Ok(SqlValue::Int(cnt as i64))
        }
        AggregateKind::Sum(col) => {
            let idx = col_idx(schema, col)?;
            let (mut sum, mut any_float, mut any_num) = (0.0, false, false);
            for r in rows {
                if let Some(v) = r.get(idx) {
                    if matches!(v, SqlValue::Float(_)) { any_float = true; }
                    if let Some(n) = v.as_f64() { sum += n; any_num = true; }
                }
            }
            if !any_num {
                Ok(SqlValue::Null)
            } else if any_float {
                Ok(SqlValue::Float(sum))
            } else {
                Ok(SqlValue::Int(sum as i64))
            }
        }
        AggregateKind::Avg(col) => {
            let idx = col_idx(schema, col)?;
            let (mut sum, mut cnt) = (0.0, 0usize);
            for r in rows {
                if let Some(n) = r.get(idx).and_then(|v| v.as_f64()) {
                    sum += n;
                    cnt += 1;
                }
            }
            if cnt == 0 { Ok(SqlValue::Null) } else { Ok(SqlValue::Float(sum / cnt as f64)) }
        }
        AggregateKind::Min(col) => {
            let idx = col_idx(schema, col)?;
            Ok(rows
                .iter()
                .filter_map(|r| r.get(idx))
                .filter(|v| !matches!(v, SqlValue::Null))
                .min()
                .cloned()
                .unwrap_or(SqlValue::Null))
        }
        AggregateKind::Max(col) => {
            let idx = col_idx(schema, col)?;
            Ok(rows
                .iter()
                .filter_map(|r| r.get(idx))
                .filter(|v| !matches!(v, SqlValue::Null))
                .max()
                .cloned()
                .unwrap_or(SqlValue::Null))
        }
    }
}

fn col_idx(schema: &TableSchema, col_name: &str) -> Result<usize, String> {
    schema
        .column_index(col_name)
        .ok_or_else(|| format!("Column '{}' not found in '{}'", col_name, schema.name))
}