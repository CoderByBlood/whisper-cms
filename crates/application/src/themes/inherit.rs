//! A child theme and its parent, made into the one theme that shows a site (specs/033-child-themes
//! research R3 to R9): what the child does not have is the parent's.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use domain::configuration::InvalidValue;
use domain::extension::{
    EXTENSIONS_DIRECTORY, ExtensionKind, ExtensionVersion, FileList, FileRole, Manifest,
    PackageLimits, PackagePath, Templates,
};
use domain::policy::ExtensionId;
use domain::proposal::AcceptanceRules;
use domain::setting::{FileValues, SettingDeclarations};
use domain::template::TemplateName;
use domain::theme::inheritance::{Merged, Origin, merge};
use domain::theme::{AssetPath, Assets};

use crate::configuration::load::read_problems;
use crate::configuration::walk::{Layer, Walk};
use crate::configuration::{ConfigurationFiles, Invalid, Problem, ProblemCode, SourceFile};
use crate::extensions::{
    CheckError, CheckedPackage, DEFAULTS, DISCOVERY, MANIFEST_SCHEMA, MEDIA_LISTS, Notice,
    PARENT_ID, PARENT_VERSION, PackageFiles, Places, RefusedPackage, at, child_defaults,
    later_values, never_used, not_offered, unmatched,
};
use crate::templates::{TemplateEngine, TemplateSource};

/// What resolving needs of the package of a theme.
#[derive(Clone, Debug, PartialEq)]
pub struct Parts {
    /// Its folder.
    pub(crate) folder: PathBuf,
    /// What its manifest says.
    pub(crate) manifest: Manifest,
    /// The manifest as it is written, for the places of problems.
    pub(crate) document: SourceFile,
    /// The bytes of its templates.
    pub(crate) templates: BTreeMap<PackagePath, Vec<u8>>,
    /// Its files.
    pub(crate) files: FileList,
    /// The bytes that each of them has.
    pub(crate) sizes: BTreeMap<PackagePath, u64>,
}

impl Parts {
    /// Those of the `package` at `folder`, exactly as they were checked.
    ///
    /// # Errors
    ///
    /// [`CheckError::Refused`] when a file is no longer what was checked.
    pub fn read(
        files: &impl PackageFiles,
        documents: &impl ConfigurationFiles,
        folder: &Path,
        package: &CheckedPackage,
    ) -> Result<Self, CheckError> {
        let mut templates = BTreeMap::new();
        let mut written = Vec::new();
        for (path, _) in package.files().iter() {
            match path.role() {
                Some(FileRole::Template) => {
                    templates.insert(path.clone(), package.read(files, folder, path)?);
                }
                Some(FileRole::Manifest) => written = package.read(files, folder, path)?,
                _ => {}
            }
        }
        let file = at(folder, PackagePath::MANIFEST);
        let document = documents
            .parse(&file, &written)
            .map_err(|error| CheckError::Refused(Invalid::new(read_problems(&file, error))))?;
        Ok(Self {
            folder: folder.to_owned(),
            manifest: package.manifest().clone(),
            document,
            templates,
            files: package.files().clone(),
            sizes: package.sizes().clone(),
        })
    }

    /// What its manifest says.
    #[must_use]
    pub const fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// Its folder.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The paths of its templates and assets.
    pub(crate) fn presentation(&self) -> impl Iterator<Item = &PackagePath> {
        let shown =
            |path: &&PackagePath| matches!(path.role(), Some(FileRole::Template | FileRole::Asset));
        self.files.iter().map(|(path, _)| path).filter(shown)
    }

    /// Its templates, by name.
    fn named(&self) -> Vec<(TemplateName, Template<'_>)> {
        let templates = self.templates.iter().filter_map(|(path, text)| {
            let file = at(&self.folder, path.as_str());
            TemplateName::of(path).map(|name| (name, Template { path, file, text }))
        });
        templates.collect()
    }
}

/// A template of a package.
#[derive(Clone)]
struct Template<'a> {
    path: &'a PackagePath,
    file: PathBuf,
    text: &'a [u8],
}

/// Why a child theme and its parent cannot show a site together.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the theme `{child}` cannot be shown with its parent")]
pub struct Unfit {
    /// The child.
    pub child: ExtensionId,
    /// Every problem.
    pub problems: Invalid,
}

/// A child theme and its parent as one theme, whose compiled templates are `T`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTheme<T> {
    /// The child: its name and its version.
    pub child: (ExtensionId, ExtensionVersion),
    /// The parent, whose code runs: its name and its version.
    pub code: (ExtensionId, ExtensionVersion),
    /// The compiled templates, if there are any.
    pub templates: Option<Arc<T>>,
    /// Whose each template is.
    pub origins: Merged<TemplateName, ()>,
    /// The assets, and whose each is.
    pub assets: Assets,
    /// How templates are chosen, and which ones authors can choose.
    pub said: Templates,
    /// What it accepts of what plugins propose.
    pub accepts: AcceptanceRules,
    /// What the child gives the settings of the parent.
    pub defaults: FileValues,
    /// The settings of both, those of the child first.
    pub settings: SettingDeclarations,
    /// The files of the child that take the place of one of the parent.
    pub overrides: Vec<PackagePath>,
    /// The other files that the child shows the site with.
    pub adds: Vec<PackagePath>,
    /// What the author of the child may want to know.
    pub notices: Vec<Notice>,
    /// The lists of media of an item, `gallery` and `attachments`, that none of its templates names.
    pub never_named: Vec<&'static str>,
}

impl<T> ResolvedTheme<T> {
    /// The name of the theme that has the part with this `origin`.
    #[must_use]
    pub const fn theme_of(&self, origin: Origin) -> &ExtensionId {
        match origin {
            Origin::Child => &self.child.0,
            Origin::Parent => &self.code.0,
        }
    }

    /// A copy of this that has the compiled templates, which this has no more.
    pub(crate) fn take_templates(&mut self) -> Self {
        let templates = self.templates.take();
        Self {
            child: self.child.clone(),
            code: self.code.clone(),
            templates,
            origins: self.origins.clone(),
            assets: self.assets.clone(),
            said: self.said.clone(),
            accepts: self.accepts.clone(),
            defaults: self.defaults.clone(),
            settings: self.settings.clone(),
            overrides: self.overrides.clone(),
            adds: self.adds.clone(),
            notices: self.notices.clone(),
            never_named: self.never_named.clone(),
        }
    }

    /// What the two say together, whose manifests are `child` and `parent`: the name and what is said of the look are
    /// the child's, the code is the parent's, and what either asks for is asked for.
    #[must_use]
    pub fn manifest(&self, child: Manifest, parent: &Manifest) -> Manifest {
        let mut whole = child;
        for (capability, need) in &parent.capabilities {
            whole.capabilities.entry(*capability).or_insert(*need);
        }
        whole.settings = self.settings.clone();
        whole.routes.clone_from(&parent.routes);
        whole.events.clone_from(&parent.events);
        whole.templates = self.said.clone();
        whole.accepts = self.accepts.clone();
        whole.crawlers.clone_from(&parent.crawlers);
        whole
    }

    /// This, without its compiled templates.
    #[must_use]
    pub fn without_templates<U>(self) -> ResolvedTheme<U> {
        ResolvedTheme {
            child: self.child,
            code: self.code,
            templates: None,
            origins: self.origins,
            assets: self.assets,
            said: self.said,
            accepts: self.accepts,
            defaults: self.defaults,
            settings: self.settings,
            overrides: self.overrides,
            adds: self.adds,
            notices: self.notices,
            never_named: self.never_named,
        }
    }
}

/// The parent that the manifest of the theme `theme` below `top` names, before anything of it is checked.
/// `None` for anything that cannot be read, whose problem the check of the package tells.
#[must_use]
pub fn parent_of(
    files: &impl PackageFiles,
    documents: &impl ConfigurationFiles,
    top: &Path,
    theme: &ExtensionId,
) -> Option<ExtensionId> {
    named_parent(files, documents, &at(top, &theme.to_string()))
}

/// The same for the package or the project at `folder`.
#[must_use]
pub fn named_parent(
    files: &impl PackageFiles,
    documents: &impl ConfigurationFiles,
    folder: &Path,
) -> Option<ExtensionId> {
    let file = at(folder, PackagePath::MANIFEST);
    let read = files.read(&file, PackageLimits::MANIFEST).ok();
    let document = read.and_then(|bytes| documents.parse(&file, &bytes).ok());
    document.and_then(|document| {
        let walk = Walk::new(&document, MANIFEST_SCHEMA, Layer::Manifest, &[]);
        let named = walk.leaf(PARENT_ID).and_then(|leaf| leaf.string().ok());
        named.and_then(|named| ExtensionId::parse(named).ok())
    })
}

/// The manifest of a child, to say where in it a problem is.
struct Said<'a> {
    child: &'a Parts,
    walk: Walk<'a>,
}

impl<'a> Said<'a> {
    fn of(child: &'a Parts) -> Self {
        let walk = Walk::new(&child.document, MANIFEST_SCHEMA, Layer::Manifest, &[]);
        Self { child, walk }
    }

    /// The problem `code` with `setting`, where that is written.
    fn problem(&self, code: ProblemCode, setting: &str, message: String, help: &str) -> Problem {
        let problem = Problem::new(code, self.walk.file_path(), message)
            .setting(setting)
            .help(Some(help.to_owned()));
        match self.walk.leaf(setting) {
            Some(leaf) => problem.at(leaf.node.position),
            None => problem,
        }
    }

    fn unfit(&self, problems: Vec<Problem>) -> Unfit {
        Unfit {
            child: self.child.manifest.id().clone(),
            problems: Invalid::new(problems),
        }
    }
}

/// Why `child` cannot be shown when its parent is not among the packages that passed their checks: it is one of
/// those that are `refused`, or not there.
#[must_use]
pub fn without_parent(child: &Parts, refused: &[RefusedPackage]) -> Unfit {
    let said = Said::of(child);
    let parent = child.manifest.parent.iter().map(|parent| &parent.id);
    let parent = parent.map(ToString::to_string).collect::<String>();
    let place = format!("{EXTENSIONS_DIRECTORY}/{parent}");
    let problem = match refused.iter().find(|one| one.place == place) {
        Some(refused) => said.problem(
            ProblemCode::ParentRefused,
            PARENT_ID,
            format!(
                "the parent `{parent}` cannot be used itself ({}): {}",
                refused.reason,
                refused.message()
            ),
            "correct the parent's own problems; until then the theme cannot show a site",
        ),
        None => said.problem(
            ProblemCode::ParentNotInstalled,
            PARENT_ID,
            format!("the parent `{parent}` is not installed"),
            "install it with `whisper extension install`, or correct the name",
        ),
    };
    said.unfit(vec![problem])
}

/// Makes one theme of `child` and `parent`, as specs/033-child-themes data-model.md, *Rules of resolving*,
/// says. The same packages give the same theme, or the same problems.
///
/// # Errors
///
/// [`Unfit`], with one problem if the parent cannot be a parent of the child, and with all of them if the
/// two do not fit.
pub fn inherit<E: TemplateEngine>(
    engine: &E,
    child: &Parts,
    parent: &Parts,
) -> Result<ResolvedTheme<E::Templates>, Unfit> {
    let said = Said::of(child);
    let named = child.manifest.parent.as_ref();
    if named.is_none_or(|named| named.id != *parent.manifest.id()) {
        return Err(without_parent(child, &[]));
    }
    if let Some(problem) = no_parent(&said, &parent.manifest) {
        return Err(said.unfit(vec![problem]));
    }
    let mut problems = capitals(child, parent);
    problems.extend(beyond(child, parent));
    let (defaults, settings, more) = settings(&said, parent);
    problems.extend(more);
    let all = merge(child.named(), parent.named());
    let paths = all.iter().map(|(_, template, _)| template.path);
    problems.extend(unmatched(
        parent.manifest.routes.as_ref(),
        paths,
        &child.folder,
    ));
    let offers = &child.manifest.templates.offers;
    let has = |name: &TemplateName| all.get(name).is_some();
    problems.extend(not_offered(offers, has, &child.folder));
    let templates_said = together(&said, parent, &mut problems);
    let assets = Assets::of(&child.files).over(&Assets::of(&parent.files));
    let templates = compile(engine, &said, parent, &all, &assets);
    let templates = templates.unwrap_or_else(|found| {
        problems.extend(found);
        None
    });
    if !problems.is_empty() {
        return Err(said.unfit(problems));
    }
    let theirs: BTreeSet<_> = parent.presentation().collect();
    let (overrides, adds) =
        { child.presentation().cloned() }.partition(|path| theirs.contains(path));
    Ok(ResolvedTheme {
        never_named: { templates.as_ref() }
            .map_or_default(|templates| engine.never_named(templates, &MEDIA_LISTS)),
        notices: templates.as_ref().map_or_default(|templates| {
            let used: BTreeSet<_> = engine.parts(templates).collect();
            let own = all.iter().filter(|(name, template, origin)| {
                *origin == Origin::Child && !theirs.contains(template.path) && !used.contains(name)
            });
            let mut notices =
                never_used(&templates_said, own.map(|(name, _, _)| name), &child.folder);
            // What the parent's own read, the check of the parent tells.
            let childs = |name: &TemplateName| {
                all.get(name)
                    .is_some_and(|(_, origin)| origin == Origin::Child)
            };
            for places in Places::ALL {
                let read = engine.fields_read(templates, places.value());
                let own = read
                    .iter()
                    .filter(|read| !read.original && childs(&read.template));
                notices.extend(places.undeclared(&templates_said, own, &child.folder));
            }
            let read = engine.fields_read(templates, DISCOVERY);
            let own = { read.iter() }.filter(|read| !read.original && childs(&read.template));
            notices.extend(later_values(own, &child.manifest.host, &child.folder));
            notices
        }),
        child: named_version(&child.manifest),
        code: named_version(&parent.manifest),
        templates: templates.map(Arc::new),
        origins: origins(&all),
        assets,
        said: templates_said,
        accepts: child.manifest.accepts.over(&parent.manifest.accepts),
        defaults,
        settings,
        overrides,
        adds,
    })
}

/// What the child and its `parent` say about templates together. When it is too much for one theme, that
/// goes into `problems`, and it is what the parent says.
fn together(said: &Said<'_>, parent: &Parts, problems: &mut Vec<Problem>) -> Templates {
    let (own, theirs) = (&said.child.manifest.templates, &parent.manifest.templates);
    let mut tell = |setting, what, error, help| {
        let message = format!("the {what} of the theme and its parent together {error}");
        problems.push(said.problem(ProblemCode::InvalidValue, setting, message, help));
    };
    let offers = own.offers.over(&theirs.offers).unwrap_or_else(|error| {
        tell("templates.offers", "offers", error, "offer fewer templates");
        theirs.offers.clone()
    });
    let locations = own
        .locations
        .over(&theirs.locations)
        .unwrap_or_else(|error| {
            let help = "declare fewer locations";
            tell("templates.locations", "locations", error, help);
            theirs.locations.clone()
        });
    let regions = own.regions.over(&theirs.regions).unwrap_or_else(|error| {
        tell(
            "templates.regions",
            "regions",
            error,
            "declare fewer regions",
        );
        theirs.regions.clone()
    });
    Templates {
        hierarchy: theirs.hierarchy,
        offers,
        locations,
        regions,
    }
}

fn named_version(manifest: &Manifest) -> (ExtensionId, ExtensionVersion) {
    (manifest.id().clone(), manifest.version.clone())
}

/// Whose each of the templates `all` is.
fn origins(all: &Merged<TemplateName, Template<'_>>) -> Merged<TemplateName, ()> {
    let of = |whose| {
        let of = all.iter().filter(move |(_, _, origin)| *origin == whose);
        of.map(|(name, _, _)| (name.clone(), ()))
    };
    merge(of(Origin::Child), of(Origin::Parent))
}

/// Why the theme with the manifest `parent` cannot be the parent of the child, if it cannot.
fn no_parent(said: &Said<'_>, parent: &Manifest) -> Option<Problem> {
    let (child, id) = (said.child.manifest.id(), parent.id());
    if parent.kind != ExtensionKind::Theme {
        return Some(said.problem(
            ProblemCode::ParentNotATheme,
            PARENT_ID,
            format!("`{id}` is a plugin, and only a theme can be the parent of `{child}`"),
            "name the theme that this one builds on",
        ));
    }
    if let Some(grand) = &parent.parent {
        return Some(said.problem(
            ProblemCode::ParentHasParent,
            PARENT_ID,
            format!(
                "`{child}` has the parent `{id}`, which has the parent `{}` itself",
                grand.id
            ),
            "name a theme without a parent, and take over the files that you want of the other",
        ));
    }
    let named = said.child.manifest.parent.as_ref();
    let named = named.filter(|named| !named.versions.has(&parent.version))?;
    Some(said.problem(
        ProblemCode::ParentVersion,
        PARENT_VERSION,
        format!(
            "`{child}` works with the versions {} of `{id}`, and this is {}",
            named.versions, parent.version
        ),
        "install a version of the parent that fits, or a version of this theme made for that parent; if you \
         are its author, check it with that version, and write the versions that it works with",
    ))
}

/// The problems of the files of `child` whose names are those of files of `parent` but for capitals.
fn capitals(child: &Parts, parent: &Parts) -> Vec<Problem> {
    let theirs = parent.presentation().map(|path| (path.folded(), path));
    let theirs: BTreeMap<_, _> = theirs.collect();
    let differs = child.presentation().filter_map(|path| {
        let other = theirs.get(&path.folded()).filter(|other| **other != path)?;
        let file = at(&child.folder, path.as_str());
        let message = format!("the parent has `{other}`, whose name is the same but for capitals");
        let problem = Problem::new(ProblemCode::CaseDiffers, &file, message);
        Some(problem.help(Some(format!(
            "rename it to `{other}` to take its place, or give it another name"
        ))))
    });
    differs.collect()
}

/// The problems of `child` when it has more files or bytes together with `parent` than one theme may have.
fn beyond(child: &Parts, parent: &Parts) -> Vec<Problem> {
    let sizes: BTreeMap<_, _> = parent.sizes.iter().chain(&child.sizes).collect();
    let bytes: u64 = sizes.values().copied().sum();
    let limits = [
        (
            sizes.len() > PackageLimits::FILES,
            ProblemCode::TooManyFiles,
            format!("{} files", PackageLimits::FILES),
        ),
        (
            bytes > PackageLimits::PACKAGE,
            ProblemCode::TooLarge,
            format!("{} bytes", PackageLimits::PACKAGE),
        ),
    ];
    let limits = limits.into_iter().filter(|(over, _, _)| *over);
    let problem = |(_, code, most): (bool, ProblemCode, String)| {
        let message = format!("the theme and its parent have more than {most} together");
        Problem::new(code, &child.folder, message).help(Some(
            "delete files of this theme; those of the parent that it does not have count too"
                .to_owned(),
        ))
    };
    limits.map(problem).collect()
}

/// What the child gives the settings of `parent`, the settings of both, and the problems of the values and of the
/// child's own settings beside those of the parent.
fn settings(said: &Said<'_>, parent: &Parts) -> (FileValues, SettingDeclarations, Vec<Problem>) {
    let table = |name| {
        let leaf = said.walk.leaf(name);
        leaf.and_then(|leaf| leaf.table().ok()).unwrap_or_default()
    };
    let declared = &parent.manifest.settings;
    let file = said.walk.file_path();
    let (defaults, mut problems) = child_defaults((file, DEFAULTS), declared, table(DEFAULTS));
    let names = declared.names();
    let taken = table("settings")
        .iter()
        .filter(|(key, _)| names.contains(&key.name.as_str()));
    let taken: Vec<_> = taken
        .map(|(key, _)| {
            let name = &key.name;
            let message = format!("the parent `{}` has a setting `{name}` too", parent.manifest.id());
            Problem::new(ProblemCode::SettingTaken, file, message)
                .at(key.position)
                .setting(format!("settings.{name}"))
                .help(Some(format!(
                    "give it another name; to give the parent's another default, write `{name}` in `[defaults]`"
                )))
        })
        .collect();
    let mut both = SettingDeclarations::default();
    if taken.is_empty() {
        let own = said.child.manifest.settings.all().iter();
        let all = SettingDeclarations::new(own.chain(declared.all()).cloned().collect());
        both = all.unwrap_or_else(|error| {
            let code = match error {
                InvalidValue::TooMany { .. } => ProblemCode::TooManySettings,
                _ => ProblemCode::SettingsTooLarge,
            };
            let message = format!("the settings of the theme and its parent together {error}");
            problems.push(said.problem(
                code,
                "settings",
                message,
                "declare fewer settings, or shorter defaults",
            ));
            SettingDeclarations::default()
        });
    }
    problems.extend(taken);
    (defaults, both, problems)
}

/// Compiles the templates `all` of the two themes together, with `assets`. The parent's own are there too,
/// for those that name them.
fn compile<E: TemplateEngine>(
    engine: &E,
    said: &Said<'_>,
    parent: &Parts,
    all: &Merged<TemplateName, Template<'_>>,
    assets: &Assets,
) -> Result<Option<E::Templates>, Vec<Problem>> {
    if all.is_empty() {
        return Ok(None);
    }
    let own = said.child.manifest.template_language;
    let theirs = parent.manifest.template_language;
    let (first, second) = (own.or(theirs), theirs.or(own));
    let Some(language) = first.filter(|_| first == second) else {
        return Err(vec![said.problem(
            ProblemCode::TemplateLanguage,
            "template_language",
            "the theme and its parent do not name one language that their templates are written in"
                .to_owned(),
            "add `template_language = \"jinja\"` to `extension.toml`",
        )]);
    };
    let originals = parent.named();
    let sources = all.iter().map(|(name, one, _)| source(name, one, false));
    let kept = originals.iter().map(|(name, one)| source(name, one, true));
    let sources: Vec<_> = sources.chain(kept).collect();
    let names: Vec<_> = assets
        .iter()
        .map(|(asset, _)| AssetPath::name(asset))
        .collect();
    engine
        .compile(language, &sources, &names)
        .map(Some)
        .map_err(|found| {
            let causes = causes(all, &originals);
            let mut problems: Vec<Problem> = Vec::new();
            for problem in found {
                let mut problem = Problem::from(problem);
                if problem.code == ProblemCode::TemplateTooMany {
                    problem.file.clone_from(&said.child.folder);
                }
                let because = causes.get(problem.file.as_path()).map(|cause| {
                    format!(
                        "this file of the parent was made for the parent's `{cause}`, which this theme has \
                         its own of"
                    )
                });
                let help: Vec<_> = problem.help.take().into_iter().chain(because).collect();
                problem.help = (!help.is_empty()).then(|| help.join("; "));
                // The parent's own may be there twice.
                let new = !problems.contains(&problem);
                problems.extend(new.then_some(problem));
            }
            problems
        })
}

/// The template `one` called `name`, for the engine.
fn source<'a>(name: &'a TemplateName, one: &'a Template<'_>, original: bool) -> TemplateSource<'a> {
    TemplateSource {
        name,
        file: &one.file,
        text: one.text,
        original,
    }
}

/// For the file of each of the parent's templates `originals` that leads to one which the child has in its
/// place: that one, the nearest if there are several.
fn causes<'t>(
    all: &'t Merged<TemplateName, Template<'t>>,
    originals: &'t [(TemplateName, Template<'t>)],
) -> BTreeMap<&'t Path, &'t PackagePath> {
    let mut named_by: BTreeMap<TemplateName, Vec<&TemplateName>> = BTreeMap::new();
    for (name, template) in originals {
        let text = String::from_utf8_lossy(template.text);
        let pieces: Vec<&str> = text.split(['"', '\'']).collect();
        for pair in pieces.windows(2) {
            if let [before, target] = pair
                && ["extends", "include"]
                    .iter()
                    .any(|tag| before.trim_end().ends_with(tag))
                && let Ok(target) = TemplateName::new(target)
            {
                named_by.entry(target).or_default().push(name);
            }
        }
    }
    let files: BTreeMap<_, _> = originals.iter().map(|(name, one)| (name, one)).collect();
    let taken = all
        .iter()
        .filter(|(name, _, origin)| *origin == Origin::Child && files.contains_key(name));
    let mut waiting: VecDeque<_> = taken.map(|(name, one, _)| (name, one.path)).collect();
    let mut found = BTreeMap::new();
    while let Some((name, cause)) = waiting.pop_front() {
        let file = files.get(name).map(|one| one.file.as_path());
        let new = file.filter(|file| !found.contains_key(file));
        if let Some(file) = new {
            found.insert(file, cause);
            let next = named_by.get(name).into_iter().flatten();
            waiting.extend(next.map(|name| (*name, cause)));
        }
    }
    found
}
