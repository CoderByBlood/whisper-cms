//! The theme that serves a site (research R14).

use std::sync::Arc;
use std::time::Instant;

use domain::address::RequestPath;
use domain::configuration::BaseAddress;
use domain::extension::{Access, Manifest, Templates as TemplatesSaid};
use domain::media::{MediaType, ServedPath};
use domain::policy::ExtensionId;
use domain::proposal::AcceptanceRules;
use domain::setting::Settings;
use domain::template::{TemplateName, Value};
use domain::theme::inheritance::{Merged, Origin};
use domain::theme::{AssetAddresses, Assets, Routes};

use super::{BuiltInPages, ResolvedTheme};
use crate::extensions::{ExtensionStates, Invocable, LoadedExtensions, Sandbox};
use crate::templates::TemplateEngine;

/// The one theme that a site is shown through: `L` is its module as the sandbox prepared it, and `T`
/// its compiled templates.
#[derive(Debug)]
pub struct ActiveTheme<L, T> {
    /// That of the theme whose code runs.
    manifest: Manifest,
    access: Access,
    module: L,
    templates: Option<Arc<T>>,
    said: TemplatesSaid,
    accepts: AcceptanceRules,
    settings: Option<Value>,
    routes: Routes,
    assets: Assets,
    addresses: AssetAddresses,
    child: Option<Child>,
}

/// The theme that the site names, if the code is that of its parent.
#[derive(Debug)]
struct Child {
    id: ExtensionId,
    /// Whose each template is.
    origins: Merged<TemplateName, ()>,
}

impl<L: Clone, T> ActiveTheme<L, T> {
    /// The theme `id` of `loaded`, for the site at `base`. `loaded` keeps the extension without its templates,
    /// for the events that it subscribes to. `None` when it is not loaded, or is no theme.
    #[must_use]
    pub fn of(
        loaded: &mut LoadedExtensions<L, T>,
        id: &ExtensionId,
        base: &BaseAddress,
    ) -> Option<Self> {
        let child = loaded.child.as_mut().filter(|one| one.theme.child.0 == *id);
        let child = child.map(|one| {
            let theme = one.theme.take_templates();
            (theme, one.settings.clone())
        });
        let code = child.as_ref().map_or(id, |(theme, _)| &theme.code.0);
        let found = loaded.loaded.iter_mut().find(|one| one.id() == code)?;
        let parts = (found.module.clone(), found.access.clone());
        let manifest = found.package.manifest();
        if let Some((theme, own)) = child {
            return Self::of_pair(manifest, parts, theme, own.as_deref(), base);
        }
        let assets = Assets::of(found.package.files());
        let templates = found.templates.take().map(Arc::new);
        Self::of_parts(found.package.manifest(), parts, templates, assets, base)
    }

    /// The theme with `manifest` that has the module and may use what `parts` say, and has `templates`
    /// and `assets`, for the site at `base`, sealed or not. `None` when it is no theme.
    pub(crate) fn of_parts(
        manifest: &Manifest,
        (module, access): (L, Access),
        templates: Option<Arc<T>>,
        assets: Assets,
        base: &BaseAddress,
    ) -> Option<Self> {
        manifest.routes.clone().map(|routes| Self {
            routes,
            addresses: assets.addresses(base.path()),
            assets,
            manifest: manifest.clone(),
            settings: access.settings().map(|settings| settings.values().clone()),
            access,
            module,
            templates,
            said: manifest.templates.clone(),
            accepts: manifest.accepts.clone(),
            child: None,
        })
    }

    /// The `theme` made of a child and its parent, which has this `manifest` and the module and may use what
    /// `parts` say. Its templates see the child's `own` settings beside those of the parent.
    pub(crate) fn of_pair(
        manifest: &Manifest,
        parts: (L, Access),
        theme: ResolvedTheme<T>,
        own: Option<&Settings>,
        base: &BaseAddress,
    ) -> Option<Self> {
        let whole = Self::of_parts(manifest, parts, theme.templates, theme.assets, base);
        let own = own.map(|own| own.values().clone());
        whole.map(|whole| Self {
            settings: match (whole.settings, own) {
                (Some(theirs), Some(own)) => Some(theirs.and(&own)),
                (theirs, own) => theirs.or(own),
            },
            said: theme.said,
            accepts: theme.accepts,
            child: Some(Child {
                id: theme.child.0,
                origins: theme.origins,
            }),
            ..whole
        })
    }
}

impl<L, T> ActiveTheme<L, T> {
    /// The name of the theme whose code runs, under which its state is kept: the parent's, if the theme that the
    /// site names has one.
    #[must_use]
    pub const fn id(&self) -> &ExtensionId {
        self.manifest.id()
    }

    /// This, as invoking it needs it.
    #[must_use]
    pub const fn as_invocable(&self) -> Invocable<'_, L> {
        Invocable {
            manifest: &self.manifest,
            module: &self.module,
            access: &self.access,
        }
    }

    /// The settings for its templates, if it may read them: those of the theme that the site names, and of its
    /// parent.
    #[must_use]
    pub const fn settings(&self) -> Option<&Value> {
        self.settings.as_ref()
    }

    /// Whether the site names a child theme, and this is the code of its parent.
    pub(crate) const fn has_parent(&self) -> bool {
        self.child.is_some()
    }

    /// The name of the theme that has the part with this `origin`.
    fn theme_of(&self, origin: Origin) -> &ExtensionId {
        let child = self.child.as_ref().filter(|_| origin == Origin::Child);
        child.map_or_else(|| self.id(), |child| &child.id)
    }

    /// The name of the theme whose template `name` is.
    #[must_use]
    pub fn theme_of_template(&self, name: &TemplateName) -> &ExtensionId {
        self.whose(name, false)
    }

    /// The same, but for the `original` of a parent, which is its own.
    #[must_use]
    pub fn whose(&self, name: &TemplateName, original: bool) -> &ExtensionId {
        let child = self.child.as_ref().filter(|_| !original);
        let origin = child.and_then(|child| child.origins.get(name));
        self.theme_of(origin.map_or(Origin::Parent, |((), origin)| origin))
    }

    /// Its compiled templates, if it has any.
    #[must_use]
    pub fn templates(&self) -> Option<&T> {
        self.templates.as_deref()
    }

    /// Its routes.
    #[must_use]
    pub const fn routes(&self) -> &Routes {
        &self.routes
    }

    /// What its manifest says about its templates.
    #[must_use]
    pub const fn templates_said(&self) -> &TemplatesSaid {
        &self.said
    }

    /// What it accepts of what plugins propose.
    #[must_use]
    pub const fn accepts(&self) -> &AcceptanceRules {
        &self.accepts
    }

    /// The addresses of its assets.
    #[must_use]
    pub const fn assets(&self) -> &AssetAddresses {
        &self.addresses
    }

    /// The file of the asset that `request` asks for, its type, and the version of it that its
    /// address may name.
    #[must_use]
    pub fn asset(&self, request: &RequestPath) -> Option<(ServedPath, MediaType, &str)> {
        let (path, version, origin) = self.assets.at(request)?;
        ServedPath::asset(self.theme_of(origin), &path)
            .map(|file| (file, path.media_type(), version))
    }
}

/// How a site is shown: through its theme, or on the built-in pages.
pub struct Themes<S: Sandbox, T, E: TemplateEngine> {
    /// Runs the handlers of the theme.
    pub sandbox: S,
    /// Remembers how it did.
    pub states: T,
    /// Renders its templates, and the built-in ones.
    pub engine: E,
    /// The theme, unless none is named, or the named one is not loaded.
    pub active: Option<ActiveTheme<S::Module, E::Templates>>,
    /// The pages that are shown without it, unless there are none.
    pub built_in: Option<BuiltInPages<E::Templates>>,
    /// When the server began.
    pub began: Instant,
}

impl<S: Sandbox, T: ExtensionStates, E: TemplateEngine> Themes<S, T, E> {
    /// Whether there is a theme, which is not in quarantine.
    pub(crate) fn works(&self) -> bool {
        let now = self.began.elapsed();
        self.active.as_ref().is_some_and(|theme| {
            self.states.update(theme.id(), |state| {
                let rests = state.health.rests(now);
                (state, !rests)
            })
        })
    }
}
