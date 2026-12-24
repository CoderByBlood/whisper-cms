//! The functions of the host that an instance gets: those that its module asks for, and no others.

use wasmi::{Error, Extern, Func, Instance, IntoFunc, Module, Store};

/// What a module asks for: the name of a function, and that of the module that it is said to be in.
///
/// It is found once for each module. Whoever asks the engine for it takes a lock that all invocations of the
/// module share, once for each function.
#[derive(Debug)]
pub struct Wanted {
    module: Box<str>,
    name: Box<str>,
}

/// Everything that `module` asks for, in its order.
pub fn wanted(module: &Module) -> Box<[Wanted]> {
    let imports = module.imports();
    let imports = imports.map(|import| Wanted {
        module: import.module().into(),
        name: import.name().into(),
    });
    imports.collect()
}

/// The functions that the host offers to one instance.
pub struct Offered<'a, T> {
    store: &'a mut Store<T>,
    wanted: &'a [Wanted],
    /// For each of `wanted`, once it was offered.
    found: Vec<Option<Extern>>,
}

impl<'a, T> Offered<'a, T> {
    /// Nothing yet, of what is `wanted` in `store`.
    pub fn new(store: &'a mut Store<T>, wanted: &'a [Wanted]) -> Self {
        Self {
            store,
            wanted,
            found: vec![None; wanted.len()],
        }
    }

    /// Offers `function` as `name` in `module`. Nothing is made of it unless the module asks for it.
    pub fn add<P, R>(&mut self, module: &str, name: &str, function: impl IntoFunc<T, P, R>) {
        let is = |one: &Wanted| *one.name == *name && *one.module == *module;
        if self.wanted.iter().any(is) {
            let function = Extern::Func(Func::wrap(&mut *self.store, function));
            let places = self.wanted.iter().zip(&mut self.found);
            for (_, place) in places.filter(|(one, _)| is(one)) {
                *place = Some(function);
            }
        }
    }

    /// Makes an instance of `module` with what was offered.
    pub fn instantiate(self, module: &Module) -> Result<Instance, Error> {
        let found = self.wanted.iter().zip(self.found);
        let found = found.map(|(Wanted { module, name }, found)| {
            found.ok_or_else(|| Error::new(format!("nothing is offered as `{module}::{name}`")))
        });
        let found = found.collect::<Result<Vec<_>, _>>()?;
        Instance::new(self.store, module, &found)
    }
}
