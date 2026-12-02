use super::{format_table, DatabaseEngine};
use crate::expr::eval_expr;
use crate::parser::{AlterTableAction, InsertVal, SqlCommand};
use crate::types::SqlValue;

impl DatabaseEngine {
    pub(super) fn exec_ddl_dml(&self, cmd: SqlCommand) -> Result<String, String> {
        match cmd {
            SqlCommand::ShowTables => {
                let tables = self.storage.list_tables()?;
                if tables.is_empty() {
                    return Ok("No tables found.".to_string());
                }
                let rows: Vec<Vec<String>> = tables.into_iter().map(|t| vec![t]).collect();
                Ok(format_table(&["table_name".into()], &rows))
            }
            SqlCommand::DescribeTable { table_name } => {
                let schema = self.storage.load_schema(&table_name)?;
                let rows: Vec<Vec<String>> = schema
                    .columns
                    .iter()
                    .map(|c| {
                        vec![
                            c.name.clone(),
                            c.data_type.as_str().to_string(),
                            c.default_value
                                .as_ref()
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| "-".into()),
                        ]
                    })
                    .collect();
                Ok(format_table(&["column".into(), "type".into(), "default".into()], &rows))
            }
            SqlCommand::DropTable { table_name, if_exists } => {
                if self.storage.drop_table(&table_name, if_exists)? {
                    Ok(format!("Table '{}' dropped.", table_name))
                } else {
                    Ok(format!("Table '{}' did not exist (skipped).", table_name))
                }
            }
            SqlCommand::TruncateTable { table_name } => {
                self.storage.truncate_table(&table_name)?;
                Ok(format!("Table '{}' truncated.", table_name))
            }
            SqlCommand::AlterTable { table_name, action } => match action {
                AlterTableAction::AddColumn(col) => {
                    self.storage.add_column(&table_name, col)?;
                    Ok(format!("Column added to '{}'.", table_name))
                }
                AlterTableAction::DropColumn(col_name) => {
                    self.storage.drop_column(&table_name, &col_name)?;
                    Ok(format!("Column '{}' dropped from '{}'.", col_name, table_name))
                }
                AlterTableAction::RenameTo(new_name) => {
                    self.storage.rename_table(&table_name, &new_name)?;
                    Ok(format!("Table '{}' renamed to '{}'.", table_name, new_name))
                }
            },
            SqlCommand::CreateTable { table_name, if_not_exists, columns } => {
                if self.storage.create_table(&table_name, &columns, if_not_exists)? {
                    Ok(format!("Table '{}' created successfully.", table_name))
                } else {
                    Ok(format!("Table '{}' already exists (skipped).", table_name))
                }
            }
            SqlCommand::Insert { table_name, columns, rows } => {
                let schema = self.storage.load_schema(&table_name)?;
                let mut prepared = Vec::with_capacity(rows.len());

                for tuple in rows {
                    let mut full_row = vec![SqlValue::Null; schema.columns.len()];
                    match &columns {
                        None => {
                            if tuple.len() != schema.columns.len() {
                                return Err(format!(
                                    "Column count mismatch. Expected {}, got {}",
                                    schema.columns.len(),
                                    tuple.len()
                                ));
                            }
                            for (i, iv) in tuple.into_iter().enumerate() {
                                let col = &schema.columns[i];
                                let raw = match iv {
                                    InsertVal::Value(v) => v,
                                    InsertVal::DefaultVal => col
                                        .default_value
                                        .clone()
                                        .unwrap_or_else(|| SqlValue::default_for(&col.data_type)),
                                };
                                full_row[i] = raw.coerce_to(&col.data_type)?;
                            }
                        }
                        Some(col_names) => {
                            if col_names.len() != tuple.len() {
                                return Err(format!(
                                    "Column/value count mismatch. Expected {}, got {}",
                                    col_names.len(),
                                    tuple.len()
                                ));
                            }
                            for (i, col) in schema.columns.iter().enumerate() {
                                if let Some(def) = &col.default_value {
                                    full_row[i] = def.clone();
                                }
                            }
                            for (name, iv) in col_names.iter().zip(tuple.into_iter()) {
                                let idx = schema
                                    .column_index(name)
                                    .ok_or_else(|| format!("Column '{}' not found.", name))?;
                                let col = &schema.columns[idx];
                                let raw = match iv {
                                    InsertVal::Value(v) => v,
                                    InsertVal::DefaultVal => col
                                        .default_value
                                        .clone()
                                        .unwrap_or_else(|| SqlValue::default_for(&col.data_type)),
                                };
                                full_row[idx] = raw.coerce_to(&col.data_type)?;
                            }
                        }
                    }
                    prepared.push(full_row);
                }

                let count = prepared.len();
                for r in prepared {
                    self.storage.append_row(&table_name, &r)?;
                }
                Ok(format!("{} row(s) inserted successfully.", count))
            }
            SqlCommand::Update { table_name, assignments, where_expr } => {
                let schema = self.storage.load_schema(&table_name)?;
                let mut resolved = Vec::with_capacity(assignments.len());
                for (col_name, raw_val) in assignments {
                    let idx = schema
                        .column_index(&col_name)
                        .ok_or_else(|| format!("Column '{}' not found.", col_name))?;
                    resolved.push((idx, raw_val.coerce_to(&schema.columns[idx].data_type)?));
                }

                let mut rows = self.storage.load_rows(&table_name)?;
                let mut modified = 0;
                for row in &mut rows {
                    let matched = match &where_expr {
                        Some(expr) => eval_expr(expr, &schema, row)?,
                        None => true,
                    };
                    if matched {
                        for (idx, val) in &resolved {
                            if *idx < row.len() { row[*idx] = val.clone(); }
                        }
                        modified += 1;
                    }
                }
                self.storage.overwrite_rows(&table_name, &rows)?;
                Ok(format!("{} row(s) updated successfully.", modified))
            }
            SqlCommand::Delete { table_name, where_expr } => {
                let schema = self.storage.load_schema(&table_name)?;
                let rows = self.storage.load_rows(&table_name)?;
                let initial_len = rows.len();

                let mut kept = Vec::with_capacity(rows.len());
                for row in rows {
                    let del = match &where_expr {
                        Some(expr) => eval_expr(expr, &schema, &row)?,
                        None => true,
                    };
                    if !del { kept.push(row); }
                }

                let deleted = initial_len - kept.len();
                self.storage.overwrite_rows(&table_name, &kept)?;
                Ok(format!("{} row(s) deleted successfully.", deleted))
            }
            _ => unreachable!(),
        }
    }
}