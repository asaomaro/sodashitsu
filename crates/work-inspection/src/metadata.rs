//! Metadata is inert. Parser diagnostics never cross the fixed error boundary.
use crate::{Error, Kind, Result, limits};
use serde::{Deserialize, Deserializer};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub name: String,
    pub description: String,
    pub name_default: bool,
    pub description_default: bool,
    pub nonstandard_name: bool,
}
#[derive(Deserialize)]
struct Front {
    #[serde(default, deserialize_with = "optional_string")]
    name: Option<String>,
    #[serde(default, deserialize_with = "optional_string")]
    description: Option<String>,
}
fn optional_string<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}
pub(crate) fn nonstandard(name: &str) -> bool {
    name.is_empty()
        || name.starts_with('-')
        || name.ends_with('-')
        || name.contains("--")
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
pub(crate) fn validate(name: &str, description: &str) -> Result<()> {
    if name.trim().is_empty()
        || name.chars().count() > limits::NAME_CHARS
        || name.chars().any(char::is_control)
        || description.trim().is_empty()
        || description.chars().count() > limits::DESCRIPTION_CHARS
        || description
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t')
    {
        return Err(Error::Invalid);
    }
    Ok(())
}
fn options() -> serde_saphyr::Options {
    serde_saphyr::options! {
        budget:serde_saphyr::budget!{
            max_documents:1,max_depth:8,flow_nesting_limit:8,max_events:2048,max_nodes:1024,
            max_total_scalar_bytes:32768,max_anchors:0,max_aliases:0,max_merge_keys:0,max_inclusion_depth:0
        },
        no_schema:true,with_snippet:false,reject_unsupported_tags:true,reject_tagged_field_names:true,
        duplicate_keys:serde_saphyr::DuplicateKeyPolicy::Error,
        merge_keys:serde_saphyr::MergeKeyPolicy::Error,
    }
}
pub fn parse(text: &str, kind: Kind, directory_name: &str) -> Result<Metadata> {
    if text.len() > limits::SKILL_BYTES || text.contains('\0') {
        return Err(Error::Invalid);
    }
    let mut lines = text.split_inclusive('\n');
    let first = lines.next().ok_or(Error::Invalid)?;
    if first.trim_end_matches(['\r', '\n']) != "---" {
        return Err(Error::Invalid);
    }
    let start = first.len();
    let mut offset = start;
    let mut header = None;
    for line in lines {
        if offset - start > limits::HEADER_BYTES {
            return Err(Error::Limit);
        }
        if line.trim_end_matches(['\r', '\n']) == "---" {
            header = Some((&text[start..offset], &text[offset + line.len()..]));
            break;
        }
        offset += line.len();
    }
    let (yaml, body) = header.ok_or(Error::Invalid)?;
    if yaml.len() > limits::HEADER_BYTES {
        return Err(Error::Limit);
    }
    // Construct !Send Options here, in the operation's blocking context.
    let front: Front =
        serde_saphyr::from_str_with_options(yaml, options()).map_err(|_| Error::Invalid)?;
    let name_default = front.name.is_none();
    let description_default = front.description.is_none();
    if kind == Kind::Codex && (name_default || description_default) {
        return Err(Error::Invalid);
    }
    let name = front.name.unwrap_or_else(|| directory_name.to_owned());
    let description = front.description.unwrap_or_else(|| {
        body.lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim()
            .to_owned()
    });
    validate(&name, &description)?;
    Ok(Metadata {
        nonstandard_name: nonstandard(&name),
        name,
        description,
        name_default,
        description_default,
    })
}

#[cfg(test)]
mod tests;
