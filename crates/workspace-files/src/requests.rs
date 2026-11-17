use crate::{FilePath, Id, Query, RelativePath, Text, codec::dto, limits};
crate::codec::string_enum!(SearchMode {
    Name => "name",
    Text => "text",
});
dto!(ScopeRequest,limits::SMALL_BYTES,{workspace_id:Id},|_:&ScopeRequest| Ok(()));
dto!(ListRequest,limits::SMALL_BYTES,{scope_id:Id,path:RelativePath},|_:&ListRequest| Ok(()));
dto!(ReadRequest,limits::SMALL_BYTES,{scope_id:Id,path:FilePath},|_:&ReadRequest| Ok(()));
dto!(SearchRequest,limits::SMALL_BYTES,{scope_id:Id,path:RelativePath,query:Query,mode:SearchMode,case_sensitive:bool},|_:&SearchRequest| Ok(()));
dto!(SaveRequest,limits::LARGE_BYTES,{document_id:Id,text:Text},|_:&SaveRequest| Ok(()));
dto!(StatusRequest,limits::SMALL_BYTES,{document_id:Id},|_:&StatusRequest| Ok(()));
