# MiniSQL Engine in Rust

A lightweight, disk-backed, zero-dependency custom SQL database engine built from scratch in Rust.

It features a modular lexer and recursive-descent parser, expression and aggregate evaluation, DDL/DML/query execution, binary (`BLOB`) storage support, snapshot-based transactions, persistent file modifications on disk, and an interactive multi-line REPL shell.

Data is stored inside the project directory (`./data/`) for demonstration purposes so you can easily inspect the generated `.meta` and `.data` files. In a real-world application, data files would be stored in a dedicated data directory outside the source tree.

## Features

* **Zero Third-Party Dependencies**: Built exclusively with the Rust standard library (`std`).

* **Disk Persistence**: Stores table schemas (`.meta`) and serialized records (`.data`) locally in a `./data/` folder.

* **DDL, DML & Query Support**: Execute `CREATE TABLE` (`IF NOT EXISTS`, `DEFAULT`), `ALTER TABLE` (`ADD COLUMN`, `DROP COLUMN`, `RENAME TO`), `DROP TABLE` (`IF EXISTS`), `TRUNCATE`, `SHOW TABLES`, `DESCRIBE`, multi-row `INSERT`, `SELECT` (`DISTINCT`, `WHERE`, `GROUP BY`, `HAVING`, `ORDER BY`, `LIMIT`/`OFFSET`, aggregates), `UPDATE`, and `DELETE`.

* **Binary Storage (`BLOB`)**: Store binary data or files inside `BLOB` columns using transparent hex serialization.

* **Transactions & Utilities**: Supports `BEGIN`, `COMMIT`, `ROLLBACK` (via database snapshots), `EXPLAIN`, `HELP`, and `EXIT`/`QUIT`.

* **Interactive CLI REPL**: Execute single- or multi-line SQL commands live in a terminal session with a `[TX]` prompt indicator during active transactions.

## How Data Is Stored on Disk

`DatabaseEngine::new("./data")` initializes `Storage` at `./data/` (creating the directory automatically if it does not exist). Each table is represented by two files inside that directory:

```
./data/
├── <table_name>.meta   # Column definitions, types, and serialized default values
└── <table_name>.data   # One serialized row per line, with comma-separated fields
```

### Schema Files (`./data/<table>.meta`)

* Written line by line—one line per column—using pipe-delimited fields: `column_name|DATA_TYPE|serialized_default`.
* `serialized_default` uses the same value encoding as row data and is left empty when a column has no `DEFAULT`.
* Schema changes such as `ALTER TABLE ... ADD COLUMN` or `DROP COLUMN` rewrite `.meta` and update existing rows in `.data` to match; `RENAME TO` renames both `.meta` and `.data` on disk.
* `SHOW TABLES` discovers tables by scanning `./data/` for `.meta` file stems.

### Row Data Files (`./data/<table>.data`)

* Each row is written on its own line as comma-separated field values (`field1,field2,...`), with empty files representing zero rows (as after `CREATE TABLE` or `TRUNCATE`).
* Each `SqlValue` is tagged and encoded into text before writing:
  * `INT:<n>` for integers (`i64`)
  * `FLOAT:<bits>` for floating-point numbers (`f64` stored via `to_bits()` / `from_bits()`)
  * `TEXT:<hex>` for UTF-8 strings hex-encoded from raw bytes
  * `BOOL:<true|false>` for booleans
  * `BLOB:<hex>` for raw byte vectors hex-encoded (including files read when a string literal points to an existing file path during `INSERT`)
  * `NULL:` for null values
* `INSERT` appends new lines to `.data`, while `UPDATE`, `DELETE`, and column alterations rewrite `.data` with the updated rows.
* During `BEGIN`, a `DatabaseSnapshot` copies schemas and rows across tables in memory so `ROLLBACK` can restore them if needed.

## File Structure

```
src/
├── main.rs          # Interactive REPL loop, multi-line statement buffering, and [TX] prompt
├── types.rs         # DataType, SqlValue, Column, TableSchema, CompareOp, LIKE & hex helpers
├── lexer.rs         # SQL tokenizer (Token enum and tokenize function)
├── expr.rs          # Predicate evaluation (eval_expr) and aggregate functions (eval_aggregate)
├── parser/
│   ├── mod.rs       # AST definitions, parse_sql entry point, and token cursor helpers
│   ├── ddl.rs       # Parsing for CREATE, DROP, ALTER, TRUNCATE, SHOW TABLES, and DESCRIBE
│   ├── dml.rs       # Parsing for INSERT, UPDATE, and DELETE
│   └── select.rs    # Parsing for SELECT projections, WHERE/HAVING expressions, GROUP BY, ORDER BY, LIMIT/OFFSET
├── storage/
│   ├── mod.rs       # Storage directory handling, table listing, and snapshot/restore for transactions
│   ├── schema.rs    # .meta schema serialization/deserialization and schema-level operations
│   └── rows.rs      # .data row append, load, and overwrite operations
└── engine/
    ├── mod.rs       # DatabaseEngine dispatch, transactions, EXPLAIN, HELP, and table formatting
    ├── ddl_dml.rs   # Execution logic for DDL statements, INSERT, UPDATE, and DELETE
    └── select.rs    # Execution logic for filtering, grouping, aggregates, HAVING, sorting, DISTINCT, and pagination

```

### What Each File Does

* **`src/main.rs`**: Starts the REPL, reads input lines, buffers multi-line statements until `;`, dispatches parsed commands to `DatabaseEngine`, and shows `[TX]` when inside a transaction.

* **`src/types.rs`**: Defines core column and value types (`Int`, `Float`, `Text`, `Bool`, `Blob`, `Null`), value coercion, comparison/ordering, serialization/deserialization, `LIKE` wildcard matching, and hex encoding/decoding.

* **`src/lexer.rs`**: Converts raw SQL text into a stream of `Token` values, handling identifiers, keywords, quoted strings (including escaped quotes), positive/negative integers and floats, punctuation, and comparison operators.

* **`src/expr.rs`**: Evaluates boolean filter expressions (`=`, `!=`, `<`, `<=`, `>`, `>=`, `AND`, `OR`, `NOT`, `IS [NOT] NULL`, `[NOT] LIKE`, `[NOT] BETWEEN`, `[NOT] IN`) and computes aggregates (`COUNT`, `SUM`, `AVG`, `MIN`, `MAX`).

* **`src/parser/mod.rs`**: Declares the AST types (`SqlCommand`, `Expr`, `SelectItem`, `AlterTableAction`, `InsertVal`) and provides shared parsing helpers on `Parser`.

* **`src/parser/ddl.rs`**: Parses schema and catalog commands (`CREATE TABLE`, `DROP TABLE`, `ALTER TABLE`, `TRUNCATE`, `SHOW TABLES`, `DESCRIBE`).

* **`src/parser/dml.rs`**: Parses row-mutating statements (`INSERT INTO ... VALUES ...`, `UPDATE ... SET ...`, `DELETE FROM ...`), including `DEFAULT` values and file-backed `BLOB` literals.

* **`src/parser/select.rs`**: Parses `SELECT` queries, column/aggregate aliases, boolean expression precedence, `GROUP BY`, `HAVING`, `ORDER BY`, `LIMIT`, and `OFFSET`.

* **`src/storage/mod.rs`**: Manages the data directory path, lists existing tables from `.meta` files, and captures or restores `DatabaseSnapshot` state for transactions.

* **`src/storage/schema.rs`**: Reads and writes `.meta` schema files and implements `create_table`, `drop_table`, `truncate_table`, `add_column`, `drop_column`, and `rename_table`.

* **`src/storage/rows.rs`**: Handles reading rows from `.data` files, appending new rows, and rewriting row data after updates, deletes, or column changes.

* **`src/engine/mod.rs`**: Coordinates `DatabaseEngine` execution, transaction commands (`BEGIN`, `COMMIT`, `ROLLBACK`), `EXPLAIN` plans, `HELP` output, and ASCII table formatting.

* **`src/engine/ddl_dml.rs`**: Executes DDL statements and row mutations (`INSERT`, `UPDATE`, `DELETE`) with type coercion, defaults, and `WHERE` filtering.

* **`src/engine/select.rs`**: Runs `SELECT` pipelines across `WHERE`, `GROUP BY`/aggregates, `HAVING`, `ORDER BY`, `DISTINCT`, `OFFSET`, and `LIMIT`.

## Getting Started

### Prerequisites

Make sure you have Rust and Cargo installed:

```
rustc --version
cargo --version

```

### Build and Run

From the project root, compile and launch the REPL:

```
cargo check
cargo run

```