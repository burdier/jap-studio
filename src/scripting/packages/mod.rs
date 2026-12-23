//! Headless v1 registry: explicit loading and atomic publication outside UI/audio.
mod command;
mod descriptor;
mod error;
mod execute;
#[cfg(test)]
mod execute_tests;
mod fields;
mod invocation;
mod parameters;
mod presets;
mod scan;
pub use command::ToolRequest;
pub use invocation::{PackageForm, ToolInvocation};
pub use presets::ToolPreset;

use crate::actions::ActionParameter;
pub use error::{PackageError, PackagePhase};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

/// Paths provided by the host; this module does not inspect user configuration.
#[derive(Clone, Debug)]
pub struct PackageDirectories {
    pub bundled: PathBuf,
    pub user: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PackageDescriptor {
    pub api_version: u32,
    pub id: String,
    pub name: String,
    pub description: String,
    /// Same contract/validator as native actions, with owned strings.
    pub parameters: Vec<ActionParameter<String>>,
    /// Optional shortcuts in display order. Resolve by local ID after reload.
    pub presets: Vec<ToolPreset>,
}

/// Immutable snapshot: retains no VM or Lua function and never re-reads from disk.
#[derive(Debug)]
pub struct Package {
    path: PathBuf,
    source: String,
    descriptor: PackageDescriptor,
}

impl Package {
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn descriptor(&self) -> &PackageDescriptor {
        &self.descriptor
    }
}

/// Exclusivity of `&mut self` serializes reloads; the host should run them on a worker.
/// Cloning retains snapshots for in-flight jobs without holding a VM.
#[derive(Clone, Debug, Default)]
pub struct PackageRegistry {
    generation: u64,
    packages: BTreeMap<String, Arc<Package>>,
}

impl PackageRegistry {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn get(&self, id: &str) -> Option<&Arc<Package>> {
        self.packages.get(id)
    }

    pub fn packages(&self) -> impl ExactSizeIterator<Item = &Arc<Package>> {
        self.packages.values()
    }

    /// A failure leaves sources, metadata, and generation unchanged. A valid empty
    /// reload removes all packages. Does not register native actions or commands.
    pub fn reload(&mut self, directories: &PackageDirectories) -> Result<(), PackageError> {
        let packages = scan::load(directories)?;
        let generation = self.generation.checked_add(1).ok_or_else(|| {
            PackageError::load(&directories.bundled, "Registry generations exhausted")
        })?;
        *self = Self {
            generation,
            packages,
        };
        Ok(())
    }
}
