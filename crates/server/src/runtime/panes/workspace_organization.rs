use super::State;
use crate::auth::Secret;
use sodashitsu_domain::{
    Edit, EditOutcome, OrganizationDestination, OrganizationDirection, OrganizationEdit,
};
use sodashitsu_persist::TargetEffect;
use sodashitsu_protocol::workspace_organization::{
    ChangeResult, Direction, Rejection, Reply, Request,
};

fn edit(request: Request) -> OrganizationEdit {
    use Request::*;
    let direction = |d| match d {
        Direction::Previous => OrganizationDirection::Previous,
        Direction::Next => OrganizationDirection::Next,
    };
    match request {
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
    pub(super) async fn organize_workspace(
        &mut self,
        request: Request,
        secret: Secret,
    ) -> crate::runtime::Result<serde_json::Value> {
        let reply = self.organize_workspace_inner(request, &secret).await;
        serde_json::to_value(reply).map_err(|_| crate::runtime::Error::Internal)
    }
    async fn organize_workspace_inner(&mut self, request: Request, secret: &Secret) -> Reply {
        if secret.is_bridge() || !self.auth.verify_session(Some(secret)) {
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
        let mut change =
            match Self::plan_edit(&document, Edit::WorkspaceOrganization(edit(request))) {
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
        if !self.auth.verify_session(Some(secret)) {
            return reject(Rejection::Unauthorized);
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
        if !self.auth.verify_session(Some(secret)) {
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
