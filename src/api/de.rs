use serde::{Deserialize, Deserializer};
use serde_json::Value;

pub fn value_to_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

pub fn value_to_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

pub fn value_to_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|x| x as i64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

pub fn minor_to_major(minor: f64) -> f64 {
    minor / 100.0
}

pub fn s<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(value_to_string(&Value::deserialize(d)?))
}

pub fn os<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let s = value_to_string(&Value::deserialize(d)?);
    Ok((!s.is_empty()).then_some(s))
}

pub fn money<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(value_to_f64(&Value::deserialize(d)?).map_or(0.0, minor_to_major))
}

pub fn of<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    Ok(value_to_f64(&Value::deserialize(d)?))
}

pub fn i<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    Ok(value_to_i64(&Value::deserialize(d)?).unwrap_or(0))
}

pub fn oi<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Ok(value_to_i64(&Value::deserialize(d)?))
}

pub fn b<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Bool(b) => b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => matches!(s.as_str(), "true" | "1" | "yes"),
        _ => false,
    })
}

pub fn vs<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Array(a) => a.iter().map(value_to_string).filter(|s| !s.is_empty()).collect(),
        Value::Null => Vec::new(),
        other => {
            let s = value_to_string(&other);
            if s.is_empty() { Vec::new() } else { vec![s] }
        }
    })
}

pub fn vec<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;
    use serde_json::json;

    use super::*;

    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct All {
        #[serde(deserialize_with = "s")]
        s: String,
        #[serde(deserialize_with = "os")]
        os: Option<String>,
        #[serde(deserialize_with = "money")]
        money: f64,
        #[serde(deserialize_with = "of")]
        of: Option<f64>,
        #[serde(deserialize_with = "i")]
        i: i64,
        #[serde(deserialize_with = "oi")]
        oi: Option<i64>,
        #[serde(deserialize_with = "b")]
        b: bool,
        #[serde(deserialize_with = "vs")]
        vs: Vec<String>,
    }

    fn parse(v: serde_json::Value) -> All {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn values_to_strings() {
        assert_eq!(value_to_string(&json!(null)), "");
        assert_eq!(value_to_string(&json!(true)), "true");
        assert_eq!(value_to_string(&json!(1.5)), "1.5");
        assert_eq!(value_to_string(&json!([1])), "[1]");
        assert_eq!(value_to_i64(&json!(2.9)), Some(2));
        assert_eq!(value_to_i64(&json!(" 7 ")), Some(7));
        assert_eq!(value_to_i64(&json!([])), None);
        assert_eq!(value_to_f64(&json!(false)), None);
    }

    #[test]
    fn lenient_fields() {
        let a = parse(json!({
            "s": 5, "os": "", "money": "1050", "of": "2.5", "i": "12", "oi": null, "b": "yes", "vs": "one"
        }));
        assert_eq!(a.s, "5");
        assert!(a.os.is_none());
        assert!((a.money - 10.5).abs() < 1e-9);
        assert_eq!(a.of, Some(2.5));
        assert_eq!(a.i, 12);
        assert!(a.oi.is_none());
        assert!(a.b);
        assert_eq!(a.vs, vec!["one"]);

        let a = parse(json!({"os": 3, "money": null, "i": "x", "oi": "4", "b": 0, "vs": ["a", null, 2]}));
        assert_eq!(a.os.as_deref(), Some("3"));
        assert!(a.money.abs() < f64::EPSILON);
        assert_eq!(a.i, 0);
        assert_eq!(a.oi, Some(4));
        assert!(!a.b);
        assert_eq!(a.vs, vec!["a", "2"]);

        let a = parse(json!({"b": null, "vs": null}));
        assert!(!a.b);
        assert!(a.vs.is_empty());
        assert!(parse(json!({"vs": ""})).vs.is_empty());
        assert!(parse(json!({"b": 2})).b);
    }
}
