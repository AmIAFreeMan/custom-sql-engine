use super::Storage;
use crate::types::SqlValue;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

impl Storage {
    pub fn append_row(&self, table_name: &str, row: &[SqlValue]) -> Result<(), String> {
        let serialized: Vec<String> = row.iter().map(|v| v.serialize()).collect();
        let line = serialized.join(",") + "\n";

        let mut file = OpenOptions::new()
            .append(true)
            .open(self.data_path(table_name))
            .map_err(|e| e.to_string())?;
        file.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn load_rows(&self, table_name: &str) -> Result<Vec<Vec<SqlValue>>, String> {
        let path = self.data_path(table_name);
        if !Path::new(&path).exists() {
            return Err(format!("Data file for '{}' not found.", table_name));
        }

        let file = fs::File::open(path).map_err(|e| e.to_string())?;
        let reader = BufReader::new(file);
        let mut rows = Vec::new();

        for line in reader.lines() {
            let line = line.map_err(|e| e.to_string())?;
            if line.trim().is_empty() { continue; }
            let row = line.split(',').map(SqlValue::deserialize).collect();
            rows.push(row);
        }

        Ok(rows)
    }

    pub fn overwrite_rows(&self, table_name: &str, rows: &[Vec<SqlValue>]) -> Result<(), String> {
        let mut file = fs::File::create(self.data_path(table_name)).map_err(|e| e.to_string())?;
        for row in rows {
            let line: Vec<String> = row.iter().map(|v| v.serialize()).collect();
            writeln!(file, "{}", line.join(",")).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}