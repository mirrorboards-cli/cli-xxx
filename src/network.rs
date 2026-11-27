//! Where a command works: `--network <NAME>`, by default `mirrorboards`, which is built in.
//! Other networks are described in `~/.config/mirrorboards/networks.toml`, one table each, of
//! the same shape as the built-in one (`networks/mirrorboards.toml`):
//!
//! ```toml
//! [local.chain]
//! id = "<64 hex>"
//! node = "ws://127.0.0.1:8090"
//! query = "http://127.0.0.1:8091"
//! key_prefix = "MBT"
//!
//! [local.services]
//! xsql = { url = "http://127.0.0.1:8080" }
//! ```
//!
//! Services have no flags of their own: another server, e.g. a local one for tests, is a network
//! described in the file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::Args;
use serde::Deserialize;

use crate::outcome::{CommandError, ErrorCode};

/// The network built into xxx.
pub const BUILT_IN: &str = "mirrorboards";

const BUILT_IN_DESCRIPTION: &str = include_str!("../networks/mirrorboards.toml");

#[derive(Debug, Args)]
pub struct NetworkArgs {
    /// The network: mirrorboards, or one described in ~/.config/mirrorboards/networks.toml
    #[arg(long, value_name = "NAME", default_value = BUILT_IN, help_heading = "Network")]
    pub network: String,
}

/// One deployment of the platform: a Mirrornet chain and the addresses of its services.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Network {
    pub chain: Chain,
    #[serde(default)]
    pub services: BTreeMap<String, Service>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chain {
    /// The chain id every proof is bound to: 64 lowercase hex digits.
    pub id: String,
    /// A node's WebSocket address.
    pub node: String,
    /// The chain's query service (mirrornet-query).
    pub query: String,
    /// The prefix the chain writes public keys with, e.g. `MBT`.
    pub key_prefix: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    pub url: String,
}

impl Network {
    /// The address of the service `service`, without a trailing `/`. `network` is this network's
    /// name, for the error.
    pub fn service_url(&self, network: &str, service: &str) -> Result<&str, CommandError> {
        let Some(described) = self.services.get(service) else {
            return Err(CommandError::new(
                ErrorCode::NetworkNotFound,
                format!("the network {network} describes no service {service}"),
            ));
        };

        Ok(described.url.trim_end_matches('/'))
    }
}

impl Network {
    /// This network in the form the reads of rooms and accounts in cli-runtime take
    /// (`person_rooms`, signed service clients): a value built here, never x's configuration.
    pub fn as_runtime_network(&self) -> cli_runtime::config::Network {
        let chain = cli_runtime::config::Chain {
            id: self.chain.id.clone(),
            node: Some(self.chain.node.clone()),
            query: Some(self.chain.query.clone()),
            key_prefix: self.chain.key_prefix.clone(),
        };

        let mut services = std::collections::BTreeMap::new();
        for (name, service) in &self.services {
            let mut table = toml::Table::new();
            table.insert("url".to_owned(), toml::Value::String(service.url.clone()));
            services.insert(name.clone(), table);
        }

        cli_runtime::config::Network { chain, services }
    }
}

/// `~/.config/mirrorboards/networks.toml`.
pub fn networks_file() -> Result<PathBuf, CommandError> {
    let Some(home) = std::env::var_os("HOME") else {
        return Err(anyhow::anyhow!("HOME is not set").into());
    };

    let file = PathBuf::from(home)
        .join(".config")
        .join("mirrorboards")
        .join("networks.toml");

    Ok(file)
}

/// The network `name`: the built-in one, or one of `networks_file`.
pub fn find_network(name: &str, networks_file: &Path) -> Result<Network, CommandError> {
    if name == BUILT_IN {
        return Ok(built_in());
    }

    let described = read_networks_file(networks_file)?;
    let Some(network) = described.get(name) else {
        let known: Vec<&str> = std::iter::once(BUILT_IN)
            .chain(described.keys().map(String::as_str))
            .collect();

        return Err(CommandError::new(
            ErrorCode::NetworkNotFound,
            format!(
                "there is no network {name}; known: {} (other networks are described in {})",
                known.join(", "),
                networks_file.display()
            ),
        ));
    };

    Ok(network.clone())
}

/// The names of every network: the built-in one first, then those of `networks_file`. A file
/// that cannot be read adds none; finding a network then says why.
pub fn network_names(networks_file: &Path) -> Vec<String> {
    let mut names = vec![BUILT_IN.to_owned()];

    if let Ok(described) = read_networks_file(networks_file) {
        names.extend(described.into_keys());
    }

    names
}

fn built_in() -> Network {
    toml::from_str(BUILT_IN_DESCRIPTION).expect("the built-in network is described correctly")
}

/// The networks of the file, by name; no file describes none. The file may not describe the
/// built-in network: a second description of it would make `mirrorboards` mean two things.
fn read_networks_file(file: &Path) -> Result<BTreeMap<String, Network>, CommandError> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(BTreeMap::new());
        }
        Err(error) => {
            return Err(anyhow::anyhow!("cannot read {}: {error}", file.display()).into());
        }
    };

    let described: BTreeMap<String, Network> = toml::from_str(&text).map_err(|error| {
        anyhow::anyhow!("{} is no description of networks: {error}", file.display())
    })?;

    if described.contains_key(BUILT_IN) {
        let refusal = anyhow::anyhow!(
            "{} describes {BUILT_IN}, which is built into xxx; give the network another name",
            file.display()
        );
        return Err(refusal.into());
    }

    Ok(described)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: &str = r#"
[local.chain]
id = "aa"
node = "ws://127.0.0.1:8090"
query = "http://127.0.0.1:8091"
key_prefix = "MBT"

[local.services]
xsql = { url = "http://127.0.0.1:8080/" }
"#;

    #[test]
    fn the_built_in_network_needs_no_file() {
        let network = find_network(BUILT_IN, Path::new("/no/such/file")).unwrap();

        assert_eq!(network.chain.key_prefix, "MBT");
        assert_eq!(
            network.service_url(BUILT_IN, "xsql").unwrap(),
            "https://xsql.mirrorboards.network"
        );
    }

    #[test]
    fn a_network_of_the_file_is_found_and_unknown_ones_are_listed() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("networks.toml");
        std::fs::write(&file, LOCAL).unwrap();

        let local = find_network("local", &file).unwrap();
        let missing = find_network("testnet", &file).unwrap_err();

        assert_eq!(
            local.service_url("local", "xsql").unwrap(),
            "http://127.0.0.1:8080"
        );
        assert_eq!(missing.code, ErrorCode::NetworkNotFound);
        assert!(
            missing.message.contains("known: mirrorboards, local"),
            "{}",
            missing.message
        );
        assert_eq!(network_names(&file), ["mirrorboards", "local"]);
    }

    #[test]
    fn the_file_may_not_describe_the_built_in_network() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("networks.toml");
        std::fs::write(&file, LOCAL.replace("local", BUILT_IN)).unwrap();

        let error = find_network("other", &file).unwrap_err();

        assert!(
            error.message.contains("built into xxx"),
            "{}",
            error.message
        );
    }

    #[test]
    fn a_service_the_network_lacks_is_named() {
        let network = find_network(BUILT_IN, Path::new("/no/such/file")).unwrap();

        let error = network.service_url(BUILT_IN, "xmail").unwrap_err();

        assert_eq!(
            error.message,
            "the network mirrorboards describes no service xmail"
        );
    }
}
