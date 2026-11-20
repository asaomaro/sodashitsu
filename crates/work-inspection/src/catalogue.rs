use crate::{
    Diagnostic, DiagnosticCode, Error, Expiry, FilePath, Id, InspectReply, Kind, Result, Role,
    Rule, Skill, TrustedSources,
    io::{self, Directory, Guard},
    limits, metadata,
    sources::{self, Plan},
};
use sodashitsu_persist::{file::FileType, operation::Context};
use sodashitsu_workspace_files::{ProjectSpec, RelativePath};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Instant,
};

pub(crate) struct Item {
    pub id: Id,
    pub guard: Guard,
    pub skill: bool,
    pub probes: Vec<Probe>,
}
pub(crate) struct Probe {
    pub root: usize,
    pub path: FilePath,
    pub guard: Option<Guard>,
}
impl Probe {
    fn verify(&self, ctx: &Context, roots: &[Plan]) -> Result<()> {
        if let Some(g) = &self.guard {
            g.verify(ctx, &roots[g.root].project)
        } else if io::entry(ctx, &roots[self.root].project, &self.path)
            .map_err(io::changed)?
            .is_some()
        {
            Err(Error::Changed)
        } else {
            Ok(())
        }
    }
    fn bytes(&self) -> usize {
        self.path.as_str().len() + self.guard.as_ref().map_or(0, Guard::bytes) + 32
    }
}
/// Trusted IO result, not deserializable or usable as caller authority.
/// ```compile_fail
/// let _: sodashitsu_work_inspection::Catalogue = serde_json::from_str("{}").unwrap();
/// ```
pub struct Catalogue {
    pub(crate) project: ProjectSpec,
    pub(crate) roots: Vec<Plan>,
    pub(crate) directories: Vec<(usize, Directory)>,
    pub(crate) items: Vec<Item>,
    boundary: Vec<sources::Marker>,
    probes: Vec<Probe>,
    absent: Vec<sources::AbsentRoot>,
    kind: Kind,
    skills: Vec<Skill>,
    rules: Vec<Rule>,
    diagnostics: BTreeMap<DiagnosticCode, u32>,
    duplicates: u32,
    bytes: usize,
}
impl Catalogue {
    pub fn logical_bytes(&self) -> usize {
        self.bytes
    }
    pub fn reply(&self, id: Id, workspace: Id, expiry: Expiry) -> Result<InspectReply> {
        InspectReply::new(
            id,
            workspace,
            self.kind,
            expiry,
            !self.diagnostics.is_empty(),
            self.diagnostics
                .iter()
                .map(|(c, n)| Diagnostic::new(*c, *n))
                .collect::<Result<_>>()?,
            self.duplicates,
            self.skills.clone(),
            self.rules.clone(),
        )
    }
    pub(crate) fn diagnostic(&mut self, code: DiagnosticCode, n: u32) {
        if n > 0 {
            let count = self.diagnostics.entry(code).or_default();
            *count = count.saturating_add(n).min(4096);
        }
    }
    fn charge(&mut self, n: usize) -> bool {
        if n > limits::CATALOGUE_BYTES.saturating_sub(self.bytes) {
            self.diagnostic(DiagnosticCode::Limit, 1);
            false
        } else {
            self.bytes += n;
            true
        }
    }
    pub(crate) fn verify(&self, ctx: &Context) -> Result<()> {
        io::root(ctx, &self.project).map_err(io::changed)?;
        for marker in &self.boundary {
            marker.verify(ctx)?;
        }
        for missing in &self.absent {
            missing.verify(ctx)?;
        }
        for p in &self.roots {
            io::root(ctx, &p.project).map_err(io::changed)?;
        }
        for (i, d) in &self.directories {
            d.verify(ctx, &self.roots[*i].project)?;
        }
        for item in &self.items {
            item.guard
                .verify(ctx, &self.roots[item.guard.root].project)?;
            for probe in &item.probes {
                probe.verify(ctx, &self.roots)?;
            }
        }
        for probe in &self.probes {
            probe.verify(ctx, &self.roots)?;
        }
        io::root(ctx, &self.project).map_err(io::changed)?;
        ctx.ensure_live().map_err(io::persistence)
    }
}
fn id() -> Result<Id> {
    Id::parse(
        &sodashitsu_domain::new_id()
            .map_err(|_| Error::Internal)?
            .to_string(),
    )
}
fn recover(c: &mut Catalogue, e: Error, metadata: bool) -> Result<()> {
    match e {
        Error::Cancelled | Error::TimedOut | Error::Changed | Error::Internal => Err(e),
        Error::NotFound => Ok(()),
        Error::Unsupported => {
            c.diagnostic(DiagnosticCode::Unsupported, 1);
            Ok(())
        }
        Error::Invalid if metadata => {
            c.diagnostic(DiagnosticCode::InvalidMetadata, 1);
            Ok(())
        }
        Error::Limit => {
            c.diagnostic(DiagnosticCode::Limit, 1);
            Ok(())
        }
        _ => {
            c.diagnostic(DiagnosticCode::Unreadable, 1);
            Ok(())
        }
    }
}
struct Scan<'a> {
    ctx: &'a Context,
    cutoff: Instant,
    c: Catalogue,
    enumerated: usize,
    name_bytes: usize,
    seen: BTreeSet<(u64, u64)>,
}
fn rule_budget(plan: &Plan) -> usize {
    plan.rules
        .iter()
        .flatten()
        .map(|path| Guard::maximum_bytes(path) + path.as_str().len() + 128)
        .sum()
}
fn rule_charge(used: &mut usize, budget: usize, n: usize) -> Result<()> {
    *used = used.checked_add(n).ok_or(Error::Internal)?;
    if *used > budget {
        return Err(Error::Internal);
    }
    Ok(())
}
impl Scan<'_> {
    fn done(&mut self) -> Result<bool> {
        self.ctx.ensure_live().map_err(io::persistence)?;
        if Instant::now() >= self.cutoff {
            self.c.diagnostic(DiagnosticCode::Limit, 1);
            Ok(true)
        } else {
            Ok(false)
        }
    }
    fn walk(
        &mut self,
        root: usize,
        path: RelativePath,
        source_prefix: &str,
        depth: usize,
    ) -> Result<()> {
        if self.done()? {
            return Ok(());
        }
        if self.c.skills.len() >= limits::SKILLS {
            self.c.diagnostic(DiagnosticCode::Limit, 1);
            return Ok(());
        }
        let p = self.c.roots[root].project.clone();
        let directory = match Directory::capture(self.ctx, &p, path.clone()) {
            Ok(d) => d,
            Err(e) => return recover(&mut self.c, e, false),
        };
        if depth == 0 {
            if !self.c.charge(directory.bytes() + 16) {
                return Ok(());
            }
            self.c.directories.push((root, directory.clone()));
        }
        let skill_path = io::joined(path.as_str(), "SKILL.md")?;
        match Guard::capture(self.ctx, root, &p, skill_path, limits::SKILL_BYTES) {
            Ok((guard, data)) => {
                let key = (
                    guard.metadata.identity.device,
                    guard.metadata.identity.inode,
                );
                if self.seen.contains(&key) {
                    self.c.duplicates += 1;
                    return Ok(());
                }
                let directory_name = path
                    .as_str()
                    .rsplit('/')
                    .find(|s| !s.is_empty())
                    .or_else(|| p.root().file_name().and_then(|n| n.to_str()))
                    .unwrap_or("skills");
                let parsed = match metadata::parse(data.text.as_str(), self.c.kind, directory_name)
                {
                    Ok(m) => m,
                    Err(e) => return recover(&mut self.c, e, true),
                };
                let relative = if source_prefix.is_empty() {
                    guard.path.as_str()
                } else {
                    guard
                        .path
                        .as_str()
                        .strip_prefix(source_prefix)
                        .and_then(|s| s.strip_prefix('/'))
                        .ok_or(Error::Internal)?
                };
                let item_id = id()?;
                let dto = Skill::new(
                    item_id,
                    parsed.name,
                    parsed.description,
                    self.c.roots[root].source.clone(),
                    FilePath::parse(relative)?,
                    guard.version.clone(),
                    parsed.name_default,
                    parsed.description_default,
                    parsed.nonstandard_name,
                )?;
                let cost = guard.bytes()
                    + dto.path().as_str().len()
                    + dto.name().len()
                    + dto.description().len()
                    + 256;
                if !self.c.charge(cost) {
                    return Ok(());
                }
                self.seen.insert(key);
                self.c.skills.push(dto);
                self.c.items.push(Item {
                    id: item_id,
                    guard,
                    skill: true,
                    probes: vec![],
                });
                return Ok(());
            }
            Err(Error::NotFound) => {}
            Err(e) => return recover(&mut self.c, e, true),
        }
        if depth >= limits::DEPTH {
            self.c.diagnostic(DiagnosticCode::Limit, 1);
            return Ok(());
        }
        if self.enumerated >= limits::VISITS || self.name_bytes >= 128 * 1024 {
            self.c.diagnostic(DiagnosticCode::Limit, 1);
            return Ok(());
        }
        let mut names = {
            let dirs = io::chain(self.ctx, &p, &path)?;
            let names = dirs
                .last()
                .unwrap()
                .names(
                    self.ctx,
                    limits::VISITS - self.enumerated,
                    128 * 1024 - self.name_bytes,
                    self.cutoff,
                )
                .map_err(io::persistence)?;
            directory.verify(self.ctx, &p)?;
            names
        };
        if names.limited {
            self.c.diagnostic(DiagnosticCode::Limit, 1);
        }
        self.enumerated += names.names.len();
        self.name_bytes += names
            .names
            .iter()
            .map(|n| n.as_encoded_bytes().len())
            .sum::<usize>();
        // Compare directory prefixes including '/', before descending/admission:
        // a-b/SKILL.md precedes a/z/SKILL.md, despite "a" preceding "a-b".
        names.names.sort_by(|a, b| {
            a.as_encoded_bytes()
                .iter()
                .copied()
                .chain(std::iter::once(b'/'))
                .cmp(
                    b.as_encoded_bytes()
                        .iter()
                        .copied()
                        .chain(std::iter::once(b'/')),
                )
        });
        for name in names.names {
            if self.done()? {
                break;
            }
            let Some(name) = name
                .to_str()
                .filter(|n| !n.eq_ignore_ascii_case(".git") && !n.starts_with(".soda-tmp-"))
            else {
                self.c.diagnostic(DiagnosticCode::Unsupported, 1);
                continue;
            };
            let child = match io::joined(path.as_str(), name) {
                Ok(p) => p,
                Err(_) => {
                    self.c.diagnostic(DiagnosticCode::Unsupported, 1);
                    continue;
                }
            };
            let m = {
                let dirs = io::chain(self.ctx, &p, &path)?;
                dirs.last()
                    .unwrap()
                    .entry_metadata(self.ctx, Path::new(name))
                    .map_err(io::persistence)
            };
            match m {
                Ok(m) if m.file_type == FileType::Directory => self.walk(
                    root,
                    RelativePath::parse(child.as_str())?,
                    source_prefix,
                    depth + 1,
                )?,
                Ok(m) if m.file_type == FileType::Regular && m.links == 1 => {}
                Ok(_) => self.c.diagnostic(DiagnosticCode::Unsupported, 1),
                Err(e) => recover(&mut self.c, e, false)?,
            }
        }
        directory.verify(self.ctx, &p)?;
        Ok(())
    }
    fn rules(&mut self, root: usize, reserved: usize) -> Result<()> {
        let mut used = 0;
        let p = self.c.roots[root].project.clone();
        let groups = self.c.roots[root].rules.clone();
        for group in groups {
            if self.done()? {
                break;
            }
            if self.c.rules.len() >= limits::RULES {
                self.c.diagnostic(DiagnosticCode::Limit, 1);
                break;
            }
            let mut probes = vec![];
            for path in group {
                match Guard::capture(
                    self.ctx,
                    root,
                    &p,
                    path.clone(),
                    sodashitsu_workspace_files::limits::TEXT_BYTES,
                ) {
                    Ok((guard, data)) if !data.text.as_str().is_empty() => {
                        let prefix = &self.c.roots[root].display_prefix;
                        let relative = if prefix.is_empty() {
                            guard.path.as_str()
                        } else {
                            guard
                                .path
                                .as_str()
                                .strip_prefix(prefix)
                                .and_then(|s| s.strip_prefix('/'))
                                .ok_or(Error::Internal)?
                        };
                        let item_id = id()?;
                        let dto = Rule::new(
                            item_id,
                            self.c.roots[root].source.clone(),
                            FilePath::parse(relative)?,
                            guard.version.clone(),
                        )?;
                        let cost = guard.bytes()
                            + dto.path().as_str().len()
                            + 128
                            + probes.iter().map(Probe::bytes).sum::<usize>();
                        rule_charge(&mut used, reserved, cost)?;
                        self.c.rules.push(dto);
                        self.c.items.push(Item {
                            id: item_id,
                            guard,
                            skill: false,
                            probes: std::mem::take(&mut probes),
                        });
                        break;
                    }
                    Ok((guard, _)) => probes.push(Probe {
                        root,
                        path,
                        guard: Some(guard),
                    }),
                    Err(Error::NotFound) => probes.push(Probe {
                        root,
                        path,
                        guard: None,
                    }),
                    Err(e) => {
                        recover(&mut self.c, e, false)?;
                        break;
                    }
                }
            }
            if !probes.is_empty() {
                let bytes = probes.iter().map(Probe::bytes).sum();
                rule_charge(&mut used, reserved, bytes)?;
                self.c.probes.extend(probes);
            }
        }
        // All adopted sources prepaid their worst rule snapshot before any IO.
        // Unused capacity is returned before skills are admitted.
        self.c.bytes -= reserved - used;
        Ok(())
    }
}
pub fn inspect(
    ctx: &Context,
    project: ProjectSpec,
    kind: Kind,
    config: &TrustedSources,
    cutoff: Instant,
) -> Result<Catalogue> {
    let plans = sources::discover(ctx, &project, kind, config)?;
    inspect_plans(ctx, project, kind, plans, cutoff)
}

/// Inspect candidates only inside the already chosen project root.
pub fn inspect_fixed(
    ctx: &Context,
    project: ProjectSpec,
    kind: Kind,
    cutoff: Instant,
) -> Result<Catalogue> {
    let plans = sources::fixed_project(&project, kind)?;
    inspect_plans(ctx, project, kind, plans, cutoff)
}

fn inspect_plans(
    ctx: &Context,
    project: ProjectSpec,
    kind: Kind,
    plans: sources::Plans,
    cutoff: Instant,
) -> Result<Catalogue> {
    let mut scan = Scan {
        ctx,
        cutoff,
        c: Catalogue {
            project,
            roots: vec![],
            directories: vec![],
            items: vec![],
            boundary: vec![],
            probes: vec![],
            absent: vec![],
            kind,
            skills: vec![],
            rules: vec![],
            diagnostics: BTreeMap::new(),
            duplicates: 0,
            bytes: 128,
        },
        enumerated: 0,
        name_bytes: 0,
        seen: BTreeSet::new(),
    };
    let project_bytes = scan.c.project.root().as_os_str().as_encoded_bytes().len() + 64;
    if !scan.c.charge(project_bytes) {
        return Err(Error::Limit);
    }
    let boundary_bytes = plans.boundary.iter().map(sources::Marker::bytes).sum();
    if !scan.c.charge(boundary_bytes) {
        return Err(Error::Limit);
    }
    scan.c.boundary = plans.boundary;
    // Fixed startup inputs provide at most three distinct absent roots; their
    // bounded paths, PJ and <=17 boundary stamps fit before source admission.
    let absent_bytes = plans.absent.iter().map(sources::AbsentRoot::bytes).sum();
    if !scan.c.charge(absent_bytes) {
        return Err(Error::Limit);
    }
    scan.c.absent = plans.absent;
    for (code, count) in plans.diagnostics {
        scan.c.diagnostic(code, count);
    }
    let mut rule_budgets = vec![];
    for plan in plans.plans {
        if scan.c.roots.len() >= limits::SOURCES {
            scan.c.diagnostic(DiagnosticCode::Limit, 1);
            break;
        }
        let cost = plan.project.root().as_os_str().as_encoded_bytes().len()
            + plan.skills.as_str().len()
            + plan.display_prefix.len()
            + plan
                .rules
                .iter()
                .flatten()
                .map(|p| p.as_str().len() + 32)
                .sum::<usize>()
            + 256;
        let reserved = rule_budget(&plan);
        if !scan.c.charge(cost + reserved) {
            break;
        }
        scan.c.roots.push(plan);
        rule_budgets.push(reserved);
    }
    let mut rule_order: Vec<_> = (0..scan.c.roots.len())
        .filter(|i| *scan.c.roots[*i].source.role() != Role::Project)
        .collect();
    rule_order.extend(
        (0..scan.c.roots.len())
            .rev()
            .filter(|i| *scan.c.roots[*i].source.role() == Role::Project),
    );
    for root in rule_order {
        scan.rules(root, rule_budgets[root])?;
    }
    for root in 0..scan.c.roots.len() {
        let path = scan.c.roots[root].skills.clone();
        let prefix = path.as_str().to_owned();
        scan.walk(root, path, &prefix, 0)?;
    }
    scan.c.verify(ctx)?;
    Ok(scan.c)
}

#[cfg(all(test, target_os = "linux"))]
pub(crate) mod tests;
