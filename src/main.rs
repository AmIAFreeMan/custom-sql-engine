mod engine;
mod expr;
mod lexer;
mod parser;
mod storage;
mod types;

use engine::DatabaseEngine;
use parser::{parse_sql, SqlCommand};
use std::io::{self, BufRead, Write};

fn main() {
    println!("==================================================");
    println!("       Welcome to MiniSQL Engine in Rust!         ");
    println!("==================================================");
    println!("Type 'HELP;' to see available commands or 'EXIT;'.\n");

    let mut engine = DatabaseEngine::new("./data");
    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let mut query_buf = String::new();
    let mut should_exit = false;

    while !should_exit {
        if query_buf.is_empty() {
            if engine.in_transaction() {
                print!("minisql [TX]> ");
            } else {
                print!("minisql> ");
            }
        } else {
            print!("      ...> ");
        }
        io::stdout().flush().unwrap();

        let mut input = String::new();
        if reader.read_line(&mut input).is_err() {
            println!("Error reading input.");
            break;
        }

        let trimmed = input.trim();
        if query_buf.is_empty() && trimmed.is_empty() {
            continue;
        }

        if !query_buf.is_empty() {
            query_buf.push(' ');
        }
        query_buf.push_str(trimmed);

        // Process every complete statement terminated by ';' in order
        while let Some(semi_idx) = query_buf.find(';') {
            let stmt = query_buf[..=semi_idx].trim().to_string();
            query_buf = query_buf[semi_idx + 1..].trim_start().to_string();

            if stmt == ";" || stmt.is_empty() {
                continue;
            }

            if run_statement(&mut engine, &stmt) {
                should_exit = true;
                break;
            }
        }

        if should_exit {
            break;
        }

        // Allow EXIT / QUIT even without a trailing semicolon
        let rem_upper = query_buf.trim().to_uppercase();
        if rem_upper == "EXIT" || rem_upper == "QUIT" {
            let stmt = query_buf.trim().to_string();
            query_buf.clear();
            if run_statement(&mut engine, &stmt) {
                break;
            }
        }
    }
}

fn run_statement(engine: &mut DatabaseEngine, stmt: &str) -> bool {
    match parse_sql(stmt) {
        Ok(SqlCommand::Exit) => {
            println!("Goodbye!");
            true
        }
        Ok(cmd) => {
            match engine.execute(cmd) {
                Ok(result) => println!("{}\n", result),
                Err(err) => println!("Error: {}\n", err),
            }
            false
        }
        Err(e) => {
            println!("Syntax Error: {}\n", e);
            false
        }
    }
}