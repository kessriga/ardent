use crate::{Bindings, Conflict, Coverage, Dependency, Diagnostics, Evidence, Part, Site};
use std::collections::BTreeSet;

impl Evidence {
    /// A matching pair of partial reference sets cannot establish that a move is safe.
    pub fn require_complete(&self) -> Result<(), Conflict> {
        match &self.coverage {
            Coverage::Complete => Ok(()),
            Coverage::Incomplete(reason) => Err(Conflict::Incomplete(reason.clone())),
        }
    }

    /// Compare both snapshots using the host's approved byte mapping.
    pub fn verify(
        self,
        projected: Self,
        removed_imports: impl IntoIterator<Item = Site>,
        translate: impl Fn(Site) -> Result<Site, Conflict>,
    ) -> Result<(), Conflict> {
        self.require_complete()?;
        projected.require_complete()?;
        if self.root != projected.root {
            return Err(Conflict::Resolution("Move changes the owning crate".into()));
        }
        match (self.owner, projected.owner) {
            (None, None) => {}
            (Some(before), Some(after)) => before.verify(after, &translate)?,
            _ => {
                return Err(Conflict::Resolution(
                    "Move changes Rust declaration kind".into(),
                ));
            }
        }
        let removed = removed_imports.into_iter().collect();
        self.production
            .verify(projected.production, &removed, &translate)?;
        self.tests.verify(projected.tests, &removed, &translate)
    }
}

impl Bindings {
    pub(crate) fn verify(
        mut self,
        projected: Self,
        removed: &BTreeSet<Site>,
        translate: &impl Fn(Site) -> Result<Site, Conflict>,
    ) -> Result<(), Conflict> {
        compare(self.globs, projected.globs, translate, "glob import")?;
        self.affected
            .retain(|binding| !removed.contains(&binding.usage));
        compare(
            self.affected,
            projected.affected,
            translate,
            "binding after a visibility change",
        )?;
        self.diagnostics
            .verify(projected.diagnostics, removed, translate)?;
        let mut arguments = projected.trait_arguments;
        for (site, build, mut types) in self.trait_arguments {
            for ty in &mut types {
                Part::translate(ty, translate)?;
            }
            let mapped = translate(site)?;
            if !arguments.remove(&(mapped.clone(), build, types)) {
                return Err(changed("call's trait arguments", mapped));
            }
        }
        if let Some((site, ..)) = arguments.pop_first() {
            return Err(changed("call's trait arguments", site));
        }
        let mut callers = projected.callers;
        for caller in self.callers {
            let translated = translate(caller)?;
            if !callers.remove(&translated) {
                return Err(Conflict::Resolution(format!(
                    "Move loses a caller in {} at byte {}",
                    translated.file, translated.start
                )));
            }
        }
        if !callers.is_empty() {
            return Err(Conflict::Resolution(
                "Move captures an unrelated caller".into(),
            ));
        }
        compare(
            self.dependencies,
            projected.dependencies,
            translate,
            "dependency",
        )
    }
}

fn compare(
    before: BTreeSet<Dependency>,
    mut after: BTreeSet<Dependency>,
    translate: &impl Fn(Site) -> Result<Site, Conflict>,
    kind: &str,
) -> Result<(), Conflict> {
    for Dependency { usage, target } in before {
        let mapped = Dependency {
            usage: translate(usage)?,
            target: translate(target)?,
        };
        if !after.remove(&mapped) {
            return Err(changed(kind, mapped.usage));
        }
    }
    if let Some(extra) = after.pop_first() {
        return Err(changed(kind, extra.usage));
    }
    Ok(())
}

fn changed(kind: &str, usage: Site) -> Conflict {
    Conflict::Resolution(format!(
        "Move changes a {kind} in {} at byte {}",
        usage.file, usage.start
    ))
}

impl Diagnostics {
    fn verify(
        self,
        mut projected: Self,
        removed: &BTreeSet<Site>,
        translate: &impl Fn(Site) -> Result<Site, Conflict>,
    ) -> Result<(), Conflict> {
        for (site, build, kind) in self.errors {
            // A diagnostic can span an entire expression with a length-changing repair inside it.
            let start = translate(Site {
                end: site.start,
                ..site.clone()
            })?;
            let end = translate(Site {
                start: site.end,
                ..site
            })?;
            if start.file == end.file && start.start <= end.end {
                projected.errors.remove(&(
                    Site {
                        end: end.end,
                        ..start
                    },
                    build,
                    kind,
                ));
            }
        }
        if let Some((site, build, kind)) = projected.errors.pop_first() {
            return Err(Conflict::Resolution(format!(
                "Move introduces {kind} in {} at byte {} ({build:?} build)",
                site.file, site.start
            )));
        }
        for binding in self.shadowed {
            projected.shadowed.remove(&translate(binding)?);
        }
        if let Some(site) = projected.shadowed.pop_first() {
            return Err(Conflict::Resolution(format!(
                "Move makes a binding shadow a static in {} at byte {}",
                site.file, site.start
            )));
        }
        for import in self.used_imports {
            if removed.contains(&import) {
                continue;
            }
            let mapped = translate(import)?;
            if !projected.used_imports.contains(&mapped) {
                return Err(Conflict::Resolution(format!(
                    "Move leaves an unused import in {} at byte {}",
                    mapped.file, mapped.start
                )));
            }
        }
        Ok(())
    }
}
