use super::{format_table, DatabaseEngine};
use crate::expr::{eval_aggregate, eval_expr};
use crate::parser::{AggregateKind, SelectItem, SqlCommand};
use crate::types::{Column, DataType, SqlValue, TableSchema};
use std::collections::BTreeMap;

impl DatabaseEngine {
    pub(super) fn exec_select(&self, cmd: SqlCommand) -> Result<String, String> {
        let SqlCommand::Select {
            table_name,
            distinct,
            items,
            where_expr,
            group_by,
            having_expr,
            order_by,
            limit,
            offset,
        } = cmd
        else {
            unreachable!()
        };

        let schema = self.storage.load_schema(&table_name)?;
        let all_rows = self.storage.load_rows(&table_name)?;

        let filtered: Vec<&[SqlValue]> = match &where_expr {
            Some(expr) => all_rows
                .iter()
                .map(|r| r.as_slice())
                .filter(|r| eval_expr(expr, &schema, r).unwrap_or(false))
                .collect(),
            None => all_rows.iter().map(|r| r.as_slice()).collect(),
        };

        let has_agg = items.iter().any(|it| matches!(it, SelectItem::Aggregate { .. }));
        let (headers, mut rows) = if group_by.is_some() || has_agg {
            self.exec_grouped(&schema, &filtered, &items, group_by.as_deref())?
        } else {
            self.exec_plain(&schema, &filtered, &items)?
        };

        if let Some(h_expr) = &having_expr {
            let h_schema = TableSchema {
                name: schema.name.clone(),
                columns: headers
                    .iter()
                    .map(|h| Column { name: h.clone(), data_type: DataType::Text, default_value: None })
                    .collect(),
            };
            rows.retain(|r| eval_expr(h_expr, &h_schema, r).unwrap_or(false));
        }

        if let Some(ob) = &order_by {
            let idx = headers
                .iter()
                .position(|h| h.eq_ignore_ascii_case(&ob.column))
                .ok_or_else(|| format!("ORDER BY column '{}' not found.", ob.column))?;
            rows.sort_by(|a, b| {
                let va = a.get(idx).cloned().unwrap_or(SqlValue::Null);
                let vb = b.get(idx).cloned().unwrap_or(SqlValue::Null);
                let ord = va.cmp(&vb);
                if ob.descending { ord.reverse() } else { ord }
            });
        }

        if distinct {
            let mut deduped = Vec::new();
            for r in rows {
                if !deduped.contains(&r) { deduped.push(r); }
            }
            rows = deduped;
        }

        if let Some(off) = offset {
            if off < rows.len() { rows.drain(0..off); } else { rows.clear(); }
        }
        if let Some(lim) = limit {
            rows.truncate(lim);
        }

        let formatted: Vec<Vec<String>> = rows
            .into_iter()
            .map(|r| r.into_iter().map(|v| v.to_string()).collect())
            .collect();
        Ok(format_table(&headers, &formatted))
    }

    fn exec_plain(
        &self,
        schema: &TableSchema,
        rows: &[&[SqlValue]],
        items: &[SelectItem],
    ) -> Result<(Vec<String>, Vec<Vec<SqlValue>>), String> {
        let mut headers = Vec::new();
        let mut indices = Vec::new();

        for item in items {
            match item {
                SelectItem::Wildcard => {
                    for (i, c) in schema.columns.iter().enumerate() {
                        headers.push(c.name.clone());
                        indices.push(i);
                    }
                }
                SelectItem::Column { name, alias } => {
                    let idx = schema
                        .column_index(name)
                        .ok_or_else(|| format!("Column '{}' not found.", name))?;
                    headers.push(alias.clone().unwrap_or_else(|| schema.columns[idx].name.clone()));
                    indices.push(idx);
                }
                SelectItem::Aggregate { .. } => {
                    return Err("Cannot mix aggregate and non-aggregate without GROUP BY.".into());
                }
            }
        }

        let out = rows
            .iter()
            .map(|r| indices.iter().map(|&i| r.get(i).cloned().unwrap_or(SqlValue::Null)).collect())
            .collect();
        Ok((headers, out))
    }

    fn exec_grouped(
        &self,
        schema: &TableSchema,
        rows: &[&[SqlValue]],
        items: &[SelectItem],
        group_by: Option<&str>,
    ) -> Result<(Vec<String>, Vec<Vec<SqlValue>>), String> {
        let mut headers = Vec::new();
        for item in items {
            match item {
                SelectItem::Wildcard => headers.extend(schema.columns.iter().map(|c| c.name.clone())),
                SelectItem::Column { name, alias } => headers.push(alias.clone().unwrap_or_else(|| name.clone())),
                SelectItem::Aggregate { agg, alias } => {
                    let label = match agg {
                        AggregateKind::CountStar => "COUNT(*)".into(),
                        AggregateKind::Count(c) => format!("COUNT({})", c),
                        AggregateKind::Sum(c) => format!("SUM({})", c),
                        AggregateKind::Avg(c) => format!("AVG({})", c),
                        AggregateKind::Min(c) => format!("MIN({})", c),
                        AggregateKind::Max(c) => format!("MAX({})", c),
                    };
                    headers.push(alias.clone().unwrap_or(label));
                }
            }
        }

        let groups: Vec<Vec<&[SqlValue]>> = match group_by {
            Some(gb_col) => {
                let gb_idx = schema
                    .column_index(gb_col)
                    .ok_or_else(|| format!("GROUP BY column '{}' not found.", gb_col))?;
                let mut map: BTreeMap<String, Vec<&[SqlValue]>> = BTreeMap::new();
                for r in rows {
                    let key = r.get(gb_idx).cloned().unwrap_or(SqlValue::Null).serialize();
                    map.entry(key).or_default().push(*r);
                }
                map.into_values().collect()
            }
            None if rows.is_empty() => Vec::new(),
            None => vec![rows.to_vec()],
        };

        let mut out = Vec::new();
        for grp in groups {
            let mut row = Vec::new();
            for item in items {
                match item {
                    SelectItem::Wildcard => {
                        if let Some(first) = grp.first() { row.extend(first.iter().cloned()); }
                    }
                    SelectItem::Column { name, .. } => {
                        let idx = schema
                            .column_index(name)
                            .ok_or_else(|| format!("Column '{}' not found.", name))?;
                        let val = grp.first().and_then(|r| r.get(idx)).cloned().unwrap_or(SqlValue::Null);
                        row.push(val);
                    }
                    SelectItem::Aggregate { agg, .. } => row.push(eval_aggregate(agg, schema, &grp)?),
                }
            }
            out.push(row);
        }

        Ok((headers, out))
    }
}