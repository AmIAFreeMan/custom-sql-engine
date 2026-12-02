#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Word(String),
    Number(i64),
    Float(f64),
    StringLiteral(String),
    LParen,
    RParen,
    Comma,
    Star,
    Semi,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

pub fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();

    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }

        match ch {
            '(' => {
                chars.next();
                tokens.push(Token::LParen);
            }
            ')' => {
                chars.next();
                tokens.push(Token::RParen);
            }
            ',' => {
                chars.next();
                tokens.push(Token::Comma);
            }
            '*' => {
                chars.next();
                tokens.push(Token::Star);
            }
            ';' => {
                chars.next();
                tokens.push(Token::Semi);
            }
            '=' => {
                chars.next();
                tokens.push(Token::Eq);
            }
            '!' => {
                chars.next();
                if chars.peek() == Some(&'=') {
                    chars.next();
                    tokens.push(Token::Ne);
                } else {
                    return Err("Unexpected '!' (did you mean '!=')?".into());
                }
            }
            '<' => {
                chars.next();
                match chars.peek() {
                    Some(&'=') => {
                        chars.next();
                        tokens.push(Token::Le);
                    }
                    Some(&'>') => {
                        chars.next();
                        tokens.push(Token::Ne);
                    }
                    _ => tokens.push(Token::Lt),
                }
            }
            '>' => {
                chars.next();
                if chars.peek() == Some(&'=') {
                    chars.next();
                    tokens.push(Token::Ge);
                } else {
                    tokens.push(Token::Gt);
                }
            }
            '\'' | '"' => {
                let quote = chars.next().unwrap();
                let mut s = String::new();
                let mut closed = false;
                while let Some(c) = chars.next() {
                    if c == quote {
                        if matches!(chars.peek(), Some('e') | Some('E')) {
                            chars.next();
                            s.push(quote);
                        } else {
                            closed = true;
                            break;
                        }
                    } else {
                        s.push(c);
                    }
                }
                if !closed {
                    return Err("Unterminated quoted string".into());
                }
                tokens.push(Token::StringLiteral(s));
            }
            c if c.is_ascii_digit()
                || (c == '-' && tokens.last().map_or(true, is_value_boundary)) =>
            {
                let mut num_str = String::new();
                let mut is_float = false;
                num_str.push(chars.next().unwrap());

                while let Some(&d) = chars.peek() {
                    if d.is_ascii_digit() {
                        num_str.push(chars.next().unwrap());
                    } else if d == '.' && !is_float {
                        is_float = true;
                        num_str.push(chars.next().unwrap());
                    } else {
                        break;
                    }
                }

                if is_float {
                    let f = num_str
                        .parse::<f64>()
                        .map_err(|_| format!("Invalid float: {}", num_str))?;
                    tokens.push(Token::Float(f));
                } else {
                    let n = num_str
                        .parse::<i64>()
                        .map_err(|_| format!("Invalid integer: {}", num_str))?;
                    tokens.push(Token::Number(n));
                }
            }
            c if c.is_alphanumeric() || matches!(c, '_' | '/' | '\\' | '-') => {
                let mut word = String::new();
                while let Some(&w) = chars.peek() {
                    if w.is_alphanumeric() || matches!(w, '_' | '/' | '\\' | '-') {
                        word.push(chars.next().unwrap());
                    } else {
                        break;
                    }
                }
                tokens.push(Token::Word(word));
            }
            other => return Err(format!("Unexpected character '{}'", other)),
        }
    }

    Ok(tokens)
}

fn is_value_boundary(prev: &Token) -> bool {
    match prev {
        Token::LParen
        | Token::Comma
        | Token::Eq
        | Token::Ne
        | Token::Lt
        | Token::Gt
        | Token::Le
        | Token::Ge => true,
        Token::Word(w) => matches!(
            w.to_uppercase().as_str(),
            "BETWEEN" | "AND" | "OR" | "NOT"
        ),
        _ => false,
    }
}