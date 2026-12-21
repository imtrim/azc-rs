use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::api::models::Choice;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Secret,
    Area,
    Number,
    Select,
    Toggle,
    Checks,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub key: &'static str,
    pub label: String,
    pub kind: FieldKind,
    pub value: String,
    pub options: Vec<Choice>,
    pub idx: usize,
    pub checks: Vec<bool>,
    pub sub: usize,
    pub required: bool,
    pub hint: Option<String>,
    pub reveal: bool,
    pub len: Option<(usize, usize)>,
}

impl Field {
    fn base(key: &'static str, label: impl Into<String>, kind: FieldKind) -> Self {
        Self {
            key,
            label: label.into(),
            kind,
            value: String::new(),
            options: Vec::new(),
            idx: 0,
            checks: Vec::new(),
            sub: 0,
            required: false,
            hint: None,
            reveal: false,
            len: None,
        }
    }

    pub const fn len(mut self, min: usize, max: usize) -> Self {
        self.len = Some((min, max));
        self
    }

    pub fn text(key: &'static str, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self { value: value.into(), ..Self::base(key, label, FieldKind::Text) }
    }

    pub fn secret(key: &'static str, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self { value: value.into(), ..Self::base(key, label, FieldKind::Secret) }
    }

    pub fn area(key: &'static str, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self { value: value.into(), ..Self::base(key, label, FieldKind::Area) }
    }

    pub fn number(key: &'static str, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self { value: value.into(), ..Self::base(key, label, FieldKind::Number) }
    }

    pub fn select(key: &'static str, label: impl Into<String>, options: Vec<Choice>, idx: usize) -> Self {
        let idx = idx.min(options.len().saturating_sub(1));
        Self { options, idx, ..Self::base(key, label, FieldKind::Select) }
    }

    pub fn toggle(key: &'static str, label: impl Into<String>, on: bool) -> Self {
        Self { checks: vec![on], ..Self::base(key, label, FieldKind::Toggle) }
    }

    pub fn checks(key: &'static str, label: impl Into<String>, options: Vec<Choice>, checks: Vec<bool>) -> Self {
        let mut checks = checks;
        checks.resize(options.len(), false);
        Self { options, checks, ..Self::base(key, label, FieldKind::Checks) }
    }

    #[must_use]
    pub const fn req(mut self) -> Self {
        self.required = true;
        self
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn get(&self) -> String {
        match self.kind {
            FieldKind::Select => self.options.get(self.idx).map(|o| o.value.clone()).unwrap_or_default(),
            FieldKind::Toggle => self.on().to_string(),
            FieldKind::Checks => self
                .options
                .iter()
                .zip(&self.checks)
                .filter(|(_, c)| **c)
                .map(|(o, _)| o.value.clone())
                .collect::<Vec<_>>()
                .join(","),
            _ => self.value.trim().to_string(),
        }
    }

    pub fn on(&self) -> bool {
        self.checks.first().copied().unwrap_or(false)
    }

    pub fn is_empty(&self) -> bool {
        match self.kind {
            FieldKind::Select => self.options.is_empty(),
            FieldKind::Toggle | FieldKind::Checks => false,
            _ => self.value.trim().is_empty(),
        }
    }

    pub fn body_height(&self) -> u16 {
        match self.kind {
            FieldKind::Area => 5,
            FieldKind::Checks => (self.options.len().clamp(1, 6)) as u16,
            _ => 1,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Form<K> {
    pub title: String,
    pub kind: K,
    pub fields: Vec<Field>,
    pub cursor: usize,
    pub error: Option<String>,
    pub submit_label: String,
}

pub enum FormEvent {
    None,
    Submit,
    Cancel,
}

impl<K> Form<K> {
    pub fn new(title: impl Into<String>, kind: K, fields: Vec<Field>) -> Self {
        Self { title: title.into(), kind, fields, cursor: 0, error: None, submit_label: "Save".to_string() }
    }

    #[must_use]
    pub fn submit_label(mut self, label: impl Into<String>) -> Self {
        self.submit_label = label.into();
        self
    }

    pub fn field(&self, key: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.key == key)
    }

    pub fn get(&self, key: &str) -> String {
        self.field(key).map(Field::get).unwrap_or_default()
    }

    pub fn on(&self, key: &str) -> bool {
        self.field(key).is_some_and(Field::on)
    }

    pub fn validate(&mut self) -> bool {
        for (i, f) in self.fields.iter().enumerate() {
            if f.required && f.is_empty() {
                self.error = Some(format!("Fill in «{}»", f.label));
                self.cursor = i;
                return false;
            }
            if f.kind == FieldKind::Number && !f.value.trim().is_empty() && f.value.trim().parse::<i64>().is_err() {
                self.error = Some(format!("«{}»: must be an integer", f.label));
                self.cursor = i;
                return false;
            }
            if let Some((min, max)) = f.len
                && !f.value.is_empty()
                && !(min..=max).contains(&f.value.chars().count())
            {
                self.error = Some(format!("«{}»: {min}–{max} characters", f.label));
                self.cursor = i;
                return false;
            }
        }
        self.error = None;
        true
    }

    fn next(&mut self) {
        if self.cursor + 1 < self.fields.len() {
            self.cursor += 1;
            if let Some(f) = self.fields.get_mut(self.cursor) {
                f.sub = 0;
            }
        }
    }

    fn prev(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            if let Some(f) = self.fields.get_mut(self.cursor) {
                f.sub = f.options.len().saturating_sub(1);
            }
        }
    }

    pub fn paste(&mut self, text: &str) {
        let Some(f) = self.fields.get_mut(self.cursor) else { return };
        match f.kind {
            FieldKind::Area => f.value.push_str(&text.replace('\r', "")),
            FieldKind::Text | FieldKind::Secret | FieldKind::Number => {
                f.value.push_str(text.replace(['\r', '\n'], " ").trim_end());
            }
            _ => {}
        }
    }

    pub fn key(&mut self, k: KeyEvent) -> FormEvent {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let last = self.cursor + 1 >= self.fields.len();
        match k.code {
            KeyCode::Esc => return FormEvent::Cancel,
            KeyCode::Char('s') if ctrl => return FormEvent::Submit,
            KeyCode::Tab => self.next(),
            KeyCode::BackTab => self.prev(),
            _ => {}
        }
        if matches!(k.code, KeyCode::Tab | KeyCode::BackTab) {
            return FormEvent::None;
        }
        let Some(f) = self.fields.get_mut(self.cursor) else { return FormEvent::None };
        match f.kind {
            FieldKind::Text | FieldKind::Secret | FieldKind::Number => match k.code {
                KeyCode::Enter => {
                    if last {
                        return FormEvent::Submit;
                    }
                    self.next();
                }
                KeyCode::Down => self.next(),
                KeyCode::Up => self.prev(),
                KeyCode::Backspace => {
                    f.value.pop();
                }
                KeyCode::Char('u') if ctrl => f.value.clear(),
                KeyCode::Char('r') if ctrl && f.kind == FieldKind::Secret => f.reveal = !f.reveal,
                KeyCode::Char('g') if ctrl && f.kind == FieldKind::Secret => {
                    f.value = gen_password(16);
                    f.reveal = true;
                }
                KeyCode::Char(c)
                    if !ctrl
                        && (f.kind != FieldKind::Number || c.is_ascii_digit() || (c == '-' && f.value.is_empty())) =>
                {
                    f.value.push(c);
                }
                _ => {}
            },
            FieldKind::Area => match k.code {
                KeyCode::Enter => f.value.push('\n'),
                KeyCode::Backspace => {
                    f.value.pop();
                }
                KeyCode::Char('u') if ctrl => f.value.clear(),
                KeyCode::Up if f.value.is_empty() => self.prev(),
                KeyCode::Down => self.next(),
                KeyCode::Char(c) if !ctrl => f.value.push(c),
                _ => {}
            },
            FieldKind::Select => match k.code {
                KeyCode::Left | KeyCode::Char('h') => {
                    if !f.options.is_empty() {
                        f.idx = (f.idx + f.options.len() - 1) % f.options.len();
                    }
                }
                KeyCode::Right | KeyCode::Char('l' | ' ') => {
                    if !f.options.is_empty() {
                        f.idx = (f.idx + 1) % f.options.len();
                    }
                }
                KeyCode::Down | KeyCode::Char('j') => self.next(),
                KeyCode::Up | KeyCode::Char('k') => self.prev(),
                KeyCode::Enter => {
                    if last {
                        return FormEvent::Submit;
                    }
                    self.next();
                }
                _ => {}
            },
            FieldKind::Toggle => match k.code {
                KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right => {
                    if let Some(c) = f.checks.first_mut() {
                        *c = !*c;
                    }
                }
                KeyCode::Down | KeyCode::Char('j') => self.next(),
                KeyCode::Up | KeyCode::Char('k') => self.prev(),
                KeyCode::Enter => {
                    if last {
                        return FormEvent::Submit;
                    }
                    self.next();
                }
                _ => {}
            },
            FieldKind::Checks => match k.code {
                KeyCode::Char(' ') => {
                    if let Some(c) = f.checks.get_mut(f.sub) {
                        *c = !*c;
                    }
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if f.sub + 1 < f.options.len() {
                        f.sub += 1;
                    } else {
                        self.next();
                    }
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    if f.sub > 0 {
                        f.sub -= 1;
                    } else {
                        self.prev();
                    }
                }
                KeyCode::Enter => {
                    if last {
                        return FormEvent::Submit;
                    }
                    self.next();
                }
                _ => {}
            },
        }
        FormEvent::None
    }
}

pub fn gen_password(len: usize) -> String {
    const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
    const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const DIGITS: &[u8] = b"23456789";
    let len = len.max(8);
    let mut buf = vec![0u8; len * 2];
    if getrandom::fill(&mut buf).is_err() {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        for (i, b) in buf.iter_mut().enumerate() {
            *b = ((seed >> ((i % 16) * 8)) as u8).wrapping_add(i as u8 * 31);
        }
    }
    let all: Vec<u8> = [LOWER, UPPER, DIGITS].concat();
    let mut out: Vec<u8> = buf[..len].iter().map(|b| all[*b as usize % all.len()]).collect();
    out[0] = UPPER[buf[len] as usize % UPPER.len()];
    out[1] = LOWER[buf[len + 1] as usize % LOWER.len()];
    out[2] = DIGITS[buf[len + 2] as usize % DIGITS.len()];
    for i in 0..3 {
        let j = buf[len + 3 + i] as usize % len;
        out.swap(i, j);
    }
    String::from_utf8(out).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyEventKind, KeyEventState};

    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent { code, modifiers: KeyModifiers::NONE, kind: KeyEventKind::Press, state: KeyEventState::NONE }
    }

    #[test]
    fn password_has_all_classes() {
        for _ in 0..50 {
            let p = gen_password(16);
            assert_eq!(p.len(), 16);
            assert!(p.chars().any(|c| c.is_ascii_lowercase()));
            assert!(p.chars().any(|c| c.is_ascii_uppercase()));
            assert!(p.chars().any(|c| c.is_ascii_digit()));
        }
    }

    #[test]
    fn typing_and_submit() {
        let mut f: Form<()> = Form::new("t", (), vec![Field::text("a", "A", "").req(), Field::number("n", "N", "")]);
        assert!(!f.validate());
        f.key(key(KeyCode::Char('x')));
        f.key(key(KeyCode::Enter));
        assert_eq!(f.cursor, 1);
        f.key(key(KeyCode::Char('z')));
        f.key(key(KeyCode::Char('4')));
        assert!(matches!(f.key(key(KeyCode::Enter)), FormEvent::Submit));
        assert!(f.validate());
        assert_eq!(f.get("a"), "x");
        assert_eq!(f.get("n"), "4");
    }

    #[test]
    fn length_limits() {
        let mut f: Form<()> = Form::new("t", (), vec![Field::secret("p", "P", "short").len(8, 32)]);
        assert!(!f.validate());
        assert!(f.error.as_deref().is_some_and(|e| e.contains("8–32")));
        f.fields[0].value = "long-enough".into();
        assert!(f.validate());
    }

    #[test]
    fn select_and_checks() {
        let opts = vec![Choice::new("1", "one"), Choice::new("2", "two")];
        let mut f: Form<()> =
            Form::new("t", (), vec![Field::select("s", "S", opts.clone(), 0), Field::checks("c", "C", opts, vec![])]);
        f.key(key(KeyCode::Right));
        assert_eq!(f.get("s"), "2");
        f.key(key(KeyCode::Down));
        f.key(key(KeyCode::Down));
        f.key(key(KeyCode::Char(' ')));
        assert_eq!(f.get("c"), "2");
    }
}
