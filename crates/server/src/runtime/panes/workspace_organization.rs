use super::State;
use crate::auth::Secret;
use sodashitsu_domain::{
    Edit, EditOutcome, OrganizationContainer, OrganizationDestination, OrganizationDirection,
    OrganizationEdit, OrganizationItem, OrganizationProjectedItem, OrganizationProjection,
};
use sodashitsu_persist::TargetEffect;
use sodashitsu_protocol::workspace_organization::{
    ChangeResult, Container, Direction, Item, Items, ProjectedItem, Rejection, Reply, Request,
};

fn edit(request: Request, projection: Option<OrganizationProjection>) -> OrganizationEdit {
    use Request::*;
    let direction = |d| match d {
        Direction::Previous => OrganizationDirection::Previous,
        Direction::Next => OrganizationDirection::Next,
    };
    match request {
        CreateGroupForItem {
            group_id,
            label,
            workspace_id,
            ..
        } => OrganizationEdit::CreateGroupForItem {
            group_id,
            label,
            workspace_id,
            projection: projection.expect("projection"),
        },
        SetItemMembership {
            workspace_id,
            destination,
            ..
        } => OrganizationEdit::SetItemMembership {
            workspace_id,
            destination: destination.map(|d| OrganizationDestination {
                group_id: d.group_id,
                expected_label: d.expected_label,
            }),
            projection: projection.expect("projection"),
        },
        MoveItemBefore { item, before, .. } => OrganizationEdit::MoveItemBefore {
            item: domain_item(item),
            before: before.map(domain_item),
            projection: projection.expect("projection"),
        },
        RenameWorkspace {
            workspace_id,
            expected_label,
            expected_group_id,
            label,
        } => OrganizationEdit::RenameWorkspace {
            workspace_id,
            expected_label,
            expected_group_id,
            label,
        },
        CreateGroup { group_id, label } => OrganizationEdit::CreateGroup { group_id, label },
        RenameGroup {
            group_id,
            expected_label,
            label,
        } => OrganizationEdit::RenameGroup {
            group_id,
            expected_label,
            label,
        },
        SetMembership {
            workspace_id,
            expected_group_id,
            destination,
        } => OrganizationEdit::SetMembership {
            workspace_id,
            expected_group_id,
            destination: destination.map(|d| OrganizationDestination {
                group_id: d.group_id,
                expected_label: d.expected_label,
            }),
        },
        DeleteGroup {
            group_id,
            expected_label,
            expected_member_ids,
        } => OrganizationEdit::DeleteGroup {
            group_id,
            expected_label,
            expected_member_ids,
        },
        SetCollapsed {
            group_id,
            expected_collapsed,
            collapsed,
        } => OrganizationEdit::SetCollapsed {
            group_id,
            expected_collapsed,
            collapsed,
        },
        MoveWorkspace {
            workspace_id,
            expected_group_id,
            direction: d,
            expected_neighbor_id,
        } => OrganizationEdit::MoveWorkspace {
            workspace_id,
            expected_group_id,
            direction: direction(d),
            expected_neighbor_id,
        },
        MoveGroup {
            group_id,
            direction: d,
            expected_neighbor_id,
        } => OrganizationEdit::MoveGroup {
            group_id,
            direction: direction(d),
            expected_neighbor_id,
        },
    }
}
fn domain_item(item: Item) -> OrganizationItem {
    match item {
        Item::Workspace { workspace_id } => OrganizationItem::Workspace(workspace_id),
        Item::Group { group_id } => OrganizationItem::Group(group_id),
        Item::Ungrouped => OrganizationItem::Ungrouped,
    }
}
fn domain_projection(items: &Items) -> OrganizationProjection {
    OrganizationProjection {
        items: items
            .items
            .iter()
            .map(|item| OrganizationProjectedItem {
                workspace_id: item.workspace_id,
                members: item.member_ids.clone(),
            })
            .collect(),
        containers: items
            .containers
            .iter()
            .map(|c| OrganizationContainer {
                group_id: c.group_id,
                items: c.items.clone(),
            })
            .collect(),
    }
}
fn reject(code: Rejection) -> Reply {
    Reply::Rejected { code }
}
fn failed_save(effect: TargetEffect, verified: bool, published: bool, cleanup: bool) -> Reply {
    if effect == TargetEffect::None && verified && !published && !cleanup {
        reject(Rejection::SaveFailed)
    } else {
        Reply::OutcomeUnknown {}
    }
}
impl State {
    pub(super) async fn read_organization_items(
        &mut self,
        secret: Secret,
        grant: crate::runtime::lifecycle::ConnectionGrant,
    ) -> crate::runtime::Result<serde_json::Value> {
        if !self.auth.verify_normal_session(&secret) {
            return Err(crate::runtime::Error::Unauthorized);
        }
        grant.check()?;
        let document = self.current()?;
        let items = self.organization_items(&document).await?;
        if !self.auth.verify_normal_session(&secret) {
            return Err(crate::runtime::Error::Unauthorized);
        }
        grant.check()?;
        serde_json::to_value(items).map_err(|_| crate::runtime::Error::Internal)
    }
    pub(super) async fn organization_items(
        &mut self,
        document: &sodashitsu_domain::SessionDocument,
    ) -> crate::runtime::Result<Items> {
        use sha2::{Digest, Sha256};
        use sodashitsu_domain::graph_layout::Top;
        #[cfg(target_os = "linux")]
        let (facts, topology) = {
            use std::time::{Duration, Instant};
            let deadline = Instant::now() + Duration::from_secs(2);
            let mut targets = self.worktree_targets(document);
            self.graph_worktrees.invalidate_strict_certainty(&targets);
            if let Some(read) = self.graph_worktrees.start_strict(&targets, deadline) {
                let readings = read.await;
                let now = self.worktree_targets(document);
                if targets
                    .iter()
                    .map(|t| &t.origin)
                    .ne(now.iter().map(|t| &t.origin))
                {
                    return Err(crate::runtime::Error::Unavailable);
                }
                targets = now;
                self.graph_worktrees.adopt_strict(readings, &targets);
            }
            if let Some(recheck) = self.graph_worktrees.recheck(&targets, deadline) {
                let locations = recheck.await;
                let now = self.worktree_targets(document);
                if targets
                    .iter()
                    .map(|t| &t.origin)
                    .ne(now.iter().map(|t| &t.origin))
                {
                    return Err(crate::runtime::Error::Unavailable);
                }
                targets = now;
                let (changed, verified) = self
                    .graph_worktrees
                    .observe_strict_locations(locations, &targets);
                if changed || !verified {
                    return Err(crate::runtime::Error::Unavailable);
                }
            }
            let facts = self
                .graph_worktrees
                .strict_facts(&targets)
                .ok_or(crate::runtime::Error::Unavailable)?;
            let topology = self.graph_worktrees.strict_topology(document, &targets);
            (facts, topology)
        };
        #[cfg(not(target_os = "linux"))]
        let (facts, topology) = {
            let facts = document
                .snapshot()
                .workspaces
                .iter()
                .map(
                    |w| sodashitsu_protocol::workspace_organization::WorkspaceFact {
                        workspace_id: w.id,
                        repo_key: None,
                        worktree_key: None,
                        is_main: None,
                        representative: true,
                        branch: None,
                    },
                )
                .collect();
            let topology: Vec<Top> = sodashitsu_domain::graph_layout::local_members(document)
                .into_iter()
                .map(Top::Workspace)
                .collect();
            (facts, topology)
        };
        let items: Vec<ProjectedItem> = topology
            .into_iter()
            .map(|top| {
                let members = match top {
                    Top::Workspace(member) => vec![member.workspace_id],
                    Top::Worktree { members, .. } => {
                        members.into_iter().map(|m| m.workspace_id).collect()
                    }
                };
                ProjectedItem {
                    workspace_id: members[0],
                    member_ids: members,
                }
            })
            .collect();
        let mut order: Vec<Item> = document
            .snapshot()
            .groups
            .iter()
            .map(|g| Item::Group { group_id: g.id })
            .collect();
        let at = document
            .ungrouped_before_group_id()
            .and_then(|id| document.snapshot().groups.iter().position(|g| g.id == id))
            .unwrap_or(order.len());
        order.insert(at, Item::Ungrouped);
        let mut item_for = std::collections::HashMap::new();
        for item in &items {
            for id in &item.member_ids {
                item_for.insert(*id, item.workspace_id);
            }
        }
        let mut grouped = std::collections::HashMap::<Option<uuid::Uuid>, Vec<uuid::Uuid>>::new();
        for workspace in &document.snapshot().workspaces {
            let item = *item_for
                .get(&workspace.id)
                .ok_or(crate::runtime::Error::Internal)?;
            grouped.entry(workspace.group_id).or_default().push(item);
        }
        let mut containers = Vec::new();
        let mut placed = std::collections::HashSet::new();
        for part in &order {
            let group_id = match part {
                Item::Group { group_id } => Some(*group_id),
                Item::Ungrouped => None,
                _ => unreachable!(),
            };
            let rows = grouped
                .remove(&group_id)
                .unwrap_or_default()
                .into_iter()
                .filter(|id| placed.insert(*id))
                .collect();
            containers.push(Container {
                group_id,
                items: rows,
            });
        }
        let membership: Vec<_> = document
            .snapshot()
            .workspaces
            .iter()
            .map(|w| (w.id, w.group_id))
            .collect();
        let evidence = serde_json::to_vec(&(&order, &containers, &items, membership))
            .map_err(|_| crate::runtime::Error::Internal)?;
        let expected_projection = Sha256::digest(evidence)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Ok(Items {
            expected_projection,
            items,
            workspaces: facts,
            order,
            containers,
        })
    }
    pub(super) async fn organize_workspace(
        &mut self,
        request: Request,
        secret: Secret,
    ) -> crate::runtime::Result<serde_json::Value> {
        let reply = self.organize_workspace_inner(request, &secret, None).await;
        serde_json::to_value(reply).map_err(|_| crate::runtime::Error::Internal)
    }
    pub(super) async fn organize_workspace_granted(
        &mut self,
        request: Request,
        secret: Secret,
        grant: crate::runtime::lifecycle::ConnectionGrant,
    ) -> crate::runtime::Result<serde_json::Value> {
        let reply = self
            .organize_workspace_inner(request, &secret, Some(&grant))
            .await;
        serde_json::to_value(reply).map_err(|_| crate::runtime::Error::Internal)
    }
    async fn organize_workspace_inner(
        &mut self,
        request: Request,
        secret: &Secret,
        grant: Option<&crate::runtime::lifecycle::ConnectionGrant>,
    ) -> Reply {
        if secret.is_bridge() || !self.auth.verify_session(Some(secret)) {
            return reject(Rejection::Unauthorized);
        }
        if grant.is_some_and(|g| g.check().is_err())
            || (grant.is_some() && !self.auth.verify_normal_session(secret))
        {
            return reject(Rejection::Unauthorized);
        }
        let (op, target_id) = request.identity();
        let rename = match &request {
            Request::RenameWorkspace {
                workspace_id,
                label,
                ..
            } => Some((*workspace_id, label.clone())),
            _ => None,
        };
        let document = match self.current() {
            Ok(d) => d,
            Err(_) => return Reply::OutcomeUnknown {},
        };
        let expected = match &request {
            Request::CreateGroupForItem {
                expected_projection,
                ..
            }
            | Request::SetItemMembership {
                expected_projection,
                ..
            }
            | Request::MoveItemBefore {
                expected_projection,
                ..
            } => Some(expected_projection.clone()),
            _ => None,
        };
        if expected.is_some() && grant.is_none() {
            return reject(Rejection::Unauthorized);
        }
        let projection = if let Some(expected) = &expected {
            let observed = match self.organization_items(&document).await {
                Ok(items) => items,
                Err(_) => return reject(Rejection::TargetChanged),
            };
            if &observed.expected_projection != expected {
                return reject(Rejection::TargetChanged);
            }
            Some(domain_projection(&observed))
        } else {
            None
        };
        if !self.auth.verify_session(Some(secret))
            || grant.is_some_and(|g| g.check().is_err())
            || (grant.is_some() && !self.auth.verify_normal_session(secret))
        {
            return reject(Rejection::Unauthorized);
        }
        let mut change = match Self::plan_edit(
            &document,
            Edit::WorkspaceOrganization(edit(request, projection)),
        ) {
            Ok(c) => c,
            Err(crate::runtime::Error::Conflict | crate::runtime::Error::NotFound) => {
                return reject(Rejection::TargetChanged);
            }
            Err(crate::runtime::Error::InvalidInput | crate::runtime::Error::Busy) => {
                return reject(Rejection::InvalidInput);
            }
            Err(_) => return Reply::OutcomeUnknown {},
        };
        if let Some((workspace_id, label)) = rename {
            if matches!(change.outcome, EditOutcome::Updated { updated: true }) {
                change = match Self::plan_edit(
                    &document,
                    Edit::RenameWorkspace {
                        workspace_id,
                        label,
                    },
                ) {
                    Ok(change) => change,
                    Err(_) => return Reply::OutcomeUnknown {},
                };
            }
        }
        if super::super::preflight(&change.document).is_err() {
            return reject(Rejection::InvalidInput);
        }
        if !self.auth.verify_session(Some(secret))
            || grant.is_some_and(|g| g.check().is_err())
            || (grant.is_some() && !self.auth.verify_normal_session(secret))
        {
            return reject(Rejection::Unauthorized);
        }
        if let Some(expected) = &expected {
            let observed = match self.organization_items(&document).await {
                Ok(items) => items,
                Err(_) => return reject(Rejection::TargetChanged),
            };
            if &observed.expected_projection != expected {
                return reject(Rejection::TargetChanged);
            }
            if !self.auth.verify_session(Some(secret))
                || grant.is_some_and(|g| g.check().is_err())
                || (grant.is_some() && !self.auth.verify_normal_session(secret))
            {
                return reject(Rejection::Unauthorized);
            }
        }
        let changed = matches!(change.outcome, EditOutcome::Updated { updated: true });
        if !changed {
            return Reply::Ok {
                op,
                target_id,
                result: ChangeResult::Unchanged,
            };
        }
        let publication = match self.publish(document, change.document).await {
            Ok(p) => p,
            Err(_) => return Reply::OutcomeUnknown {},
        };
        if !self.auth.verify_session(Some(secret))
            || grant.is_some_and(|g| g.check().is_err())
            || (grant.is_some() && !self.auth.verify_normal_session(secret))
        {
            return Reply::OutcomeUnknown {};
        }
        if publication.saved.result.is_err() {
            return failed_save(
                publication.saved.effect,
                publication.saved.unchanged_verified,
                publication.published,
                publication.saved.cleanup_incomplete,
            );
        }
        if !publication.published {
            return Reply::OutcomeUnknown {};
        }
        Reply::Ok {
            op,
            target_id,
            result: ChangeResult::Changed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_organization_save_classification() {
        assert_eq!(
            failed_save(TargetEffect::None, true, false, false),
            reject(Rejection::SaveFailed)
        );
        for (effect, verified, published, cleanup) in [
            (TargetEffect::Unknown, true, false, false),
            (TargetEffect::Replaced, true, false, false),
            (TargetEffect::None, false, false, false),
            (TargetEffect::None, true, true, false),
            (TargetEffect::None, true, false, true),
        ] {
            assert_eq!(
                failed_save(effect, verified, published, cleanup),
                Reply::OutcomeUnknown {}
            );
        }
    }
}
