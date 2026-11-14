use sodashitsu_protocol::raw_json::{Kind, RawJson, Utf16String};
use std::collections::BTreeMap;
pub(crate) struct Field<'a> {
    pub key: Utf16String,
    pub value: RawJson<'a>,
}
pub(crate) struct Fields<'a>(Vec<Field<'a>>);
impl<'a> Fields<'a> {
    pub fn new(raw: RawJson<'a>) -> Option<Self> {
        if raw.kind() != Kind::Object {
            return None;
        }
        let mut fields: Vec<Field<'a>> = Vec::new();
        let mut positions: BTreeMap<Vec<u16>, usize> = BTreeMap::new();
        raw.visit_object_fields(|key, value| {
            let key = key
                .string_utf16(key.as_str().len())
                .expect("key in bounded validated JSON");
            if let Some(&index) = positions.get(key.units()) {
                fields[index].value = value;
            } else {
                positions.insert(key.units().to_vec(), fields.len());
                fields.push(Field { key, value });
            }
        })
        .ok()?;
        fields.sort_by_key(|field| {
            let index = array_index(field.key.units());
            (index.is_none(), index.unwrap_or_default())
        });
        Some(Self(fields))
    }
    pub fn get(&self, name: &str) -> Option<RawJson<'a>> {
        self.0.iter().find(|f| f.key.matches(name)).map(|f| f.value)
    }
    pub fn has_unknown(&self, allowed: &[&str]) -> bool {
        self.0
            .iter()
            .any(|f| !allowed.iter().any(|s| f.key.matches(s)))
    }
    pub fn unknown_names(&self, allowed: &[&str]) -> Vec<String> {
        self.0
            .iter()
            .filter(|f| !allowed.iter().any(|s| f.key.matches(s)))
            .map(|f| {
                let units = f.key.units();
                if (1..=32).contains(&units.len())
                    && units.iter().all(|&u| {
                        u <= 127 && ((u as u8).is_ascii_alphanumeric() || matches!(u, 45 | 95))
                    })
                {
                    f.key.to_string_strict().expect("ASCII key")
                } else {
                    "（名前は省略）".into()
                }
            })
            .collect()
    }
}
fn array_index(units: &[u16]) -> Option<u32> {
    if units.is_empty() || units.len() > 10 || (units.len() > 1 && units[0] == 48) {
        return None;
    }
    let mut n = 0u32;
    for &u in units {
        if !(48..=57).contains(&u) {
            return None;
        }
        n = n.checked_mul(10)?.checked_add(u32::from(u - 48))?;
    }
    (n != u32::MAX).then_some(n)
}
