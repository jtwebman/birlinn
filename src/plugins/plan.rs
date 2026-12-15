use super::{ContractId, Key, Plugin, Registry};
use std::{error::Error, fmt};

/// Setup failures identify the offending contract before any calls reach it.
#[derive(Debug)]
#[non_exhaustive]
pub enum StartError {
    InvalidContract(ContractId),
    ConflictingTypes(ContractId),
    InvalidName(ContractId),
    Duplicate {
        contract: ContractId,
        name: &'static str,
    },
    Ambiguous {
        contract: ContractId,
        providers: Vec<&'static str>,
    },
    UnknownProvider {
        contract: ContractId,
        name: &'static str,
    },
    Missing(ContractId),
    Incompatible {
        required: ContractId,
        available: Vec<u16>,
    },
    Undeclared(ContractId),
    Cycle(Vec<ContractId>),
    Factory {
        contract: ContractId,
        name: &'static str,
        source: Box<dyn Error>,
    },
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidContract(c) => {
                write!(f, "{c} needs a namespaced ID and a positive version")
            }
            Self::ConflictingTypes(c) => write!(
                f,
                "multiple Rust types claim {c}. Import the same contract type in every plugin"
            ),
            Self::InvalidName(c) => write!(f, "empty provider name for {c}"),
            Self::Duplicate { contract, name } => {
                write!(f, "{name} registered twice for {contract}")
            }
            Self::Ambiguous {
                contract,
                providers,
            } => write!(f, "select a provider for {contract} from {providers:?}"),
            Self::UnknownProvider { contract, name } => {
                write!(f, "{name} is not registered for {contract}")
            }
            Self::Missing(c) => write!(f, "no provider for required contract {c}"),
            Self::Incompatible {
                required,
                available,
            } => write!(f, "need {required}, registered versions are {available:?}"),
            Self::Undeclared(c) => write!(
                f,
                "declare {c} with requires or optional before requesting it"
            ),
            Self::Cycle(path) => {
                f.write_str("plugin dependency cycle")?;
                for c in path {
                    write!(f, " -> {c}")?;
                }
                Ok(())
            }
            Self::Factory {
                contract,
                name,
                source,
            } => write!(f, "failed to start {name} for {contract}: {source}"),
        }
    }
}

impl Error for StartError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Factory { source, .. } => Some(source.as_ref()),
            _ => None,
        }
    }
}

fn validate(key: Key, providers: &[Plugin], required: bool) -> Result<(), StartError> {
    let c = key.contract;
    if c.version == 0
        || !c.id.contains('.')
        || c.id.split('.').any(|part| {
            part.is_empty()
                || !part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        })
    {
        return Err(StartError::InvalidContract(c));
    }
    if providers
        .iter()
        .any(|p| p.key.contract == c && p.key != key)
    {
        return Err(StartError::ConflictingTypes(c));
    }
    if required && !providers.iter().any(|p| p.key == key) {
        let mut versions: Vec<_> = providers
            .iter()
            .filter(|p| p.key.contract.id == c.id)
            .map(|p| p.key.contract.version)
            .collect();
        versions.sort_unstable();
        versions.dedup();
        return Err(if versions.is_empty() {
            StartError::Missing(c)
        } else {
            StartError::Incompatible {
                required: c,
                available: versions,
            }
        });
    }
    Ok(())
}

impl Registry {
    pub(super) fn resolve(self) -> Result<Vec<Plugin>, StartError> {
        let Self {
            mut plugins,
            required,
            choices,
            ..
        } = self;
        for key in required {
            validate(key, &plugins, true)?;
        }
        for &(key, name) in &choices {
            validate(key, &plugins, true)?;
            if !plugins.iter().any(|p| p.key == key && p.name == name) {
                return Err(StartError::UnknownProvider {
                    contract: key.contract,
                    name,
                });
            }
        }
        for (i, plugin) in plugins.iter().enumerate() {
            validate(plugin.key, &plugins, true)?;
            let contract = plugin.key.contract;
            if plugin.name.trim().is_empty() {
                return Err(StartError::InvalidName(contract));
            }
            if plugins[..i]
                .iter()
                .any(|p| p.key == plugin.key && p.name == plugin.name)
            {
                return Err(StartError::Duplicate {
                    contract,
                    name: plugin.name,
                });
            }
        }
        plugins.retain(|p| {
            choices
                .iter()
                .all(|&(key, name)| p.key != key || p.name == name)
        });
        for (i, plugin) in plugins.iter().enumerate() {
            if plugins[..i].iter().any(|p| p.key == plugin.key) {
                return Err(StartError::Ambiguous {
                    contract: plugin.key.contract,
                    providers: plugins
                        .iter()
                        .filter(|p| p.key == plugin.key)
                        .map(|p| p.name)
                        .collect(),
                });
            }
            for dep in &plugin.dependencies {
                validate(dep.key, &plugins, dep.required)?;
            }
        }

        // Missing optional edges do not participate. For independent providers
        // retain registration order, including during rollback.
        let mut pending: std::collections::HashSet<_> =
            plugins.iter().map(|p| p.key.rust).collect();
        let mut ordered = Vec::with_capacity(plugins.len());
        while !plugins.is_empty() {
            let ready = plugins.iter().position(|p| {
                p.dependencies
                    .iter()
                    .all(|d| !pending.contains(&d.key.rust))
            });
            let Some(index) = ready else {
                // Each remaining node has a remaining dependency. Follow one
                // until it repeats, excluding any unrelated blocked providers.
                let mut path = Vec::new();
                let mut next = &plugins[0];
                loop {
                    if let Some(i) = path.iter().position(|c| *c == next.key.contract) {
                        path.push(next.key.contract);
                        return Err(StartError::Cycle(path.split_off(i)));
                    }
                    path.push(next.key.contract);
                    next = next
                        .dependencies
                        .iter()
                        .find_map(|d| plugins.iter().find(|other| other.key == d.key))
                        .expect("every remaining provider is blocked");
                }
            };
            pending.remove(&plugins[index].key.rust);
            ordered.push(plugins.remove(index));
        }
        Ok(ordered)
    }
}
