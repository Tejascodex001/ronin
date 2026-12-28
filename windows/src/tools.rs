use serde_json::{json, Map, Value};

pub const NO: &str = "The user said no.";
/// name, type ("string", "integer", "boolean", "strings"), what it is, whether it is needed
pub type Need = (&'static str, &'static str, &'static str, bool);
pub struct Tool {
    pub name: &'static str,
    pub about: &'static str,
    pub needs: &'static [Need],
    /// Also given to a small model on this computer, for which every tool costs reading time.
    pub slim: bool,
}
impl Tool {
    fn shape(&self) -> Value {
        let p: Map<String, Value> = self.needs.iter().map(|(n, t, a, _)| (n.to_string(), if *t == "strings" { json!({"type": "array", "items": {"type": "string"}, "description": a}) } else if *t == "steps" { json!({"type": "array", "items": {"type": "object"}, "description": a}) } else { json!({"type": t, "description": a}) })).collect();
        json!({"type": "object", "properties": p, "required": self.needs.iter().filter(|n| n.3).map(|n| n.0).collect::<Vec<_>>()})
    }
    pub fn openai(&self) -> Value {
        json!({"type": "function", "function": {"name": self.name, "description": self.about, "parameters": self.shape()}})
    }
    pub fn claude(&self) -> Value {
        json!({"name": self.name, "description": self.about, "input_schema": self.shape()})
    }
}
