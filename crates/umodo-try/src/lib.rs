//! The whole of Umodo without a window and with made-up data, for tests of apps and for pictures of them. Main apps, which are
//! programs of their own, are tried here like the core's own.

mod helper;
mod pictures;
mod world;

pub use helper::Helper;
pub use pictures::pictures;
pub use umodo_shell::quiet::Quiet;
/// For tests that start an app in another way than [`World`] does.
pub use {umodo_host, umodo_shell, umodo_thin};
pub use world::{Bare, World, clash, dot, icon, look, rest, run, shot, tell, until};

use std::sync::Arc;
use umodo_core::services;
use umodo_host::Manifest;

/// What makes an app that describes its views, as main apps do.
pub type Make = fn() -> Box<dyn umodo_sdk::run::App>;

/// An app that is there in a try.
#[derive(Clone, Copy)]
pub(crate) enum One {
    Core(fn() -> Box<dyn umodo_host::App>),
    Main(Make),
}

impl One {
    /// Those of the core, and these.
    fn all(more: Vec<Make>) -> Vec<One> {
        umodo_apps::all().into_iter().map(One::Core).chain(more.into_iter().map(One::Main)).collect()
    }
    fn manifest(&self) -> Manifest {
        match self {
            One::Core(m) => m().manifest(),
            One::Main(m) => umodo_thin::whole(m().manifest()),
        }
    }
    /// It runs as a thread, as it would in the core.
    fn add(&self, q: &mut Quiet, services: Arc<services::For>) {
        match *self {
            One::Core(m) => q.shell.add(services, m),
            One::Main(m) => {
                let manifest = self.manifest();
                let name = manifest.name.clone();
                q.shell.install(manifest, Arc::new(move |bell| Ok(umodo_thin::run(&name, m, services.clone(), bell))));
            }
        }
    }
}
