//! Who acts: `--identity <IDENTITY>`, the name of an identity alone, and `--vault <VAULT>` when
//! the name is in more than one vault. xxx finds the name in the identity catalogs of this
//! computer's vaults (`identities.toml` beside each vault), which it reads without a password.
//!
//! - A name in one vault takes that vault.
//! - A name in several vaults is asked about at a terminal; without one it is an error that lists
//!   the vaults and names `--vault`.
//! - A command that signs or changes something requires `--identity`.
//!
//! Every command that acts prints one line on standard error first:
//! `as <IDENTITY> (<VAULT>) for <ACCOUNT>`.

use std::path::Path;

use clap::Args;
use xkeys_session::vaults::{CatalogIdentity, IdentityCatalog, names_in};

use crate::outcome::{CommandError, ErrorCode};
use crate::terminal;

/// The identity of a command that signs or changes something.
#[derive(Debug, Args)]
pub struct ActingIdentityArgs {
    /// The identity that acts, by its name; xxx finds its vault on this computer
    #[arg(long, value_name = "IDENTITY", help_heading = "Identity")]
    pub identity: String,

    /// The vault, when more than one vault on this computer could be meant
    #[arg(long, value_name = "VAULT", help_heading = "Identity")]
    pub vault: Option<String>,
}

/// Who acts in a read or a room, when the identity may be left out: `--identity`, `--vault` and
/// `--as`. Without `--identity` the flow chooses the only identity of this computer that fits.
#[derive(Debug, Args)]
pub struct PersonArgs {
    /// The identity that acts, by its name; xxx finds its vault on this computer
    ///
    /// Without it, the only identity on this computer that fits acts.
    #[arg(long, value_name = "IDENTITY", help_heading = "Identity")]
    pub identity: Option<String>,

    /// The vault, when more than one vault on this computer could be meant
    #[arg(long, value_name = "VAULT", help_heading = "Identity")]
    pub vault: Option<String>,

    /// Act for a company account the identity signs for alone
    #[arg(long = "as", value_name = "ACCOUNT", help_heading = "Identity")]
    pub acting_for: Option<String>,
}

impl PersonArgs {
    /// `<VAULT>/<IDENTITY>` of the identity named, found in the vaults' catalogs, as the reads
    /// of cli-runtime take it; `None` when no identity is named.
    pub fn identity_path(&self, vaults_directory: &Path) -> Result<Option<String>, CommandError> {
        let Some(identity) = &self.identity else {
            return Ok(None);
        };

        let named = ActingIdentityArgs {
            identity: identity.clone(),
            vault: self.vault.clone(),
        };
        let found = find_acting_identity(&named, vaults_directory)?;

        Ok(Some(format!("{}/{}", found.vault, found.identity.label)))
    }
}

/// An identity found in a vault's catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundIdentity {
    pub vault: String,
    pub identity: CatalogIdentity,
}

/// The catalog of one vault; `None` while the vault has never been opened here, so its
/// identities are unknown.
#[derive(Debug, Clone)]
pub struct VaultCatalog {
    pub vault: String,
    pub catalog: Option<IdentityCatalog>,
}

/// The catalogs of every vault in `vaults_directory`, in the order of the vaults' names.
pub fn read_catalogs(vaults_directory: &Path) -> Result<Vec<VaultCatalog>, CommandError> {
    let vault_names = names_in(vaults_directory)?;

    let mut catalogs = Vec::new();
    for vault in vault_names {
        let catalog = IdentityCatalog::of_vault_in(vaults_directory, &vault)?;
        catalogs.push(VaultCatalog { vault, catalog });
    }

    Ok(catalogs)
}

/// The identity named by `arguments` in the vaults of `vaults_directory`. A name in several
/// vaults is asked about at a terminal.
pub fn find_acting_identity(
    arguments: &ActingIdentityArgs,
    vaults_directory: &Path,
) -> Result<FoundIdentity, CommandError> {
    let catalogs = read_catalogs(vaults_directory)?;
    let name = &arguments.identity;

    let search = search(name, arguments.vault.as_deref(), &catalogs)?;
    let mut holders = match search {
        Search::Found(found) => {
            return Ok(found);
        }
        Search::InSeveralVaults(holders) => holders,
    };

    let vaults: Vec<String> = holders.iter().map(|found| found.vault.clone()).collect();
    if !terminal::is_interactive() {
        return Err(CommandError::new(
            ErrorCode::VaultAmbiguous,
            format!(
                "the identity {name} is in the vaults {}; name one with --vault <VAULT>",
                vaults.join(", ")
            ),
        ));
    }

    let question = format!("The identity {name} is in more than one vault. Which one?");
    let chosen = terminal::choose(&question, &vaults, "--vault <VAULT>")?;

    Ok(holders.swap_remove(chosen))
}

/// What a search of the catalogs found.
#[derive(Debug, PartialEq, Eq)]
enum Search {
    Found(FoundIdentity),
    /// The name is in more than one vault: the identity of each, in the vaults' order.
    InSeveralVaults(Vec<FoundIdentity>),
}

fn search(
    name: &str,
    vault: Option<&str>,
    catalogs: &[VaultCatalog],
) -> Result<Search, CommandError> {
    if let Some(vault) = vault {
        let found = search_one_vault(name, vault, catalogs)?;

        return Ok(Search::Found(found));
    }

    let mut holders = Vec::new();
    for vault_catalog in catalogs {
        let Some(catalog) = &vault_catalog.catalog else {
            continue;
        };
        let identity = catalog
            .identities
            .iter()
            .find(|identity| identity.label == name);

        if let Some(identity) = identity {
            holders.push(FoundIdentity {
                vault: vault_catalog.vault.clone(),
                identity: identity.clone(),
            });
        }
    }

    if holders.len() > 1 {
        return Ok(Search::InSeveralVaults(holders));
    }

    let Some(found) = holders.pop() else {
        return Err(no_vault_has(name, catalogs));
    };

    Ok(Search::Found(found))
}

fn search_one_vault(
    name: &str,
    vault: &str,
    catalogs: &[VaultCatalog],
) -> Result<FoundIdentity, CommandError> {
    let Some(vault_catalog) = catalogs.iter().find(|catalog| catalog.vault == vault) else {
        return Err(CommandError::new(
            ErrorCode::VaultNotFound,
            format!("there is no vault {vault} on this computer"),
        ));
    };

    let Some(catalog) = &vault_catalog.catalog else {
        return Err(CommandError::new(
            ErrorCode::IdentityNotFound,
            format!(
                "the identities of the vault {vault} are unknown until it is opened on this computer once"
            ),
        ));
    };

    let identity = catalog
        .identities
        .iter()
        .find(|identity| identity.label == name);
    let Some(identity) = identity else {
        return Err(CommandError::new(
            ErrorCode::IdentityNotFound,
            format!("the vault {vault} has no identity {name}"),
        ));
    };

    Ok(FoundIdentity {
        vault: vault.to_owned(),
        identity: identity.clone(),
    })
}

/// The error of a name no catalog lists; vaults whose identities are unknown are named, since
/// the identity may be in one of them.
fn no_vault_has(name: &str, catalogs: &[VaultCatalog]) -> CommandError {
    let unknown: Vec<&str> = catalogs
        .iter()
        .filter(|catalog| catalog.catalog.is_none())
        .map(|catalog| catalog.vault.as_str())
        .collect();

    let mut message = format!("no vault on this computer has the identity {name}");
    if !unknown.is_empty() {
        let note = format!(
            "; the identities of {} are unknown until they are opened here once",
            unknown.join(", ")
        );
        message.push_str(&note);
    }

    CommandError::new(ErrorCode::IdentityNotFound, message)
}

/// `as releaser (xx-releases)`, or `as kacper-dela (kacper) for acta-network`: the line a
/// command that acts prints on standard error first.
pub fn acting_line(found: &FoundIdentity, account: Option<&str>) -> String {
    let identity = &found.identity.label;
    let vault = &found.vault;

    match account {
        Some(account) => format!("as {identity} ({vault}) for {account}"),
        None => format!("as {identity} ({vault})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(label: &str) -> CatalogIdentity {
        CatalogIdentity {
            id: "00".to_owned(),
            label: label.to_owned(),
            profile: "graphene".to_owned(),
            default: false,
            accounts: Vec::new(),
        }
    }

    fn vault(name: &str, labels: &[&str]) -> VaultCatalog {
        let catalog = IdentityCatalog {
            vault_name: None,
            identities: labels.iter().map(|label| identity(label)).collect(),
        };

        VaultCatalog {
            vault: name.to_owned(),
            catalog: Some(catalog),
        }
    }

    fn never_opened(name: &str) -> VaultCatalog {
        VaultCatalog {
            vault: name.to_owned(),
            catalog: None,
        }
    }

    #[test]
    fn a_name_in_one_vault_takes_that_vault() {
        let catalogs = [vault("work", &["kacper"]), vault("releases", &["releaser"])];

        let search = search("releaser", None, &catalogs).unwrap();

        assert_eq!(
            search,
            Search::Found(FoundIdentity {
                vault: "releases".to_owned(),
                identity: identity("releaser"),
            })
        );
    }

    #[test]
    fn a_name_in_two_vaults_is_found_in_both_and_the_vault_flag_picks_one() {
        let catalogs = [vault("a", &["shared"]), vault("b", &["shared"])];

        let without_vault = search("shared", None, &catalogs).unwrap();
        let with_vault = search("shared", Some("b"), &catalogs).unwrap();

        let Search::InSeveralVaults(holders) = without_vault else {
            panic!("the name is in two vaults");
        };
        let vaults: Vec<&str> = holders.iter().map(|found| found.vault.as_str()).collect();
        assert_eq!(vaults, ["a", "b"]);
        assert!(matches!(with_vault, Search::Found(found) if found.vault == "b"));
    }

    #[test]
    fn a_missing_name_names_the_vaults_never_opened() {
        let catalogs = [vault("a", &["kacper"]), never_opened("fresh")];

        let error = search("releaser", None, &catalogs).unwrap_err();

        assert_eq!(error.code, ErrorCode::IdentityNotFound);
        assert!(error.message.contains("unknown until"), "{}", error.message);
        assert!(error.message.contains("fresh"), "{}", error.message);
    }

    #[test]
    fn a_vault_flag_for_a_missing_vault_or_identity_says_which() {
        let catalogs = [vault("a", &["kacper"])];

        let no_vault = search("kacper", Some("b"), &catalogs).unwrap_err();
        let no_identity = search("releaser", Some("a"), &catalogs).unwrap_err();

        assert_eq!(no_vault.code, ErrorCode::VaultNotFound);
        assert_eq!(no_identity.code, ErrorCode::IdentityNotFound);
        assert_eq!(no_identity.message, "the vault a has no identity releaser");
    }

    #[test]
    fn the_acting_line_names_the_account_when_there_is_one() {
        let found = FoundIdentity {
            vault: "kacper".to_owned(),
            identity: identity("kacper-dela"),
        };

        assert_eq!(acting_line(&found, None), "as kacper-dela (kacper)");
        assert_eq!(
            acting_line(&found, Some("acta-network")),
            "as kacper-dela (kacper) for acta-network"
        );
    }
}
