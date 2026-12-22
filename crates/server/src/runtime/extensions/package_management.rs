//! Bounded discovery and accepted package management. No caller-supplied paths.
use super::super::{Error, Result, lifecycle::ConnectionGrant};
use super::{controller_error, registration::Target};
use crate::auth::{Secret, Verifier, verifier};
use serde_json::{Value, json};
use sodashitsu_extension_host::{
    controller::{
        Controller,
        registration::{BoundRegistration, RegistrationTarget},
    },
    store::edit::{ConfigLocation, inspect_in},
    trust::Digest,
};
use sodashitsu_extension_package::{
    CONTAINER_BYTES, Package,
    managed::{CheckedSource, ManagedId, PackageMonitor, Placement, Store},
};
use sodashitsu_persist::{
    file::{self, BoundedFile, ParentDir, ReadPolicy},
    operation::{Context, Outcome},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};
use uuid::Uuid;

const EXPIRES: Duration = Duration::from_secs(300);
const RESPONSE_MAX: usize = 1024 * 1024;
#[derive(Clone)]
struct Candidate {
    owner: Option<Verifier>,
    binding: BoundRegistration,
    source: CheckedSource,
    view: Value,
    digest: Digest,
    expires: Instant,
}
#[derive(Default)]
pub(super) struct Cache(Mutex<BTreeMap<Uuid, Candidate>>);
#[derive(Clone)]
pub(super) struct Roots(Vec<PathBuf>);
impl Roots {
    #[cfg(test)]
    pub(super) fn fixture(root: PathBuf) -> Self {
        Self(vec![root])
    }
    pub fn capture() -> Self {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                #[cfg(target_os = "linux")]
                {
                    nix::unistd::User::from_uid(nix::unistd::getuid())
                        .ok()
                        .flatten()
                        .map(|u| u.dir)
                        .filter(|p| p.is_absolute())
                }
                #[cfg(not(target_os = "linux"))]
                {
                    None
                }
            });
        Self(
            home.into_iter()
                .chain(std::env::current_dir().ok().filter(|p| p.is_absolute()))
                .collect(),
        )
    }
}
#[derive(Clone)]
pub(super) struct Descriptor {
    pub kind: &'static str,
    pub target: Target,
}
impl Descriptor {
    pub fn value(&self) -> Value {
        json!({"kind":self.kind,"target":self.target})
    }
}
pub(in crate::runtime) struct Request {
    pub operation_id: Uuid,
    pub key: String,
    pub digest: Digest,
    pub grant: ConnectionGrant,
    pub enable: bool,
    pub binding: Option<BoundRegistration>,
}
impl Request {
    pub fn check_session(&self, secret: &Secret) -> Result<()> {
        self.grant.check_session(secret)?;
        if !self.grant.normal_session() {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }
}
impl Cache {
    fn get(&self, secret: &Secret, key: &str, digest: Digest) -> Result<Candidate> {
        let id = Uuid::parse_str(key).map_err(|_| Error::InvalidInput)?;
        if id.is_nil() || id.to_string() != key {
            return Err(Error::InvalidInput);
        }
        let mut map = self.0.lock().unwrap_or_else(|p| p.into_inner());
        map.retain(|_, c| c.expires > Instant::now());
        map.get(&id)
            .filter(|c| c.owner == Some(verifier(secret)) && c.digest == digest)
            .cloned()
            .ok_or(Error::NotFound)
    }
    pub fn descriptor(
        &self,
        controller: &Controller,
        secret: &Secret,
        request: &mut Request,
    ) -> Result<Descriptor> {
        if request.enable {
            let d = controller
                .registration(&request.key)
                .ok_or(Error::NotFound)?;
            if d.digest != request.digest || d.entry.package().is_none() {
                return Err(Error::Conflict);
            }
            let binding = binding_for(controller, d.root.as_deref())?;
            let target = Target::from_core(binding.target())?;
            request.binding = Some(binding);
            Ok(Descriptor {
                kind: "package_enable",
                target,
            })
        } else {
            let c = self.get(secret, &request.key, request.digest)?;
            let target = Target::from_core(c.binding.target())?;
            request.binding = Some(c.binding);
            Ok(Descriptor {
                kind: "package_install",
                target,
            })
        }
    }
    pub fn install(
        &self,
        controller: &Controller,
        secret: &Secret,
        request: &Request,
        store: &Store,
    ) -> Result<(
        sodashitsu_extension_host::controller::actions::WriteTicket,
        PackageMonitor,
    )> {
        request.check_session(secret)?;
        let c = self.get(secret, &request.key, request.digest)?;
        if request.binding.as_ref() != Some(&c.binding) {
            return Err(Error::Conflict);
        }
        let mut monitor = None;
        let ticket = controller
            .start_bound_registration_write(
                &request.grant.id().to_string(),
                &c.binding,
                |location| {
                    let (op, m) = store.install_for_registration(location, c.source)?;
                    monitor = Some(m);
                    Ok(op)
                },
            )
            .map_err(controller_error)?;
        Ok((ticket, monitor.ok_or(Error::Internal)?))
    }
    pub fn enable(
        &self,
        controller: &Controller,
        secret: &Secret,
        request: &Request,
        store: &Store,
    ) -> Result<(
        sodashitsu_extension_host::controller::actions::WriteTicket,
        PackageMonitor,
    )> {
        request.check_session(secret)?;
        let d = controller
            .registration(&request.key)
            .ok_or(Error::NotFound)?;
        if d.digest != request.digest || d.entry.package().is_none() {
            return Err(Error::Conflict);
        }
        let binding = request.binding.as_ref().ok_or(Error::Conflict)?;
        if binding.root() != d.root.as_deref() {
            return Err(Error::Conflict);
        }
        let id = ManagedId::parse(d.entry.id()).map_err(|_| Error::InvalidInput)?;
        let mut monitor = None;
        let ticket = controller
            .start_bound_registration_write(&request.grant.id().to_string(), binding, |location| {
                let (op, m) = store.enable_for_registration(location, id, request.digest)?;
                monitor = Some(m);
                Ok(op)
            })
            .map_err(controller_error)?;
        Ok((ticket, monitor.ok_or(Error::Internal)?))
    }
    pub async fn discover(
        &self,
        controller: &Controller,
        secret: &Secret,
        roots: &Roots,
        still_authorized: impl FnOnce() -> bool,
    ) -> Result<Value> {
        let user = controller
            .bind_registration(&RegistrationTarget::User)
            .map_err(controller_error)?;
        let projects = controller.bound_registration_targets();
        let controller2 = controller.clone();
        let roots = roots.clone();
        let op = controller
            .registration_io_pool()
            .start(Duration::from_secs(6), move |ctx| {
                Ok(scan(ctx, &controller2, user, projects, roots))
            })
            .map_err(|_| Error::Busy)?;
        let (found, mut limited) = match op.wait().await {
            Outcome::Finished(Ok(v)) => v?,
            _ => return Err(Error::Unavailable),
        };
        if found
            .iter()
            .any(|c| !controller.registration_binding_is_current(&c.binding))
        {
            return Err(Error::Conflict);
        }
        if !still_authorized() {
            return Err(Error::Unauthorized);
        }
        let mut map = self.0.lock().unwrap_or_else(|p| p.into_inner());
        map.retain(|_, c| c.expires > Instant::now());
        let mut views = Vec::new();
        for mut c in found {
            if !controller.registration_binding_is_current(&c.binding) {
                return Err(Error::Conflict);
            }
            if map.len() >= 128 {
                let oldest = map
                    .iter()
                    .min_by_key(|(_, candidate)| candidate.expires)
                    .map(|(id, _)| *id)
                    .ok_or(Error::Internal)?;
                map.remove(&oldest);
            }
            let mut id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
            for _ in 0..16 {
                if !map.contains_key(&id) {
                    break;
                }
                id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
            }
            if map.contains_key(&id) {
                return Err(Error::Internal);
            }
            c.owner = Some(verifier(secret));
            c.expires = Instant::now() + EXPIRES;
            c.view["key"] = json!(id);
            views.push(c.view.clone());
            map.insert(id, c);
            if serde_json::to_vec(&json!({"candidates":views,"limited":true}))
                .map_err(|_| Error::Internal)?
                .len()
                > RESPONSE_MAX
            {
                map.remove(&id);
                views.pop();
                limited = true;
                break;
            }
        }
        Ok(json!({"candidates":views,"limited":limited}))
    }
}
fn binding_for(controller: &Controller, root: Option<&str>) -> Result<BoundRegistration> {
    match root {
        None => controller
            .bind_registration(&RegistrationTarget::User)
            .map_err(controller_error),
        Some(root) => controller
            .bound_registration_targets()
            .into_iter()
            .find(|b| b.root() == Some(root))
            .ok_or(Error::Conflict),
    }
}
fn scan(
    ctx: &Context,
    controller: &Controller,
    user: BoundRegistration,
    projects: Vec<BoundRegistration>,
    roots: Roots,
) -> Result<(Vec<Candidate>, bool)> {
    let cutoff = Instant::now() + Duration::from_secs(4);
    let mut places: Vec<(PathBuf, BoundRegistration)> = projects
        .into_iter()
        .filter_map(|b| Some((PathBuf::from(b.root()?), b.clone())))
        .collect();
    let project_paths: BTreeSet<PathBuf> = places.iter().map(|(p, _)| p.clone()).collect();
    for path in roots.0 {
        let Ok(path) = file::canonicalize(ctx, &path) else {
            continue;
        };
        if !project_paths.contains(&path) && !places.iter().any(|(p, _)| p == &path) {
            places.push((path, user.clone()));
        }
    }
    let mut found = Vec::new();
    let mut limited = false;
    let mut attempts = 0usize;
    let mut bytes = 0usize;
    let mut inspected: BTreeMap<PathBuf, Option<BTreeSet<(String, String)>>> = BTreeMap::new();
    for (root, binding) in places {
        if !controller.registration_binding_is_current(&binding) {
            continue;
        }
        let location: ConfigLocation = controller.registration_location(&binding);
        let installed = inspected.entry(location.path()).or_insert_with(|| {
            inspect_in(ctx, &location).ok().map(|v| {
                v.document()
                    .entries()
                    .iter()
                    .filter_map(|e| {
                        e.package()
                            .map(|p| (e.id().to_owned(), p.digest().to_owned()))
                    })
                    .collect()
            })
        });
        let Some(installed) = installed.as_ref() else {
            continue;
        };
        let Ok(base) = ParentDir::open_exact(ctx, &root) else {
            continue;
        };
        for placement in [
            Placement::Root,
            Placement::Plugins,
            Placement::SodaPlugins,
            Placement::SodaPackages,
        ] {
            if !controller.registration_binding_is_current(&binding) {
                return Err(Error::Conflict);
            }
            if Instant::now() >= cutoff
                || attempts >= 64
                || found.len() >= 64
                || bytes >= 128 * 1024 * 1024
            {
                limited = true;
                break;
            }
            let components: &[&str] = match placement {
                Placement::Root => &[],
                Placement::Plugins => &["plugins"],
                Placement::SodaPlugins => &[".soda", "plugins"],
                Placement::SodaPackages => &[".soda", "packages"],
            };
            let mut dirs = vec![base.duplicate(ctx).map_err(|_| Error::Unavailable)?];
            let mut failed = false;
            for component in components {
                match ParentDir::open_child(ctx, dirs.last().unwrap(), Path::new(component)) {
                    Ok(d) => dirs.push(d),
                    Err(_) => {
                        failed = true;
                        break;
                    }
                }
            }
            if failed {
                continue;
            }
            let dir = dirs.last().unwrap();
            let Ok(names) = dir.names(ctx, 256, 1024 * 1024, cutoff) else {
                continue;
            };
            limited |= names.limited;
            for name in names.names {
                if !controller.registration_binding_is_current(&binding) {
                    return Err(Error::Conflict);
                }
                if Instant::now() >= cutoff
                    || attempts >= 64
                    || found.len() >= 64
                    || bytes >= 128 * 1024 * 1024
                {
                    limited = true;
                    break;
                }
                let Some(text) = name.to_str() else { continue };
                if !text.ends_with(".sodaplugin") {
                    continue;
                }
                attempts += 1;
                // Reserve the whole bounded read including its overflow byte, even
                // when a concurrent edit makes read_stable fail.
                let remaining = 128 * 1024 * 1024usize - bytes;
                let Ok(entry) = dir.entry_metadata(ctx, Path::new(&name)) else {
                    continue;
                };
                let Ok(length) = usize::try_from(entry.len) else {
                    continue;
                };
                if length > CONTAINER_BYTES {
                    continue;
                }
                let Some(reserved) = length.checked_add(1) else {
                    continue;
                };
                if reserved > remaining {
                    limited = true;
                    continue;
                }
                let Ok(policy) = ReadPolicy::private(length) else {
                    continue;
                };
                let Ok(file) = BoundedFile::open_at(ctx, dir, Path::new(&name), policy) else {
                    continue;
                };
                let meta = file.metadata();
                if entry != meta {
                    continue;
                }
                bytes += reserved;
                let Ok(raw) = file.read_stable(ctx) else {
                    continue;
                };
                if dir
                    .entry_metadata(ctx, Path::new(&name))
                    .ok()
                    .map(|m| m.identity)
                    != Some(meta.identity)
                    || dirs.iter().any(|d| d.verify_current(ctx).is_err())
                {
                    continue;
                }
                let Ok(package) = Package::parse(&raw) else {
                    continue;
                };
                if installed.contains(&(
                    package.manifest().id().to_owned(),
                    package.digest().to_owned(),
                )) {
                    continue;
                }
                let Some(digest) = Digest::from_hex(package.digest()) else {
                    continue;
                };
                let ids = dirs.iter().map(ParentDir::identity).collect();
                let Ok(source) = CheckedSource::new(
                    root.clone(),
                    placement,
                    ids,
                    name.clone(),
                    meta.identity,
                    digest,
                ) else {
                    continue;
                };
                let manifest = package.manifest().as_value();
                let mut path = root.clone();
                for component in components {
                    path.push(component);
                }
                path.push(&name);
                if path.to_str().is_none_or(|p| p.len() > 4096) {
                    continue;
                }
                let target = Target::from_core(binding.target())?;
                let view = json!({"key":null,"digest":package.digest(),"path":path.to_string_lossy(),"target":target,"root":binding.root(),"id":package.manifest().id(),"version":package.manifest().version(),"name":package.manifest().name(),"description":manifest["description"],"allow":manifest["allow"],"files":package.files().len()});
                found.push(Candidate {
                    owner: None,
                    binding: binding.clone(),
                    source,
                    view,
                    digest,
                    expires: Instant::now(),
                });
            }
        }
    }
    Ok((found, limited))
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    use super::*;
    use sodashitsu_extension_host::controller::Options;
    use sodashitsu_extension_package::{Builder, Manifest};
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    #[tokio::test]
    async fn discovery_is_shallow_and_candidates_are_owned_by_session() {
        let root = std::env::temp_dir().join(format!(
            "soda-package-discover-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let manifest = Manifest::parse(json!({"schema_version":1,"id":"fixture","version":"1.0.0","name":"Fixture","description":"inert","execution":{"kind":"native","entry":"program","target":{"os":"linux","arch":std::env::consts::ARCH}},"files":[{"path":"program","executable":true}]}).to_string().as_bytes()).unwrap();
        let mut builder = Builder::new(manifest);
        builder.push("program", b"inert").unwrap();
        let bundle = builder.finish().unwrap();
        let path = root.join("fixture.sodaplugin");
        std::fs::write(&path, &bundle).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let nested = root.join("packages");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&nested)
            .unwrap();
        std::fs::write(nested.join("hidden.sodaplugin"), &bundle).unwrap();
        let controller =
            Controller::new(Options::new(root.clone(), root.clone(), root.clone())).unwrap();
        controller.start().await.unwrap();
        let cache = Cache::default();
        let denied = Secret::from_bytes([3; 32]);
        assert!(matches!(
            cache
                .discover(&controller, &denied, &Roots(vec![root.clone()]), || false)
                .await,
            Err(Error::Unauthorized)
        ));
        assert!(cache.0.lock().unwrap().is_empty());
        let owner = Secret::from_bytes([1; 32]);
        let other = Secret::from_bytes([2; 32]);
        let result = cache
            .discover(&controller, &owner, &Roots(vec![root.clone()]), || true)
            .await
            .unwrap();
        assert_eq!(result["candidates"].as_array().unwrap().len(), 1);
        let candidate = &result["candidates"][0];
        assert_eq!(candidate["target"], json!({"scope":"user"}));
        let key = candidate["key"].as_str().unwrap();
        let digest = Digest::from_hex(candidate["digest"].as_str().unwrap()).unwrap();
        assert!(cache.get(&owner, key, digest).is_ok());
        assert!(matches!(
            cache.get(&other, key, digest),
            Err(Error::NotFound)
        ));
        controller.stop().await;
        std::fs::remove_dir_all(root).unwrap();
    }
}
