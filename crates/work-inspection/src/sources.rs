use crate::{DiagnosticCode, Error, Kind, Result, Role, Source, io, limits};
use sodashitsu_persist::{
    file::{FileType, Identity},
    operation::Context,
};
use sodashitsu_workspace_files::{
    self as files, FilePath, ProjectDirectory, ProjectSpec, RelativePath,
};
use std::path::{Path, PathBuf};

/// Trusted startup configuration, never accepted through the HTTP wire.
pub struct TrustedSources {
    home: Option<PathBuf>,
    codex: Option<PathBuf>,
    claude: Option<PathBuf>,
    admin: Option<PathBuf>,
    invalid: u32,
    codex_default: bool,
    claude_default: bool,
}
impl TrustedSources {
    pub fn new(
        home: Option<PathBuf>,
        codex: Option<PathBuf>,
        claude: Option<PathBuf>,
        admin: Option<PathBuf>,
    ) -> Self {
        let codex_default = codex.is_none();
        let claude_default = claude.is_none();
        let mut invalid = 0;
        let mut check = |p: Option<PathBuf>| {
            p.filter(|p| {
                let valid = p
                    .to_str()
                    .is_some_and(|s| ProjectDirectory::parse(s).is_ok());
                if !valid {
                    invalid += 1;
                }
                valid
            })
        };
        Self {
            home: check(home),
            codex: check(codex),
            claude: check(claude),
            admin: check(admin),
            invalid,
            codex_default,
            claude_default,
        }
    }
}
pub(crate) struct Plan {
    pub project: ProjectSpec,
    pub source: Source,
    pub skills: RelativePath,
    pub display_prefix: String,
    pub rules: Vec<Vec<FilePath>>,
}
pub(crate) struct Plans {
    pub plans: Vec<Plan>,
    pub diagnostics: Vec<(DiagnosticCode, u32)>,
    pub boundary: Vec<Marker>,
    pub absent: Vec<AbsentRoot>,
}
pub(crate) struct AbsentRoot {
    pub path: PathBuf,
}
impl AbsentRoot {
    pub fn verify(&self, ctx: &Context) -> Result<()> {
        match files::project(ctx, &self.path) {
            Err(Error::NotFound) => Ok(()),
            Ok(_) => Err(Error::Changed),
            Err(e) => Err(io::changed(e)),
        }
    }
    pub fn bytes(&self) -> usize {
        self.path.as_os_str().as_encoded_bytes().len() + 64
    }
}
pub(crate) struct Marker {
    pub project: ProjectSpec,
    pub observed: Option<(Identity, FileType)>,
}
impl Marker {
    pub fn verify(&self, ctx: &Context) -> Result<()> {
        let d = io::root(ctx, &self.project).map_err(io::changed)?;
        let actual = match d.entry_metadata(ctx, Path::new(".git")) {
            Ok(m) => Some((m.identity, m.file_type)),
            Err(e) if io::persistence(e) == Error::NotFound => None,
            Err(e) => return Err(io::changed(io::persistence(e))),
        };
        if actual != self.observed {
            return Err(Error::Changed);
        }
        Ok(())
    }
    pub fn bytes(&self) -> usize {
        self.project.root().as_os_str().as_encoded_bytes().len() + 96
    }
}
fn fixed_rules(kind: Kind, prefix: &str) -> Result<Vec<Vec<FilePath>>> {
    let groups: Vec<Vec<&str>> = match kind {
        Kind::Codex => vec![vec!["AGENTS.override.md", "AGENTS.md"]],
        Kind::Claude => vec![
            vec!["CLAUDE.md"],
            vec![".claude/CLAUDE.md"],
            vec!["CLAUDE.local.md"],
        ],
    };
    groups
        .into_iter()
        .map(|g| g.into_iter().map(|n| io::joined(prefix, n)).collect())
        .collect()
}
fn plan(
    project: ProjectSpec,
    source: Source,
    skills: &str,
    prefix: &str,
    rules: bool,
    kind: Kind,
) -> Result<Plan> {
    Ok(Plan {
        project,
        source,
        skills: RelativePath::parse(skills)?,
        display_prefix: prefix.to_owned(),
        rules: if rules {
            fixed_rules(kind, prefix)?
        } else {
            vec![]
        },
    })
}
fn add_error(out: &mut Plans, error: Error) -> Result<()> {
    match error {
        Error::NotFound => Ok(()),
        Error::Cancelled | Error::TimedOut | Error::Internal | Error::Changed => Err(error),
        Error::Unsupported => {
            out.diagnostics.push((DiagnosticCode::Unsupported, 1));
            Ok(())
        }
        _ => {
            out.diagnostics.push((DiagnosticCode::Unreadable, 1));
            Ok(())
        }
    }
}
fn configured(
    out: &mut Plans,
    ctx: &Context,
    path: &Path,
    role: Role,
    skills: &str,
    prefix: &str,
    rules: bool,
    kind: Kind,
) -> Result<()> {
    match files::project(ctx, path) {
        Ok(project) => out.plans.push(plan(
            project,
            Source::new(role, None)?,
            skills,
            prefix,
            rules,
            kind,
        )?),
        Err(Error::NotFound) => {
            if !out.absent.iter().any(|r| r.path == path) {
                out.absent.push(AbsentRoot {
                    path: path.to_owned(),
                });
            }
        }
        Err(e) => add_error(out, e)?,
    }
    Ok(())
}
fn project_plan(project: ProjectSpec, ancestor: u32, kind: Kind) -> Result<Plan> {
    let skills = match kind {
        Kind::Codex => ".agents/skills",
        Kind::Claude => ".claude/skills",
    };
    plan(
        project,
        Source::new(Role::Project, Some(ancestor))?,
        skills,
        "",
        true,
        kind,
    )
}

pub(crate) fn fixed_project(project: &ProjectSpec, kind: Kind) -> Result<Plans> {
    Ok(Plans {
        plans: vec![project_plan(project.clone(), 0, kind)?],
        diagnostics: vec![],
        boundary: vec![],
        absent: vec![],
    })
}

pub(crate) fn discover(
    ctx: &Context,
    pj: &ProjectSpec,
    kind: Kind,
    config: &TrustedSources,
) -> Result<Plans> {
    let directory = io::root(ctx, pj)?;
    let physical = directory.path().to_owned();
    let mut ancestors = vec![pj.clone()];
    let mut current = physical;
    let mut git = false;
    let mut capped = false;
    let mut boundary = vec![];
    for depth in 0..=limits::ANCESTORS {
        ctx.ensure_live().map_err(io::persistence)?;
        let p = if depth == 0 {
            pj.clone()
        } else {
            files::project(ctx, &current)?
        };
        let dir = io::root(ctx, &p)?;
        match dir.entry_metadata(ctx, Path::new(".git")) {
            Ok(m) if matches!(m.file_type, FileType::Regular | FileType::Directory) => {
                boundary.push(Marker {
                    project: p.clone(),
                    observed: Some((m.identity, m.file_type)),
                });
                git = true;
                break;
            }
            Ok(_) => return Err(Error::Unsupported),
            Err(e) if io::persistence(e) == Error::NotFound => {
                boundary.push(Marker {
                    project: p.clone(),
                    observed: None,
                });
            }
            Err(e) => return Err(io::persistence(e)),
        }
        if depth == limits::ANCESTORS {
            capped = current.parent().is_some();
            break;
        }
        let Some(parent) = current.parent() else {
            break;
        };
        current = parent.to_owned();
        ancestors.push(files::project(ctx, &current)?);
    }
    directory.verify_current(ctx).map_err(io::persistence)?;
    if !git {
        ancestors.truncate(1);
    }
    let mut out = Plans {
        plans: vec![],
        diagnostics: vec![],
        boundary,
        absent: vec![],
    };
    if capped {
        out.diagnostics.push((DiagnosticCode::Limit, 1));
    }
    if config.invalid > 0 {
        out.diagnostics
            .push((DiagnosticCode::InvalidSource, config.invalid));
    }
    for (level, p) in ancestors.into_iter().enumerate() {
        out.plans.push(project_plan(p, level as u32, kind)?);
    }
    if kind == Kind::Codex {
        if let Some(home) = &config.home {
            configured(
                &mut out,
                ctx,
                home,
                Role::User,
                ".agents/skills",
                "",
                false,
                kind,
            )?;
        }
        if let Some(home) = &config.codex {
            configured(&mut out, ctx, home, Role::Engine, "skills", "", true, kind)?;
        } else if config.codex_default
            && let Some(home) = &config.home
        {
            configured(
                &mut out,
                ctx,
                home,
                Role::Engine,
                ".codex/skills",
                ".codex",
                true,
                kind,
            )?;
        }
        if let Some(admin) = &config.admin {
            configured(&mut out, ctx, admin, Role::Admin, "", "", false, kind)?;
        }
    } else {
        if let Some(home) = &config.claude {
            let index = out.plans.len();
            configured(&mut out, ctx, home, Role::User, "skills", "", false, kind)?;
            if let Some(p) = out.plans.get_mut(index) {
                p.rules = vec![vec![FilePath::parse("CLAUDE.md")?]];
            }
        } else if config.claude_default
            && let Some(home) = &config.home
        {
            let index = out.plans.len();
            configured(
                &mut out,
                ctx,
                home,
                Role::User,
                ".claude/skills",
                ".claude",
                false,
                kind,
            )?;
            if let Some(p) = out.plans.get_mut(index) {
                p.rules = vec![vec![FilePath::parse(".claude/CLAUDE.md")?]];
            }
        }
    }
    Ok(out)
}
