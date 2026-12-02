use std::cmp::Ordering;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum DataType {
    Int,
    Float,
    Text,
    Bool,
    Blob,
}

impl DataType {
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_uppercase().as_str() {
            "INT" | "INTEGER" => Some(DataType::Int),
            "FLOAT" | "DOUBLE" | "REAL" => Some(DataType::Float),
            "TEXT" | "VARCHAR" | "STRING" => Some(DataType::Text),
            "BOOL" | "BOOLEAN" => Some(DataType::Bool),
            "BLOB" | "BYTES" => Some(DataType::Blob),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            DataType::Int => "INT",
            DataType::Float => "FLOAT",
            DataType::Text => "TEXT",
            DataType::Bool => "BOOL",
            DataType::Blob => "BLOB",
        }
    }
}

#[derive(Debug, Clone)]
pub enum SqlValue {
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
    Blob(Vec<u8>),
    Null,
}

impl PartialEq for SqlValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (SqlValue::Null, SqlValue::Null) => true,
            (SqlValue::Int(a), SqlValue::Int(b)) => a == b,
            (SqlValue::Float(a), SqlValue::Float(b)) => (a - b).abs() < f64::EPSILON,
            (SqlValue::Int(a), SqlValue::Float(b)) => (*a as f64 - b).abs() < f64::EPSILON,
            (SqlValue::Float(a), SqlValue::Int(b)) => (a - *b as f64).abs() < f64::EPSILON,
            (SqlValue::Text(a), SqlValue::Text(b)) => a == b,
            (SqlValue::Bool(a), SqlValue::Bool(b)) => a == b,
            (SqlValue::Blob(a), SqlValue::Blob(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for SqlValue {}

impl SqlValue {
    pub fn default_for(dtype: &DataType) -> Self {
        match dtype {
            DataType::Int => SqlValue::Int(0),
            DataType::Float => SqlValue::Float(0.0),
            DataType::Text => SqlValue::Text(String::new()),
            DataType::Bool => SqlValue::Bool(false),
            DataType::Blob => SqlValue::Blob(Vec::new()),
        }
    }

    pub fn coerce_to(&self, dtype: &DataType) -> Result<SqlValue, String> {
        if matches!(self, SqlValue::Null) {
            return Ok(SqlValue::Null);
        }
        match (dtype, self) {
            (DataType::Int, SqlValue::Int(n)) => Ok(SqlValue::Int(*n)),
            (DataType::Int, SqlValue::Float(f)) => Ok(SqlValue::Int(*f as i64)),
            (DataType::Int, SqlValue::Text(s)) => s
                .trim()
                .parse::<i64>()
                .map(SqlValue::Int)
                .map_err(|_| format!("Cannot convert '{}' to INT", s)),
            (DataType::Float, SqlValue::Float(f)) => Ok(SqlValue::Float(*f)),
            (DataType::Float, SqlValue::Int(n)) => Ok(SqlValue::Float(*n as f64)),
            (DataType::Float, SqlValue::Text(s)) => s
                .trim()
                .parse::<f64>()
                .map(SqlValue::Float)
                .map_err(|_| format!("Cannot convert '{}' to FLOAT", s)),
            (DataType::Text, v) => Ok(SqlValue::Text(v.to_string())),
            (DataType::Bool, SqlValue::Bool(b)) => Ok(SqlValue::Bool(*b)),
            (DataType::Bool, SqlValue::Int(n)) => Ok(SqlValue::Bool(*n != 0)),
            (DataType::Bool, SqlValue::Text(s)) => match s.to_lowercase().as_str() {
                "true" | "1" | "yes" => Ok(SqlValue::Bool(true)),
                "false" | "0" | "no" => Ok(SqlValue::Bool(false)),
                _ => Err(format!("Cannot convert '{}' to BOOL", s)),
            },
            (DataType::Blob, SqlValue::Blob(b)) => Ok(SqlValue::Blob(b.clone())),
            (DataType::Blob, SqlValue::Text(s)) => Ok(SqlValue::Blob(s.as_bytes().to_vec())),
            _ => Err(format!(
                "Type mismatch: cannot store {} in {}",
                self,
                dtype.as_str()
            )),
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            SqlValue::Int(n) => Some(*n as f64),
            SqlValue::Float(f) => Some(*f),
            _ => None,
        }
    }

    pub fn serialize(&self) -> String {
        match self {
            SqlValue::Int(n) => format!("INT:{}", n),
            SqlValue::Float(f) => format!("FLOAT:{}", f.to_bits()),
            SqlValue::Text(t) => format!("TEXT:{}", hex_encode(t.as_bytes())),
            SqlValue::Bool(b) => format!("BOOL:{}", b),
            SqlValue::Blob(b) => format!("BLOB:{}", hex_encode(b)),
            SqlValue::Null => "NULL:".to_string(),
        }
    }

    pub fn deserialize(s: &str) -> Self {
        let parts: Vec<&str> = s.splitn(2, ':').collect();
        if parts.len() < 2 {
            return SqlValue::Null;
        }
        match parts[0] {
            "INT" => parts[1].parse().map(SqlValue::Int).unwrap_or(SqlValue::Null),
            "FLOAT" => parts[1]
                .parse::<u64>()
                .map(|bits| SqlValue::Float(f64::from_bits(bits)))
                .unwrap_or(SqlValue::Null),
            "TEXT" => {
                let bytes = hex_decode(parts[1]);
                SqlValue::Text(String::from_utf8_lossy(&bytes).into_owned())
            }
            "BOOL" => match parts[1] {
                "true" => SqlValue::Bool(true),
                "false" => SqlValue::Bool(false),
                _ => SqlValue::Null,
            },
            "BLOB" => SqlValue::Blob(hex_decode(parts[1])),
            _ => SqlValue::Null,
        }
    }

    pub fn compare_op(&self, op: CompareOp, other: &SqlValue) -> bool {
        if matches!(self, SqlValue::Null) || matches!(other, SqlValue::Null) {
            return matches!(op, CompareOp::Eq) && self == other;
        }
        match op {
            CompareOp::Eq => self == other,
            CompareOp::Ne => self != other,
            CompareOp::Lt => self.cmp(other) == Ordering::Less,
            CompareOp::Gt => self.cmp(other) == Ordering::Greater,
            CompareOp::Le => self.cmp(other) != Ordering::Greater,
            CompareOp::Ge => self.cmp(other) != Ordering::Less,
        }
    }
}

impl Ord for SqlValue {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (SqlValue::Null, SqlValue::Null) => Ordering::Equal,
            (SqlValue::Null, _) => Ordering::Less,
            (_, SqlValue::Null) => Ordering::Greater,
            (SqlValue::Int(a), SqlValue::Int(b)) => a.cmp(b),
            (SqlValue::Float(a), SqlValue::Float(b)) => a.partial_cmp(b).unwrap_or(Ordering::Equal),
            (SqlValue::Int(a), SqlValue::Float(b)) => {
                (*a as f64).partial_cmp(b).unwrap_or(Ordering::Equal)
            }
            (SqlValue::Float(a), SqlValue::Int(b)) => {
                a.partial_cmp(&(*b as f64)).unwrap_or(Ordering::Equal)
            }
            (SqlValue::Text(a), SqlValue::Text(b)) => a.cmp(b),
            (SqlValue::Bool(a), SqlValue::Bool(b)) => a.cmp(b),
            (SqlValue::Blob(a), SqlValue::Blob(b)) => a.cmp(b),
            (a, b) => a.to_string().cmp(&b.to_string()),
        }
    }
}

impl PartialOrd for SqlValue {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for SqlValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SqlValue::Int(n) => write!(f, "{}", n),
            SqlValue::Float(v) => write!(f, "{}", v),
            SqlValue::Text(t) => write!(f, "{}", t),
            SqlValue::Bool(b) => write!(f, "{}", b),
            SqlValue::Blob(b) => write!(f, "[BLOB: {} bytes]", b.len()),
            SqlValue::Null => write!(f, "NULL"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CompareOp {
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

#[derive(Debug, Clone)]
pub struct Column {
    pub name: String,
    pub data_type: DataType,
    pub default_value: Option<SqlValue>,
}

#[derive(Debug, Clone)]
pub struct TableSchema {
    pub name: String,
    pub columns: Vec<Column>,
}

impl TableSchema {
    pub fn column_index(&self, col_name: &str) -> Option<usize> {
        self.columns
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(col_name))
    }
}

pub fn like_match(text: &str, pattern: &str) -> bool {
    let t_chars: Vec<char> = text.chars().collect();
    let p_chars: Vec<char> = pattern.chars().collect();
    let (mut ti, mut pi) = (0, 0);
    let (mut star_pi, mut star_ti) = (None, 0);

    while ti < t_chars.len() {
        if pi < p_chars.len() && (p_chars[pi] == '_' || p_chars[pi] == t_chars[ti]) {
            ti += 1;
            pi += 1;
        } else if pi < p_chars.len() && p_chars[pi] == '%' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }

    while pi < p_chars.len() && p_chars[pi] == '%' {
        pi += 1;
    }

    pi == p_chars.len()
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn hex_decode(s: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i + 1 < chars.len() {
        let hex_str: String = chars[i..=i + 1].iter().collect();
        if let Ok(byte) = u8::from_str_radix(&hex_str, 16) {
            bytes.push(byte);
        }
        i += 2;
    }
    bytes
}