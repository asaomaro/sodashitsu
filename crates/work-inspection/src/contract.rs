use crate::{Error, Expiry, FilePath, Id, Result, Text, Version, codec::dto, limits};
use std::collections::BTreeSet;
crate::codec::string_enum!(Kind { Claude => "claude", Codex => "codex" });
crate::codec::string_enum!(Role { Project => "project", User => "user", Engine => "engine", Admin => "admin" });
crate::codec::string_enum!(DiagnosticCode {
    Limit => "limit", Unreadable => "unreadable", Unsupported => "unsupported",
    InvalidMetadata => "invalid_metadata", InvalidSource => "invalid_source",
});
dto!(Source,limits::SMALL_BYTES,{role:Role,ancestor:Option<u32>},|v:&Source| {
    if (v.role == Role::Project) != v.ancestor.is_some()
        || v.ancestor.is_some_and(|n| n>limits::ANCESTORS) {return Err(Error::Invalid);} Ok(())
});
dto!(Diagnostic,limits::SMALL_BYTES,{code:DiagnosticCode,count:u32},|v:&Diagnostic| {
    if v.count==0 || v.count>4096 {return Err(Error::Invalid);} Ok(())
});
dto!(InspectRequest,limits::SMALL_BYTES,{workspace_id:Id,kind:Kind},|_:&InspectRequest|Ok(()));
dto!(ReadRequest,limits::SMALL_BYTES,{catalogue_id:Id,item_id:Id,path:Option<FilePath>},|v:&ReadRequest| {
    if v.path.as_ref().is_some_and(|p|p.as_str()=="SKILL.md"){return Err(Error::Invalid);} Ok(())
});
dto!(Skill,limits::SMALL_BYTES,{
    id:Id,name:String,description:String,source:Source,path:FilePath,version:Version,
    name_default:bool,description_default:bool,nonstandard_name:bool
},|v:&Skill| {
    crate::metadata::validate(&v.name,&v.description)?;
    if crate::metadata::nonstandard(&v.name)!=v.nonstandard_name {return Err(Error::Invalid);} Ok(())
});
dto!(Rule,limits::SMALL_BYTES,{id:Id,source:Source,path:FilePath,version:Version},|_:&Rule|Ok(()));
dto!(InspectReply,limits::LARGE_BYTES,{
    catalogue_id:Id,workspace_id:Id,kind:Kind,expires_at:Expiry,partial:bool,
    diagnostics:Vec<Diagnostic>,duplicates:u32,skills:Vec<Skill>,rules:Vec<Rule>
},validate_catalogue);
fn validate_catalogue(v: &InspectReply) -> Result<()> {
    if v.catalogue_id == v.workspace_id {
        return Err(Error::Invalid);
    }
    if v.skills.len() > limits::SKILLS
        || v.rules.len() > limits::RULES
        || v.diagnostics.len() > 5
        || v.duplicates > limits::VISITS as u32
    {
        return Err(Error::Limit);
    }
    if v.partial == v.diagnostics.is_empty() {
        return Err(Error::Invalid);
    }
    let mut codes = BTreeSet::new();
    for d in &v.diagnostics {
        if !codes.insert(d.code) {
            return Err(Error::Invalid);
        }
    }
    let mut ids = BTreeSet::new();
    for (id, source) in v
        .skills
        .iter()
        .map(|s| (s.id, &s.source))
        .chain(v.rules.iter().map(|r| (r.id, &r.source)))
    {
        if !ids.insert(id) || id == v.catalogue_id || id == v.workspace_id {
            return Err(Error::Invalid);
        }
        if v.kind == Kind::Claude && matches!(source.role, Role::Engine | Role::Admin) {
            return Err(Error::Invalid);
        }
    }
    if v.kind == Kind::Codex
        && v.skills
            .iter()
            .any(|s| s.name_default || s.description_default)
    {
        return Err(Error::Invalid);
    }
    Ok(())
}
dto!(ReadReply,limits::LARGE_BYTES,{
    catalogue_id:Id,item_id:Id,path:Option<FilePath>,version:Version,text:Text
},|v:&ReadReply| {
    if v.catalogue_id==v.item_id || Version::of(v.text.as_str().as_bytes())!=v.version
        || v.path.as_ref().is_some_and(|p|p.as_str()=="SKILL.md") {return Err(Error::Invalid);} Ok(())
});

#[cfg(test)]
mod tests;
