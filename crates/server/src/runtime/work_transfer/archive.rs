//! Save a validated handoff in the currently selected project's memory area.
use crate::runtime::{
    Error,
    work_binding::{Project, memory::Area},
};
use sodashitsu_persist::{
    self as persist, Kind, Stage, atomic::PreparedDirectory, operation::Context,
};
use sodashitsu_protocol::agent_transfer::{CHUNK_BYTES, Manifest, archive_name};
#[cfg(unix)]
use std::os::unix::fs::FileExt;
#[cfg(windows)]
use std::os::windows::fs::FileExt;
use std::{fs::File, io::Write, path::Path};

fn read_exact_at_compat(file: &File, mut buf: &mut [u8], mut offset: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        file.read_exact_at(buf, offset)
    }
    #[cfg(windows)]
    {
        while !buf.is_empty() {
            match file.seek_read(buf, offset) {
                Ok(0) => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "unexpected eof",
                    ));
                }
                Ok(n) => {
                    offset += n as u64;
                    buf = &mut buf[n..];
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}
use uuid::Uuid;

pub(super) fn save(
    context: &Context,
    project: &Project,
    id: Uuid,
    manifest: &Manifest,
    file: &File,
    accept: impl FnOnce(&mut dyn FnMut() -> persist::Result<()>) -> persist::Result<()>,
    #[cfg(test)] before_last_check: impl FnOnce(),
    #[cfg(test)] before_sync: impl FnOnce() -> persist::Result<()>,
) -> persist::Result<()> {
    sodashitsu_agent_usage::verify_transfer(context, file, manifest)?;
    let root = project.pin(context).map_err(project_error)?;
    let area = Area::open(context, root, manifest.source_pane_id, true).map_err(project_error)?;
    let parent = area
        .leaf()
        .ok_or_else(|| persist::Error::new(Kind::ParentChanged, Stage::Prepare))?;
    let mut staged = PreparedDirectory::prepare(context, parent)?;
    staged.write(Path::new("transcript.jsonl"), |output| {
        copy_range(context, file, 0, manifest.bytes, output)
    })?;
    let mut offset = manifest.bytes;
    for memory in &manifest.memories {
        staged.write(Path::new(memory.name.as_str()), |output| {
            copy_range(context, file, offset, memory.bytes, output)
        })?;
        offset += memory.bytes;
    }
    let note = handoff_note(project, id, manifest);
    staged.write(Path::new("SODASHITSU-HANDOFF.md"), |output| {
        output
            .write_all(note.as_bytes())
            .map_err(|error| persist::Error::from_io(error, Stage::Prepare))
    })?;
    project.verify(context).map_err(project_error)?;
    area.verify(context).map_err(project_error)?;
    staged.publish(Path::new(&archive_name(id)), accept, || {
        #[cfg(test)]
        before_last_check();
        project.verify(context).map_err(project_error)?;
        area.verify(context).map_err(project_error)
    })?;
    #[cfg(test)]
    before_sync()?;
    area.sync_placement(context).map_err(project_error)
}

pub(super) fn project_error(error: Error) -> persist::Error {
    let kind = match error {
        Error::Conflict | Error::NotFound => Kind::ParentChanged,
        Error::Unavailable => Kind::TimedOut,
        Error::Unsupported => Kind::Unsupported,
        Error::ResourceLimit => Kind::TooLarge,
        _ => Kind::Io(std::io::ErrorKind::Other),
    };
    persist::Error::new(kind, Stage::Commit)
}

fn copy_range(
    context: &Context,
    file: &File,
    start: u64,
    length: u64,
    output: &mut File,
) -> persist::Result<()> {
    let mut offset = start;
    let end = start + length;
    let mut window = [0; CHUNK_BYTES];
    while offset < end {
        context.ensure_live()?;
        let count = (end - offset).min(window.len() as u64) as usize;
        let slice = &mut window[..count];
        read_exact_at_compat(file, slice, offset)
            .map_err(|error| persist::Error::from_io(error, Stage::Read))?;
        context.ensure_live()?;
        output
            .write_all(slice)
            .map_err(|error| persist::Error::from_io(error, Stage::Prepare))?;
        offset += count as u64;
    }
    context.ensure_live()
}

fn handoff_note(project: &Project, id: Uuid, manifest: &Manifest) -> String {
    let memories: Vec<_> = manifest
        .memories
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    let memories = if memories.is_empty() {
        "なし".to_owned()
    } else {
        memories.join(", ")
    };
    format!(
        "# 接続先への引継ぎ\n\n現在の作業先: {}\nエージェント: {}\n会話: {}\n受領ID: {id}\n\n\
        このフォルダーのメモ、親フォルダーの作業メモと現在のPJのAGENTS.md・CLAUDE.mdを確認してください。\n\
        親フォルダーの作業メモ: .soda/agent-memory/{}\n転送したプロジェクトメモ: {memories}\n",
        project.as_str(),
        manifest.engine.as_str(),
        manifest.session_id,
        manifest.source_pane_id
    )
}

#[cfg(all(test, target_env = "gnu"))]
mod tests;
