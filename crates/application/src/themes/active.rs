//! The theme that serves a site (research R14).

use std::sync::Arc;
use std::time::Instant;

use domain::address::RequestPath;
use domain::configuration::BaseAddress;
use domain::extension::{Access, Manifest, Templates as TemplatesSaid};
use domain::media::{MediaType, ServedPath};
use domain::policy::ExtensionId;
use domain::proposal::AcceptanceRules;
use domain::template::Value;
use domain::theme::{AssetAddresses, Assets, Routes};

use super::BuiltInPages;
use crate::extensions::{ExtensionStates, Invocable, LoadedExtensions, Sandbox};
use crate::templates::TemplateEngine;

/// The one theme that a site is shown through: `L` is its module as the sandbox prepared it, and `T`
/// its compiled templates.
#[derive(Debug)]
pub struct ActiveTheme<L, T> {
    manifest: Manifest,
    access: Access,
    module: L,
    templates: Option<Arc<T>>,
    routes: Routes,
    assets: Assets,
    addresses: AssetAddresses,
}

impl<L: Clone, T> ActiveTheme<L, T> {
    /// The theme `id` of `loaded`, for the site at `base`. `loaded` keeps the extension without its templates, for the events
    /// that it subscribes to. `None` when it is not loaded, or is no theme.
    #[must_use]
    pub fn of(
        loaded: &mut LoadedExtensions<L, T>,
        id: &ExtensionId,
        base: &BaseAddress,
    ) -> Option<Self> {
        let found = loaded.loaded.iter_mut().find(|one| one.id() == id)?;
        let parts = (found.module.clone(), found.access.clone());
        let templates = found.templates.take().map(Arc::new);
        let assets = Assets::of(found.package.files());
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
            access,
            module,
            templates,
        })
    }
}

impl<L, T> ActiveTheme<L, T> {
    /// Its name.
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

    /// Its settings for its templates, if it may read them.
    #[must_use]
    pub fn settings(&self) -> Option<&Value> {
        self.access.settings().map(|settings| settings.values())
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
        &self.manifest.templates
    }

    /// What it accepts of what plugins propose.
    #[must_use]
    pub const fn accepts(&self) -> &AcceptanceRules {
        &self.manifest.accepts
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
        let (path, version) = self.assets.at(request)?;
        ServedPath::asset(self.id(), path).map(|file| (file, path.media_type(), version))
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
