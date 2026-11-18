use crate::{FilePath, GitObjectId, Id, Query, RelativePath, Text, codec::dto, limits};
crate::codec::string_enum!(SearchMode {
    Name => "name",
    Text => "text",
});
crate::codec::string_enum!(GitDiffMode {
    Staged => "staged",
    Unstaged => "unstaged",
});
dto!(ScopeRequest,limits::SMALL_BYTES,{workspace_id:Id},|_:&ScopeRequest| Ok(()));
dto!(ListRequest,limits::SMALL_BYTES,{scope_id:Id,path:RelativePath},|_:&ListRequest| Ok(()));
dto!(ReadRequest,limits::SMALL_BYTES,{scope_id:Id,path:FilePath},|_:&ReadRequest| Ok(()));
dto!(SearchRequest,limits::SMALL_BYTES,{scope_id:Id,path:RelativePath,query:Query,mode:SearchMode,case_sensitive:bool},|_:&SearchRequest| Ok(()));
dto!(SaveRequest,limits::LARGE_BYTES,{document_id:Id,text:Text},|_:&SaveRequest| Ok(()));
dto!(StatusRequest,limits::SMALL_BYTES,{document_id:Id},|_:&StatusRequest| Ok(()));

dto!(GitCommitDiffRequest,limits::SMALL_BYTES,{workspace_id:Id,commit_id:GitObjectId,path:Option<FilePath>},|_:&GitCommitDiffRequest| Ok(()));
dto!(GitWorktreeDiffRequest,limits::SMALL_BYTES,{workspace_id:Id,mode:GitDiffMode,path:Option<FilePath>},|_:&GitWorktreeDiffRequest| Ok(()));

#[cfg(test)]
mod git_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn worktree_diff_has_an_explicit_mode_and_project_relative_path_or_null() {
        let workspace = "0452ef55-ed70-4f22-9fd7-0c2b457f8f2e";
        let valid = json!({"workspace_id":workspace,"mode":"staged","path":null});
        let wire = serde_json::to_string(&valid).unwrap();
        let request = GitWorktreeDiffRequest::parse(wire.as_bytes()).unwrap();
        assert_eq!(*request.mode(), GitDiffMode::Staged);
        assert!(request.path().is_none());
        let request = GitWorktreeDiffRequest::from_value(
            json!({"workspace_id":workspace,"mode":"unstaged","path":"src/work item"}),
        )
        .unwrap();
        assert_eq!(*request.mode(), GitDiffMode::Unstaged);
        assert_eq!(request.path().as_ref().unwrap().as_str(), "src/work item");
        assert!(
            GitWorktreeDiffRequest::parse(
                wire.replace("\"path\":null", "\"path\":null,\"path\":null")
                    .as_bytes(),
            )
            .is_err()
        );
        for invalid in [
            json!({"workspace_id":workspace,"mode":"staged"}),
            json!({"workspace_id":workspace,"path":null}),
            json!({"workspace_id":workspace,"mode":"cached","path":null}),
            json!({"workspace_id":workspace,"mode":"staged","path":"src/.git/index"}),
            json!({"workspace_id":workspace,"mode":"staged","path":"../external"}),
            json!({"workspace_id":workspace,"mode":"staged","path":null,"revision":"HEAD"}),
        ] {
            assert!(GitWorktreeDiffRequest::parse(&serde_json::to_vec(&invalid).unwrap()).is_err());
        }
    }

    #[test]
    fn commit_diff_has_a_full_id_and_explicit_project_relative_file_or_null() {
        let workspace_id = "0452ef55-ed70-4f22-9fd7-0c2b457f8f2e";
        for width in [40, 64] {
            let id = "a".repeat(width);
            let body = json!({"workspace_id":workspace_id,"commit_id":id,"path":"src/work item"});
            let result = GitCommitDiffRequest::parse(&serde_json::to_vec(&body).unwrap()).unwrap();
            assert_eq!(result.commit_id().as_str(), id);
            assert_eq!(result.path().as_ref().unwrap().as_str(), "src/work item");
        }
        let id = "b".repeat(40);
        let valid = json!({"workspace_id":workspace_id,"commit_id":id,"path":null});
        let wire = serde_json::to_string(&valid).unwrap();
        assert!(
            GitCommitDiffRequest::parse(wire.as_bytes())
                .unwrap()
                .path()
                .is_none()
        );
        let duplicate = wire.replace("\"path\":null", "\"path\":null,\"path\":null");
        assert!(GitCommitDiffRequest::parse(duplicate.as_bytes()).is_err());
        for invalid in [
            json!({"workspace_id":workspace_id,"commit_id":id}),
            json!({"workspace_id":workspace_id,"commit_id":"main","path":null}),
            json!({"workspace_id":workspace_id,"commit_id":id.to_ascii_uppercase(),"path":null}),
            json!({"workspace_id":workspace_id,"commit_id":id,"path":"../outside"}),
            json!({"workspace_id":workspace_id,"commit_id":id,"path":"a/.git/config"}),
            json!({"workspace_id":workspace_id,"commit_id":id,"path":"/absolute"}),
            json!({"workspace_id":workspace_id,"commit_id":id,"path":"src","argv":[]}),
        ] {
            assert!(GitCommitDiffRequest::parse(&serde_json::to_vec(&invalid).unwrap()).is_err());
        }
    }
}
