//! `xxx board <XBOARD> <SERVER> <GROUP…> <OPERATION> [<NAME>=<VALUE>…]`: one operation of an
//! XBoard's Korea HTTP server, found, typed and sent by the contract the server serves. Its
//! commands come from the server, not from xxx, so `board` is a named exception to the shape
//! `<resource> <verb>`, as `wallet` is. The flow is `korea_xxx_cli`; this module adds who acts,
//! the network, the vault session and the output.

use anyhow::Context;
use clap::{ArgAction, Args};
use korea_xxx_cli::contract::{Contract, Input, Operation, ProofRule};
use korea_xxx_cli::error::{BoardError, ErrorKind};
use korea_xxx_cli::prepare::{PrepareOptions, Prepared, PreparedRequest, prepare};
use korea_xxx_cli::resolve::Level;
use korea_xxx_cli::send::{
    Answer, AnswerOutcome, Caller, SendOptions, SigningIdentity, principal_of, send, status_line,
};
use korea_xxx_cli::server::ServerAddress;
use korea_xxx_cli::table::table_of;
use serde_json::Value;

use crate::identity::{ActingIdentityArgs, FoundIdentity, acting_line, find_acting_identity};
use crate::network::{Network, NetworkArgs, find_network, networks_file};
use crate::outcome::{CommandError, CommandResult, ErrorCode, Outcome};
use crate::output::{Format, OutputArgs, framed_table, print_columns, print_json};
use crate::secrets::VaultSecretArgs;
use crate::session::{command_session, end_command_session};

pub const EXAMPLES: &str = "Examples:
  xxx board forum https://forum.acta.network topics of_section section=general
  xxx board forum https://forum.acta.network topics start section=general title=\"First topic\" text=@post.md --identity kacper-dela
  xxx board forum https://forum.acta.network posts hide post=34 --identity kacper-dela -o json";

pub const USAGE: &str =
    "xxx board <XBOARD> <SERVER> [<GROUP>…] [<OPERATION>] [<NAME>=<VALUE>…] [OPTIONS]";

#[derive(Debug, Args)]
pub struct Arguments {
    /// The XBoard: the router of the server's contract, e.g. forum
    #[arg(value_name = "XBOARD", required_unless_present = "help")]
    xboard: Option<String>,

    /// The server's origin, http://… or https://…
    #[arg(value_name = "SERVER", required_unless_present = "help")]
    server: Option<String>,

    /// The groups and the operation, then the fields <NAME>=<VALUE>; @<PATH> reads a text file
    #[arg(value_name = "WORDS")]
    words: Vec<String>,

    /// The identity that acts, by its name; xxx finds its vault on this computer
    ///
    /// Without it, the request goes unsigned, as a guest's.
    #[arg(long, value_name = "IDENTITY", help_heading = "Identity")]
    identity: Option<String>,

    /// The vault, when more than one vault on this computer could be meant
    #[arg(
        long,
        value_name = "VAULT",
        requires = "identity",
        help_heading = "Identity"
    )]
    vault: Option<String>,

    #[command(flatten)]
    network: NetworkArgs,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    output: OutputArgs,

    /// Print help
    #[arg(short = 'h', action = ArgAction::HelpShort)]
    short_help: Option<bool>,

    /// Print help; after a group or an operation, what the server's contract has there
    #[arg(long = "help", action = ArgAction::SetTrue)]
    help: bool,
}

impl Arguments {
    pub fn output_format(&self) -> Format {
        self.output.format
    }
}

pub fn run(arguments: &Arguments) -> CommandResult {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    runtime.block_on(run_board(arguments))
}

async fn run_board(arguments: &Arguments) -> CommandResult {
    let (Some(xboard), Some(server)) = (&arguments.xboard, &arguments.server) else {
        print_long_help()?;

        return Ok(Outcome::Done);
    };

    // The words, the network and who acts are settled before the server is reached.
    let server = ServerAddress::parse(server)?;
    let network = find_network(&arguments.network.network, &networks_file()?)?;
    let found = match &arguments.identity {
        Some(identity) => {
            let named = ActingIdentityArgs {
                identity: identity.clone(),
                vault: arguments.vault.clone(),
            };
            let vaults_directory = xkeys_session::vaults::default_directory()?;

            Some(find_acting_identity(&named, &vaults_directory)?)
        }
        None => None,
    };

    let contract = Contract::fetch(&server).await?;
    let prepared = prepare(PrepareOptions {
        contract: &contract,
        xboard,
        words: &arguments.words,
        wants_help: arguments.help,
        signs: found.is_some(),
    })?;

    let format = arguments.output.format;
    match prepared {
        Prepared::Level(level) => {
            print_level(&level, &server, format)?;

            Ok(Outcome::Done)
        }
        Prepared::OperationHelp(operation) => {
            print_operation(operation, format)?;

            Ok(Outcome::Done)
        }
        Prepared::Request(prepared) => {
            let sent = SentRequest {
                server: &server,
                network: &network,
                prepared: &prepared,
            };
            let answer = match found {
                Some(found) => sent.signed_by(&found, &arguments.secrets).await?,
                None => sent.unsigned().await?,
            };

            show_answer(prepared.operation, &answer, format)
        }
    }
}

/// The help of `xxx board` itself, for `--help` without an XBoard and a server.
fn print_long_help() -> Result<(), CommandError> {
    let mut tree = crate::command_line::command_tree();
    tree.build();

    let board = tree
        .find_subcommand_mut("board")
        .expect("xxx has the command board");
    board
        .print_long_help()
        .map_err(|error| anyhow::anyhow!("cannot print the help: {error}"))?;

    Ok(())
}

/// A request on its way to the server.
struct SentRequest<'a> {
    server: &'a ServerAddress,
    network: &'a Network,
    prepared: &'a PreparedRequest<'a>,
}

impl SentRequest<'_> {
    async fn unsigned(&self) -> Result<Answer, CommandError> {
        eprintln!("as a guest, unsigned");
        self.say_filled_request_key();

        let answer = send(SendOptions {
            server: self.server,
            operation: self.prepared.operation,
            body: &self.prepared.request.body,
            caller: Caller::Guest,
        })
        .await?;

        Ok(answer)
    }

    /// Signed by `found` in its vault's session: the running one, or one opened for this command
    /// only with the secret flags and locked again when it is done.
    async fn signed_by(
        &self,
        found: &FoundIdentity,
        secrets: &VaultSecretArgs,
    ) -> Result<Answer, CommandError> {
        let (mut session, opened) = command_session(&found.vault, secrets).await?;

        let answer = self.sign_and_send(&mut session, found).await;
        end_command_session(opened).await;

        answer
    }

    async fn sign_and_send(
        &self,
        session: &mut xkeys_session::Client,
        found: &FoundIdentity,
    ) -> Result<Answer, CommandError> {
        let identity = &found.identity.label;
        let chain = &self.network.chain;

        let principal = principal_of(session, identity, &chain.id, &chain.key_prefix).await?;
        eprintln!("{}, signing as {principal}", acting_line(found, None));
        self.say_filled_request_key();

        let answer = send(SendOptions {
            server: self.server,
            operation: self.prepared.operation,
            body: &self.prepared.request.body,
            caller: Caller::Identity(SigningIdentity {
                session,
                identity,
                principal: &principal,
                chain_id: &chain.id,
            }),
        })
        .await?;

        Ok(answer)
    }

    /// The key filled in for an idempotent command, so that the same command can be repeated.
    fn say_filled_request_key(&self) {
        if let Some(key) = &self.prepared.request.filled_request_key {
            eprintln!("request_key={key} (give it again to repeat this request only once)");
        }
    }
}

/// The answer as the result of the command: a success is printed, a refusal is the error of the
/// command with the server's code.
fn show_answer(operation: &Operation, answer: &Answer, format: Format) -> CommandResult {
    let response = match &answer.outcome {
        AnswerOutcome::Done(response) => response,
        AnswerOutcome::Refused(refusal) => {
            let message = format!("{}: {}", operation.id, refusal.describe());

            return Err(CommandError::new(
                ErrorCode::Server(refusal.code()),
                message,
            ));
        }
    };

    match format {
        Format::Json => print_json(response)?,
        Format::Text => {
            eprintln!("{}: {}", operation.id, status_line(answer.status));
            print_response(response)?;
        }
    }

    Ok(Outcome::Done)
}

/// A list of objects in a frame, anything else as indented JSON.
fn print_response(response: &Value) -> Result<(), CommandError> {
    let Some(table) = table_of(response) else {
        return print_json(response);
    };

    if table.rows.is_empty() {
        let what = table.name.as_deref().unwrap_or("rows");
        eprintln!("No {what}.");

        return Ok(());
    }

    let mut framed = framed_table();
    framed
        .load_preset(comfy_table::presets::UTF8_FULL_CONDENSED)
        .set_header(table.columns);
    for row in table.rows {
        framed.add_row(row);
    }
    println!("{framed}");

    Ok(())
}

/// The operations under a level, by their words below it, with who may call them.
fn print_level(level: &Level, server: &ServerAddress, format: Format) -> Result<(), CommandError> {
    if format == Format::Json {
        let operations: Vec<Value> = level
            .operations
            .iter()
            .map(|operation| {
                serde_json::json!({
                    "words": level.words_below(operation),
                    "operation": operation.id,
                    "transport": operation.transport,
                    "proof": proof_word(operation.proof),
                    "summary": operation.one_line(),
                })
            })
            .collect();

        return print_json(&serde_json::json!({
            "level": level.describe(),
            "server": server.origin(),
            "operations": operations,
        }));
    }

    println!("Operations of `{}` at {server}:", level.describe());

    let mut rows = vec![vec![
        "OPERATION".to_owned(),
        "TRANSPORT".to_owned(),
        "PROOF".to_owned(),
        "SUMMARY".to_owned(),
    ]];
    for operation in &level.operations {
        rows.push(vec![
            level.words_below(operation),
            operation.transport.clone(),
            proof_word(operation.proof).to_owned(),
            operation.one_line(),
        ]);
    }
    print_columns(&rows);

    Ok(())
}

/// One operation: what it does, how it is sent and its fields.
fn print_operation(operation: &Operation, format: Format) -> Result<(), CommandError> {
    let fields = match &operation.input {
        Input::JsonBody(fields) => fields.as_slice(),
        Input::Unsupported(_) => &[],
    };

    if format == Format::Json {
        let fields: Vec<Value> = fields
            .iter()
            .map(|field| {
                serde_json::json!({
                    "name": field.name,
                    "type": field.value_type.describe(),
                    "nullable": field.nullable,
                    "required": field.required,
                    "description": field.description,
                })
            })
            .collect();

        return print_json(&serde_json::json!({
            "operation": operation.id,
            "summary": operation.summary,
            "description": operation.description,
            "method": operation.method,
            "path": operation.path,
            "proof": proof_word(operation.proof),
            "fields": fields,
        }));
    }

    println!("{}: {}", operation.id, operation.one_line());
    if let Some(description) = &operation.description {
        println!("{description}");
    }
    println!(
        "{} {}, proof {}",
        operation.method,
        operation.path,
        proof_word(operation.proof)
    );
    if let Input::Unsupported(reason) = &operation.input {
        println!("xxx board cannot send it: {reason}");

        return Ok(());
    }

    println!();
    let mut rows = vec![vec![
        "FIELD".to_owned(),
        "TYPE".to_owned(),
        "REQUIRED".to_owned(),
        "DESCRIPTION".to_owned(),
    ]];
    for field in fields {
        let type_text = match field.nullable {
            true => format!("{} or null", field.value_type.describe()),
            false => field.value_type.describe(),
        };
        let is_filled = field.name == korea_xxx_cli::values::REQUEST_KEY;
        let required = match (field.required, is_filled) {
            (_, true) => "filled",
            (true, false) => "yes",
            (false, false) => "no",
        };
        let description = field
            .description
            .as_deref()
            .and_then(|text| text.lines().next())
            .unwrap_or_default();

        rows.push(vec![
            field.name.clone(),
            type_text,
            required.to_owned(),
            description.to_owned(),
        ]);
    }
    print_columns(&rows);

    Ok(())
}

fn proof_word(proof: ProofRule) -> &'static str {
    match proof {
        ProofRule::Required => "required",
        ProofRule::Optional => "optional",
        ProofRule::None => "none",
    }
}

/// A refusal of the library before or while sending, with an error code of xxx.
impl From<BoardError> for CommandError {
    fn from(error: BoardError) -> Self {
        let code = match error.kind {
            ErrorKind::InvalidServer => ErrorCode::InvalidServer,
            ErrorKind::XBoardNotFound => ErrorCode::XBoardNotFound,
            ErrorKind::OperationNotFound => ErrorCode::OperationNotFound,
            ErrorKind::OperationAmbiguous => ErrorCode::OperationAmbiguous,
            ErrorKind::InvalidParameter => ErrorCode::InvalidParameter,
            ErrorKind::IdentityRequired => ErrorCode::IdentityRequired,
            ErrorKind::Unsupported => ErrorCode::Unsupported,
            ErrorKind::Failed => ErrorCode::Failed,
        };

        CommandError::new(code, error.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The forum's `posts/command/hide` as its contract describes it.
    fn hide() -> Operation {
        let document = serde_json::json!({
            "paths": { "/posts/command/hide": { "post": {
                "operationId": "forum.posts.command.hide",
                "summary": "Hide a post",
                "parameters": [{ "in": "header", "name": "x-xkeys-proof", "required": true }],
                "requestBody": { "content": { "application/json": { "schema": {
                    "type": "object",
                    "required": ["post"],
                    "properties": { "post": { "type": "integer" } }
                } } } }
            } } }
        });
        let contract = Contract::from_json(&document.to_string()).unwrap();

        contract.operations.into_iter().next().unwrap()
    }

    #[test]
    fn a_refusal_of_the_server_is_an_error_with_its_code_in_json() {
        let hide = hide();
        let body = br#"{"error_type":"forbidden","message":"the role writer may not hide posts","context":"role_too_low"}"#;
        let answer = Answer::from_http(403, body).unwrap();

        let error = show_answer(&hide, &answer, Format::Json).unwrap_err();

        let written: Value = serde_json::from_str(&error.to_json()).unwrap();
        assert_eq!(
            written,
            serde_json::json!({
                "error": {
                    "code": "role_too_low",
                    "message": "forum.posts.command.hide: 403 Forbidden, role_too_low: \
                                the role writer may not hide posts",
                },
            })
        );
    }

    #[test]
    fn a_refusal_before_sending_keeps_its_kind_as_the_code() {
        let error = CommandError::from(BoardError::new(
            ErrorKind::IdentityRequired,
            "forum.participants.query.me takes a signed request",
        ));

        let written: Value = serde_json::from_str(&error.to_json()).unwrap();

        assert_eq!(written["error"]["code"], "identity_required");
    }
}
