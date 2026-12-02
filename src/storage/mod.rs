mod rows;
mod schema;

use crate::types::{SqlValue, TableSchema};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub struct Storage {
    pub(super) data_dir: String,
}

#[derive(Clone)]
pub struct DatabaseSnapshot {
    pub tables: BTreeMap<String, (TableSchema, Vec<Vec<SqlValue>>)>,
}

impl Storage {
    pub fn new(data_dir: &str) -> Self {
        let _ = fs::create_dir_all(data_dir);
        Self { data_dir: data_dir.to_string() }
    }

    pub(super) fn meta_path(&self, table_name: &str) -> String {
        format!("{}/{}.meta", self.data_dir, table_name)
    }

    pub(super) fn data_path(&self, table_name: &str) -> String {
        format!("{}/{}.data", self.data_dir, table_name)
    }

    pub(super) fn table_exists(&self, table_name: &str) -> bool {
        Path::new(&self.meta_path(table_name)).exists()
    }

    pub fn list_tables(&self) -> Result<Vec<String>, String> {
        let entries = fs::read_dir(&self.data_dir).map_err(|e| e.to_string())?;
        let mut tables = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("meta") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    tables.push(stem.to_string());
                }
            }
        }
        tables.sort();
        Ok(tables)
    }

    pub fn take_snapshot(&self) -> Result<DatabaseSnapshot, String> {
        let mut tables = BTreeMap::new();
        for name in self.list_tables()? {
            let schema = self.load_schema(&name)?;
            let rows = self.load_rows(&name)?;
            tables.insert(name, (schema, rows));
        }
        Ok(DatabaseSnapshot { tables })
    }

    pub fn restore_snapshot(&self, snap: DatabaseSnapshot) -> Result<(), String> {
        for existing in self.list_tables()? {
            let _ = self.drop_table(&existing, true);
        }
        for (name, (schema, rows)) in snap.tables {
            self.create_table(&name, &schema.columns, false)?;
            self.overwrite_rows(&name, &rows)?;
        }
        Ok(())
    }
}