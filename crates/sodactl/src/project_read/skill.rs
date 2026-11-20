use crate::Failure;
use sodashitsu_tasks::machine_operator::project_skill::{Kind, Operation, ReadRequest};
use sodashitsu_workspace_files::{FilePath, Id};
use std::ffi::OsString;

pub(super) fn parse(args: &[OsString]) -> Result<Operation, Failure> {
    match args {
        [list, option, kind] if list == "list" && option == "--kind" => {
            let kind = match kind.to_str() {
                Some("codex") => Kind::Codex,
                Some("claude") => Kind::Claude,
                _ => return Err(Failure::input("skill list requires --kind codex or claude")),
            };
            Ok(Operation::List(kind))
        }
        [read, options @ ..] if read == "read" => selected(options).map(Operation::Read),
        _ => Err(Failure::input(
            "expected sodactl work skill list --kind KIND or read --catalogue-id UUID --item-id UUID [--path FILE]",
        )),
    }
}

fn selected(options: &[OsString]) -> Result<ReadRequest, Failure> {
    let mut catalogue = None;
    let mut item = None;
    let mut path = None;
    let pairs = options.chunks_exact(2);
    if !pairs.remainder().is_empty() {
        return Err(Failure::input("missing skill read option value"));
    }
    for pair in pairs {
        let slot = match pair[0].to_str() {
            Some("--catalogue-id") => &mut catalogue,
            Some("--item-id") => &mut item,
            Some("--path") => &mut path,
            _ => return Err(Failure::input("unknown skill read option")),
        };
        let value = pair[1]
            .to_str()
            .ok_or_else(|| Failure::input("skill read options must be UTF-8"))?;
        if slot.replace(value).is_some() {
            return Err(Failure::input("duplicate skill read option"));
        }
    }
    let catalogue = catalogue
        .and_then(|id| Id::parse(id).ok())
        .ok_or_else(|| Failure::input("skill read requires --catalogue-id with a full UUID"))?;
    let item = item
        .and_then(|id| Id::parse(id).ok())
        .ok_or_else(|| Failure::input("skill read requires --item-id with a full UUID"))?;
    let path = path
        .map(FilePath::parse)
        .transpose()
        .map_err(|_| Failure::input("skill asset path must be a skill-relative UTF-8 file path"))?;
    ReadRequest::new(catalogue, item, path)
        .map_err(|_| Failure::input("skill read selector is invalid"))
}
