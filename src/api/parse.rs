use serde_json::Value;

use super::{de, models::Choice};

pub const TERMS: [&str; 9] =
    ["hour", "half_day", "day", "week", "month", "quarter_year", "half_year", "year", "eternal"];

pub fn term_order(term: &str) -> usize {
    TERMS.iter().position(|t| *t == term).unwrap_or(TERMS.len())
}

pub fn series(v: &Value) -> Vec<f64> {
    match v {
        Value::Array(a) => a.iter().filter_map(point).collect(),
        _ => Vec::new(),
    }
}

fn point(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let s = s.trim();
            s.parse().ok().or_else(|| {
                serde_json::from_str::<Value>(s)
                    .ok()
                    .filter(|j| !j.is_string())
                    .and_then(|j| point(&j))
                    .or_else(|| s.rsplit([',', ';', ' ']).next().and_then(|p| p.trim().parse().ok()))
            })
        }
        Value::Array(a) => a.last().and_then(point),
        Value::Object(o) => ["value", "y", "v", "avg"].iter().find_map(|k| o.get(*k).and_then(point)),
        _ => None,
    }
}

pub fn choices(v: &Value) -> Vec<Choice> {
    let root = v.get("items").or_else(|| v.get("data")).unwrap_or(v);
    let mut out = Vec::new();
    walk(root, "", &mut out);
    out
}

fn walk(v: &Value, prefix: &str, out: &mut Vec<Choice>) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| walk(x, prefix, out)),
        Value::String(s) => out.push(Choice::new(s.clone(), format!("{prefix}{s}"))),
        Value::Object(o) => {
            let pick =
                |keys: &[&str]| keys.iter().filter_map(|k| o.get(*k)).map(de::value_to_string).find(|s| !s.is_empty());
            let label = pick(&["name", "title", "label", "slug"]);
            let children =
                ["items", "versions", "children", "list"].iter().find_map(|k| o.get(*k).filter(|c| c.is_array()));
            if let Some(children) = children {
                let p = label.map_or_else(|| prefix.to_string(), |l| format!("{prefix}{l} "));
                walk(children, &p, out);
            } else if let Some(value) = pick(&["slug", "id", "value", "name"]) {
                let label = label.unwrap_or_else(|| value.clone());
                out.push(Choice::new(value, format!("{prefix}{label}")));
            }
        }
        _ => {}
    }
}

pub fn prices(v: &Value) -> Vec<(String, f64)> {
    let map = v.get("prices").unwrap_or(v);
    let mut out: Vec<(String, f64)> = map
        .as_object()
        .map(|o| {
            o.iter().filter_map(|(k, v)| de::value_to_f64(v).map(|p| (k.clone(), de::minor_to_major(p)))).collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|(term, _)| term_order(term));
    out
}

pub fn categories(v: &Value) -> Vec<Choice> {
    let items = match v.get("items").unwrap_or(v) {
        Value::Array(a) => a.clone(),
        o @ Value::Object(_) => vec![o.clone()],
        _ => Vec::new(),
    };
    items
        .iter()
        .filter(|c| c.get("isAvailable").and_then(Value::as_bool).unwrap_or(true))
        .filter_map(|c| {
            let id = c.get("id").map(de::value_to_string).filter(|s| !s.is_empty())?;
            let name = c.get("name").map(de::value_to_string).unwrap_or_default();
            Some(Choice::new(id, name))
        })
        .collect()
}

pub fn price(v: &Value) -> Option<f64> {
    let found = de::value_to_f64(v).or_else(|| {
        ["price", "amount", "total", "monthPrice"].iter().find_map(|k| v.get(*k).and_then(de::value_to_f64))
    });
    found.map(de::minor_to_major)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn series_formats() {
        assert_eq!(series(&json!([1, "2.5", [0, 3], {"value": 4}, {"y": "5"}, null])), vec![1.0, 2.5, 3.0, 4.0, 5.0]);
        assert_eq!(series(&json!(["1700000000,12.5", "[1700000060, 13]", "ts 7"])), vec![12.5, 13.0, 7.0]);
        assert!(series(&json!(null)).is_empty());
        assert!(series(&json!(["abc", {"other": 1}])).is_empty());
    }

    #[test]
    fn choices_flat_and_grouped() {
        let v = json!({"items": [
            {"slug": "ubuntu-24.04", "name": "Ubuntu 24.04"},
            {"name": "Debian", "versions": [{"id": 12, "name": "12"}]},
            {"items": [{"value": "x"}]},
            "alpine",
            {"title": "no value"},
            7
        ]});
        assert_eq!(
            choices(&v),
            vec![
                Choice::new("ubuntu-24.04", "Ubuntu 24.04"),
                Choice::new("12", "Debian 12"),
                Choice::new("x", "x"),
                Choice::new("alpine", "alpine"),
            ]
        );
        assert_eq!(choices(&json!({"data": [{"id": 1}]})), vec![Choice::new("1", "1")]);
        assert!(choices(&json!(null)).is_empty());
    }

    #[test]
    fn prices_in_major_units_sorted() {
        let v = json!({"prices": {"year": 475200, "month": 45000, "hour": "100", "custom": 1, "bad": "x"}});
        let p = prices(&v);
        assert_eq!(p[0], ("hour".to_string(), 1.0));
        assert_eq!(p[1], ("month".to_string(), 450.0));
        assert_eq!(p[2], ("year".to_string(), 4752.0));
        assert_eq!(p[3].0, "custom");
        assert_eq!(p.len(), 4);
        assert!(prices(&json!(null)).is_empty());
    }

    #[test]
    fn term_sorting() {
        let mut v = vec!["year", "month", "zzz", "hour"];
        v.sort_by_key(|t| term_order(t));
        assert_eq!(v, vec!["hour", "month", "year", "zzz"]);
    }
}
