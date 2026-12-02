mod ddl_dml;
mod select;

use crate::parser::SqlCommand;
use crate::storage::{DatabaseSnapshot, Storage};

pub struct DatabaseEngine {
    pub(super) storage: Storage,
    tx_snapshot: Option<DatabaseSnapshot>,
}

impl DatabaseEngine {
    pub fn new(data_dir: &str) -> Self {
        Self { storage: Storage::new(data_dir), tx_snapshot: None }
    }

    pub fn in_transaction(&self) -> bool {
        self.tx_snapshot.is_some()
    }

    pub fn execute(&mut self, cmd: SqlCommand) -> Result<String, String> {
        match cmd {
            SqlCommand::Help => Ok(Self::help_text()),
            SqlCommand::Exit => Ok("Goodbye!".to_string()),
            SqlCommand::Begin => {
                if self.tx_snapshot.is_some() {
                    return Err("Transaction already active.".into());
                }
                self.tx_snapshot = Some(self.storage.take_snapshot()?);
                Ok("Transaction started.".into())
            }
            SqlCommand::Commit => {
                if self.tx_snapshot.take().is_none() {
                    return Err("No active transaction to commit.".into());
                }
                Ok("Transaction committed.".into())
            }
            SqlCommand::Rollback => {
                let snap = self
                    .tx_snapshot
                    .take()
                    .ok_or_else(|| "No active transaction to roll back.".to_string())?;
                self.storage.restore_snapshot(snap)?;
                Ok("Transaction rolled back.".into())
            }
            SqlCommand::Explain(inner) => Ok(Self::explain_cmd(&inner)),
            SqlCommand::ShowTables
            | SqlCommand::DescribeTable { .. }
            | SqlCommand::DropTable { .. }
            | SqlCommand::TruncateTable { .. }
            | SqlCommand::AlterTable { .. }
            | SqlCommand::CreateTable { .. }
            | SqlCommand::Insert { .. }
            | SqlCommand::Update { .. }
            | SqlCommand::Delete { .. } => self.exec_ddl_dml(cmd),
            SqlCommand::Select { .. } => self.exec_select(cmd),
        }
    }

    fn explain_cmd(cmd: &SqlCommand) -> String {
        match cmd {
            SqlCommand::Select { table_name, distinct, group_by, order_by, limit, .. } => format!(
                "Query Plan:\n  1. Scan '{}'\n  2. Filter (WHERE)\n  3. Group/Agg ({:?})\n  4. Project (distinct={})\n  5. Sort ({:?})\n  6. Limit ({:?})",
                table_name, group_by, distinct, order_by, limit
            ),
            SqlCommand::Update { table_name, .. } => {
                format!("Query Plan:\n  1. Scan '{}'\n  2. Filter (WHERE)\n  3. Update & rewrite", table_name)
            }
            SqlCommand::Delete { table_name, .. } => {
                format!("Query Plan:\n  1. Scan '{}'\n  2. Filter (WHERE)\n  3. Delete & rewrite", table_name)
            }
            other => format!("Query Plan:\n  Execute {:?}", other),
        }
    }

    fn help_text() -> String {
        "\nAvailable SQL Commands:\n\
         ------------------------------------------------------------------------\n\
         CREATE TABLE [IF NOT EXISTS] name (col TYPE [DEFAULT val], ...);\n\
         ALTER TABLE name ADD COLUMN col TYPE | DROP COLUMN col | RENAME TO new;\n\
         DROP TABLE [IF EXISTS] name;   TRUNCATE [TABLE] name;\n\
         SHOW TABLES;   DESCRIBE name;\n\
         INSERT INTO name [(cols)] VALUES (...), (...);\n\
         SELECT [DISTINCT] cols/aggregates FROM name [WHERE ...] [GROUP BY col]\n\
                [HAVING ...] [ORDER BY col [ASC|DESC]] [LIMIT n [OFFSET m]];\n\
         UPDATE name SET col = val, ... [WHERE ...];\n\
         DELETE FROM name [WHERE ...];\n\
         BEGIN;   COMMIT;   ROLLBACK;   EXPLAIN <query>;   HELP;   EXIT;\n"
            .to_string()
    }
}

pub(super) fn format_table(headers: &[String], rows: &[Vec<String>]) -> String {
    let mut widths: Vec<usize> = headers.iter().map(|h| h.len()).collect();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            if i < widths.len() {
                widths[i] = widths[i].max(cell.len());
            }
        }
    }

    let fmt_line = |cells: &[String]| -> String {
        cells
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{:width$}", c, width = widths.get(i).copied().unwrap_or(0)))
            .collect::<Vec<_>>()
            .join(" | ")
    };

    let header_line = fmt_line(headers);
    let separator = "-".repeat(header_line.len());
    let mut out = format!("{}\n{}\n", header_line, separator);
    for row in rows {
        out.push_str(&format!("{}\n", fmt_line(row)));
    }
    out.push_str(&format!("\n({} rows)", rows.len()));
    out
}