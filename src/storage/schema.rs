use super::Storage;
use crate::types::{Column, DataType, SqlValue, TableSchema};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

impl Storage {
    pub fn create_table(
        &self,
        table_name: &str,
        columns: &[Column],
        if_not_exists: bool,
    ) -> Result<bool, String> {
        if self.table_exists(table_name) {
            return if if_not_exists {
                Ok(false)
            } else {
                Err(format!("Table '{}' already exists.", table_name))
            };
        }
        self.write_schema(table_name, columns)?;
        fs::File::create(self.data_path(table_name)).map_err(|e| e.to_string())?;
        Ok(true)
    }

    fn write_schema(&self, table_name: &str, columns: &[Column]) -> Result<(), String> {
        let mut meta_file =
            fs::File::create(self.meta_path(table_name)).map_err(|e| e.to_string())?;
        for col in columns {
            let def_part = col
                .default_value
                .as_ref()
                .map(|d| d.serialize())
                .unwrap_or_default();
            writeln!(meta_file, "{}|{}|{}", col.name, col.data_type.as_str(), def_part)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn drop_table(&self, table_name: &str, if_exists: bool) -> Result<bool, String> {
        if !self.table_exists(table_name) {
            return if if_exists {
                Ok(false)
            } else {
                Err(format!("Table '{}' does not exist.", table_name))
            };
        }
        fs::remove_file(self.meta_path(table_name)).map_err(|e| e.to_string())?;
        let data_p = self.data_path(table_name);
        if Path::new(&data_p).exists() {
            fs::remove_file(data_p).map_err(|e| e.to_string())?;
        }
        Ok(true)
    }

    pub fn truncate_table(&self, table_name: &str) -> Result<(), String> {
        if !self.table_exists(table_name) {
            return Err(format!("Table '{}' does not exist.", table_name));
        }
        fs::File::create(self.data_path(table_name)).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_column(&self, table_name: &str, col: Column) -> Result<(), String> {
        let mut schema = self.load_schema(table_name)?;
        if schema.column_index(&col.name).is_some() {
            return Err(format!("Column '{}' already exists.", col.name));
        }
        let fill_val = col
            .default_value
            .clone()
            .unwrap_or_else(|| SqlValue::default_for(&col.data_type));
        let mut rows = self.load_rows(table_name)?;
        for r in &mut rows {
            r.push(fill_val.clone());
        }
        schema.columns.push(col);
        self.write_schema(table_name, &schema.columns)?;
        self.overwrite_rows(table_name, &rows)?;
        Ok(())
    }

    pub fn drop_column(&self, table_name: &str, col_name: &str) -> Result<(), String> {
        let mut schema = self.load_schema(table_name)?;
        let idx = schema
            .column_index(col_name)
            .ok_or_else(|| format!("Column '{}' not found.", col_name))?;
        if schema.columns.len() <= 1 {
            return Err("Cannot drop the last column in a table.".into());
        }
        let mut rows = self.load_rows(table_name)?;
        for r in &mut rows {
            if idx < r.len() { r.remove(idx); }
        }
        schema.columns.remove(idx);
        self.write_schema(table_name, &schema.columns)?;
        self.overwrite_rows(table_name, &rows)?;
        Ok(())
    }

    pub fn rename_table(&self, old_name: &str, new_name: &str) -> Result<(), String> {
        if !self.table_exists(old_name) {
            return Err(format!("Table '{}' does not exist.", old_name));
        }
        if self.table_exists(new_name) {
            return Err(format!("Table '{}' already exists.", new_name));
        }
        fs::rename(self.meta_path(old_name), self.meta_path(new_name)).map_err(|e| e.to_string())?;
        let old_data = self.data_path(old_name);
        if Path::new(&old_data).exists() {
            fs::rename(old_data, self.data_path(new_name)).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn load_schema(&self, table_name: &str) -> Result<TableSchema, String> {
        let path = self.meta_path(table_name);
        if !Path::new(&path).exists() {
            return Err(format!("Table '{}' does not exist.", table_name));
        }
        let file = fs::File::open(path).map_err(|e| e.to_string())?;
        let reader = BufReader::new(file);
        let mut columns = Vec::new();

        for line in reader.lines() {
            let line = line.map_err(|e| e.to_string())?;
            let parts: Vec<&str> = line.splitn(3, '|').collect();
            if parts.len() >= 2 {
                let dtype = DataType::from_str(parts[1]).unwrap_or(DataType::Text);
                let default_value = parts
                    .get(2)
                    .filter(|s| !s.is_empty())
                    .map(|s| SqlValue::deserialize(s));
                columns.push(Column {
                    name: parts[0].to_string(),
                    data_type: dtype,
                    default_value,
                });
            }
        }

        Ok(TableSchema { name: table_name.to_string(), columns })
    }
}