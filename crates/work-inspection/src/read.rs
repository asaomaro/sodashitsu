use crate::catalogue::Item;
use crate::{Catalogue, Error, ReadReply, ReadRequest, Result, io, limits};
use sodashitsu_persist::operation::Context;
use sodashitsu_workspace_files::{self as files, ReadData};

fn checked_item(ctx: &Context, c: &Catalogue, item: &Item) -> Result<ReadData> {
    let guard = &item.guard;
    guard.verify(ctx, &c.roots[guard.root].project)?;
    let data = files::read_bounded(
        ctx,
        &c.roots[guard.root].project,
        &guard.path,
        if item.skill {
            limits::SKILL_BYTES
        } else {
            files::limits::TEXT_BYTES
        },
    )
    .map_err(io::changed)?;
    if data.ticket.metadata() != guard.metadata || data.ticket.version() != &guard.version {
        return Err(Error::Changed);
    }
    guard.verify(ctx, &c.roots[guard.root].project)?;
    Ok(data)
}
/// Read only a listed item, or a literal text resource inside its skill directory.
/// The runtime must bind the actual catalogue ID/owner/PJ before and after IO.
pub fn read(ctx: &Context, c: &Catalogue, request: &ReadRequest) -> Result<ReadReply> {
    read_with(ctx, c, request, || {})
}
fn read_with(
    ctx: &Context,
    c: &Catalogue,
    request: &ReadRequest,
    after_read: impl FnOnce(),
) -> Result<ReadReply> {
    let item = c
        .items
        .iter()
        .find(|i| i.id == *request.item_id())
        .ok_or(Error::NotFound)?;
    if request.path().is_some() && !item.skill {
        return Err(Error::Invalid);
    }
    c.verify(ctx)?;
    let selected = checked_item(ctx, c, item)?;
    let data = if let Some(resource) = request.path() {
        // The file read is rooted at the trusted anchor and every child is literal.
        let parent = item
            .guard
            .path
            .as_str()
            .rsplit_once('/')
            .map_or("", |(p, _)| p);
        let path = io::joined(parent, resource.as_str())?;
        drop(selected);
        files::read_bounded(
            ctx,
            &c.roots[item.guard.root].project,
            &path,
            files::limits::TEXT_BYTES,
        )?
    } else {
        selected
    };
    after_read();
    if request.path().is_some() {
        // Check actual SKILL bytes again, not just the resource's independent hash.
        drop(checked_item(ctx, c, item)?);
    }
    c.verify(ctx)?;
    ReadReply::new(
        *request.catalogue_id(),
        item.id,
        request.path().clone(),
        data.ticket.version().clone(),
        data.text,
    )
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
