use crate::{
    Error, Expiry, FilePath, Id, Name, ProjectDirectory, RelativePath, Result, Snippet, Text,
    Version, codec::dto, limits,
};
dto!(ScopeReply,limits::SMALL_BYTES,{scope_id:Id,workspace_id:Id,project_dir:ProjectDirectory,expires_at:Expiry},|_:&ScopeReply| Ok(()));
dto!(ReadReply,limits::LARGE_BYTES,{document_id:Id,path:FilePath,text:Text,version:Version,writable:bool,expires_at:Expiry},|v:&ReadReply| {if Version::of(v.text.as_str().as_bytes())!=v.version{return Err(Error::Invalid);}Ok(())});
crate::codec::string_enum!(EntryKind {
    Directory => "directory",
    File => "file",
});
dto!(Entry,limits::SMALL_BYTES,{name:Name,kind:EntryKind},|_:&Entry| Ok(()));
fn list(v: &ListReply) -> Result<()> {
    if v.entries.len() > limits::LIST_ENTRIES || v.skipped > limits::LIST_ENTRIES as u32 {
        return Err(Error::Limit);
    }
    let bytes: usize = v.entries.iter().map(|e| e.name.as_str().len()).sum();
    if bytes > limits::LIST_NAME_BYTES {
        return Err(Error::Limit);
    }
    let mut names = std::collections::BTreeSet::new();
    for e in &v.entries {
        if !names.insert(e.name.as_str()) {
            return Err(Error::Invalid);
        }
    }
    if v.entries
        .windows(2)
        .any(|e| (e[0].kind, e[0].name.as_str()) > (e[1].kind, e[1].name.as_str()))
    {
        return Err(Error::Invalid);
    }
    Ok(())
}
dto!(ListReply,limits::LARGE_BYTES,{path:RelativePath,entries:Vec<Entry>,limited:bool,skipped:u32},list);
dto!(Match,limits::SMALL_BYTES,{path:FilePath,line:Option<u32>,snippet:Option<Snippet>},|v:&Match| {if v.line.is_some()!=v.snippet.is_some()||v.line.is_some_and(|l|l==0||l as usize>limits::TEXT_BYTES+1){return Err(Error::Invalid);}Ok(())});
dto!(SearchReply,limits::LARGE_BYTES,{matches:Vec<Match>,limited:bool,skipped:u32},|v:&SearchReply|{if v.matches.len()>limits::SEARCH_MATCHES||v.skipped>limits::VISITS as u32{return Err(Error::Limit);}Ok(())});
