//! Interned block states: "minecraft:oak_stairs" + sorted properties → small integer id.
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct State {
    pub name: String,
    pub props: Vec<(String, String)>,
}
impl State {
    pub fn prop(&self, k: &str) -> Option<&str> {
        self.props.iter().find(|(a, _)| a == k).map(|(_, b)| b.as_str())
    }
    pub fn short(&self) -> &str {
        self.name.strip_prefix("minecraft:").unwrap_or(&self.name)
    }
}

pub struct Registry {
    pub states: Vec<State>,
    map: HashMap<String, u16>,
}

pub const AIR: u16 = 0;
pub const STONE: u16 = 1;
pub const WATER: u16 = 2;
pub const LAVA: u16 = 3;

pub fn ns(s: &str) -> String {
    if s.contains(':') { s.to_string() } else { format!("minecraft:{}", s) }
}

impl Registry {
    pub fn new() -> Self {
        let mut r = Registry { states: vec![], map: HashMap::new() };
        r.get("minecraft:air", &[]);
        r.get("minecraft:stone", &[]);
        r.get("minecraft:water", &[("level".into(), "0".into())]);
        r.get("minecraft:lava", &[("level".into(), "0".into())]);
        r
    }
    pub fn get(&mut self, name: &str, props: &[(String, String)]) -> u16 {
        let name = ns(name);
        let mut p: Vec<(String, String)> = props.to_vec();
        p.sort();
        let mut key = name.clone();
        for (a, b) in &p {
            key.push('|');
            key.push_str(a);
            key.push('=');
            key.push_str(b);
        }
        if let Some(&i) = self.map.get(&key) {
            return i;
        }
        let i = self.states.len() as u16;
        self.states.push(State { name, props: p });
        self.map.insert(key, i);
        i
    }
    /// Parse `{"Name": ..., "Properties": {...}}`, `{"id":..,"properties":..}` or "name[a=b]".
    pub fn from_json(&mut self, v: &serde_json::Value) -> u16 {
        match v {
            serde_json::Value::String(s) => self.parse(s),
            serde_json::Value::Object(o) => {
                let name = o.get("Name").or_else(|| o.get("id")).and_then(|x| x.as_str()).unwrap_or("minecraft:air").to_string();
                let props: Vec<(String, String)> = o.get("Properties").or_else(|| o.get("properties")).and_then(|x| x.as_object())
                    .map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string()))).collect()).unwrap_or_default();
                self.get(&name, &props)
            }
            _ => AIR,
        }
    }
    pub fn parse(&mut self, s: &str) -> u16 {
        let s = s.trim();
        let (name, rest) = match s.find('[') { Some(i) => (&s[..i], Some(&s[i + 1..s.len().saturating_sub(1)])), None => (s, None) };
        let mut props = vec![];
        if let Some(r) = rest {
            for kv in r.split(',') {
                let mut it = kv.splitn(2, '=');
                if let (Some(a), Some(b)) = (it.next(), it.next()) {
                    props.push((a.trim().to_string(), b.trim().to_string()));
                }
            }
        }
        self.get(name, &props)
    }
    pub fn name(&self, id: u16) -> &str {
        &self.states[id as usize].name
    }
    pub fn is_air(&self, id: u16) -> bool {
        let n = self.name(id);
        n == "minecraft:air" || n == "minecraft:cave_air" || n == "minecraft:void_air"
    }
}
