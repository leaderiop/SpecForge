//! `specforge new <kind> <id> "<title>" --in <file> [--<field> <value>]… [--verify kind:text]…`: create an entity
//! (ADR 0151); `--verify` only on a kind that accepts verify. The command line is one clap command ([`command`]) read
//! twice with the same builder: once to find the kind, once with the kind's declared fields as flags, which the
//! project's extensions declare at run time, so `specforge new phase --help` lists `--milestone`, `--slug`, `--goal`, …
//! and a misspelt flag gets clap's "did you mean". The edit, the help and every refusal come from the second reading. An open kind's members are set with
//! `specforge set` afterwards. Every option, `--path` included, may stand anywhere.

use crate::edit::execute_on;
use crate::outcome::{Exit, OutputArg, OutputFormat, Refusal};
use crate::project::ProjectArg;
use crate::terminal::{Stream, Terminal, err};
use clap::{Arg, ArgAction, ArgMatches, Command};
use specforge_ops::authoring::edit::{self, Edit, FieldInfo, Input, Obligation};
use specforge_ops::view::ProjectView;
use specforge_ops::{OpError, OpErrorKind};
use specforge_protocol_types::FieldType;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// What `specforge new` does: its line in `specforge --help` and its help's first line.
pub(crate) const ABOUT: &str = "Create an entity";

const KIND: &str = "new:kind";
const ID: &str = "new:id";
const TITLE: &str = "new:title";
const FIELDS: &str = "new:fields";
const IN: &str = "in";
const FIELD: &str = "field";
const VERIFY: &str = "verify";
const DRY_RUN: &str = "dry-run";
const REVISION: &str = "revision";
const HELP: &str = "help";

/// `specforge new`'s words, as the clap tree takes them: every one, unread, for [`command`] to read once the
/// project's kinds are known (`specforge new --help` lists the options).
#[derive(clap::Args)]
#[command(
    about = ABOUT,
    disable_help_flag = true,
    after_help = "`specforge new --help` lists its options; `specforge new <kind> --help` the kind's field flags too."
)]
pub(crate) struct Args {
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, num_args = 0..)]
    args: Vec<String>,
}

/// `new`'s own options, each declared once: `--path` and `--format` as every command declares them. `verify` is
/// whether the kind accepts a `verify` statement: `None` while the kind is not known yet (`--verify` is declared
/// hidden, so the first reading parses a line carrying it), `Some(false)` leaves `--verify` out.
fn options(verify: Option<bool>) -> Command {
    let mut cmd = Command::new("new")
        .bin_name("specforge new")
        .about(ABOUT)
        .disable_help_flag(true)
        .arg(
            Arg::new(IN)
                .long(IN)
                .value_name("FILE")
                .help("The file, relative to the project root; created when missing"),
        )
        .arg(
            Arg::new(FIELD)
                .long(FIELD)
                .action(ArgAction::Append)
                .value_name("NAME=VALUE")
                .help("Any field of the kind, by name: `--field path=src/a.rs`; the way to set one named like an option; repeat for several"),
        );
    if verify != Some(false) {
        cmd = cmd.arg(
            Arg::new(VERIFY)
                .long(VERIFY)
                .action(ArgAction::Append)
                .value_name("KIND:TEXT")
                .hide(verify.is_none())
                .help("A `verify` obligation: `kind:text` when the kind is one of this kind's verify kinds, else the whole text; repeat for several"),
        );
    }
    cmd.arg(
        Arg::new(REVISION)
            .long(REVISION)
            .value_name("REVISION")
            .help("The revision of the target file (`sha256:<digest>`, or `absent` for a new file); refused with `stale_revision` when the file has changed since"),
    )
    .arg(
        Arg::new(DRY_RUN)
            .long(DRY_RUN)
            .action(ArgAction::SetTrue)
            .help("Print the diff and write nothing"),
    )
    .arg(
        Arg::new(HELP)
            .short('h')
            .long(HELP)
            .action(ArgAction::SetTrue)
            .help("Print help (with a kind, that kind's field flags)"),
    )
    // Declared elsewhere with their own display order: placed after the options above.
    .arg(ProjectArg::arg().display_order(5))
    .arg(OutputArg::arg().display_order(6))
}

/// The fields that are flags of `new`, and those named like one of its options, which are not: for a kind that
/// accepts no verify statement (`verify` false), a field named `verify` is a flag.
fn split(fields: &[FieldInfo], verify: bool) -> (Vec<&FieldInfo>, Vec<&FieldInfo>) {
    let options = options(Some(verify));
    fields.iter().partition(|f| {
        !options
            .get_arguments()
            .any(|a| a.get_id() == f.name.as_str())
    })
}

/// `specforge new`'s command line, the one its help and both of its readings use: `<KIND> <ID> <TITLE>`, its own
/// options declared once, then either every word after the title (`kind` = `None`: what the line is read with to
/// find the kind) or that kind's declared fields as flags, leaving out a field named like an option. The bool is
/// whether the kind accepts a `verify` statement ([`edit::accepts_verify`]): `--verify` is offered only then.
pub(crate) fn command(kind: Option<(&str, &[FieldInfo], bool)>) -> Command {
    let hidden = kind.is_some();
    let mut cmd = options(kind.map(|(_, _, verify)| verify))
        .arg(
            Arg::new(KIND)
                .value_name("KIND")
                .required_unless_present(HELP)
                .hide(hidden)
                .help("The kind of entity (requirement, phase, …)"),
        )
        .arg(
            Arg::new(ID)
                .value_name("ID")
                .required_unless_present(HELP)
                .hide(hidden)
                .help("The new entity's id"),
        )
        .arg(
            Arg::new(TITLE)
                .value_name("TITLE")
                .required_unless_present(HELP)
                .hide(hidden)
                .help("The new entity's title"),
        );
    let Some((kind, fields, verify)) = kind else {
        return cmd
            .after_help(
                "The kind's fields are flags too: `specforge new <kind> --help` lists them.",
            )
            .arg(
                Arg::new(FIELDS)
                    .value_name("FIELDS")
                    .trailing_var_arg(true)
                    .allow_hyphen_values(true)
                    .num_args(0..)
                    .help("The kind's fields: `--<field> <value>`"),
            );
    };
    cmd = cmd.override_usage(format!("specforge new {kind} <ID> <TITLE> [OPTIONS]"));
    let (flagged, unflagged) = split(fields, verify);
    let unflagged: Vec<&FieldInfo> = unflagged.into_iter().filter(|f| f.settable()).collect();
    if !unflagged.is_empty() {
        let names: Vec<&str> = unflagged.iter().map(|f| f.name.as_str()).collect();
        cmd = cmd.after_help(format!(
            "{}: no flag of new (an option has the name); set with `--field {}=<value>`, or `specforge set <ID> <field> <value>` after creating.",
            names.join(", "),
            names[0]
        ));
    }
    for field in flagged {
        // A list takes its items as `set` takes them: each value one item, a reference list's split at commas too.
        let list = match field.field_type {
            FieldType::ReferenceList => {
                " (a list: repeat the flag for several items, or separate them with commas)"
            }
            FieldType::StringList | FieldType::EnumList => {
                " (a list: repeat the flag for several items; each value is one item, commas and all)"
            }
            _ => "",
        };
        // The help lists only what a person may write; a computed, harness or context field stays a hidden flag, so
        // a value given for one is refused by its writer, naming who writes it, not as an unknown argument.
        let mut arg = Arg::new(field.name.clone())
            .long(field.name.clone())
            .allow_hyphen_values(true)
            .action(ArgAction::Append)
            .hide(!field.settable())
            .help(format!("{}{list}", field.description));
        arg = match field.field_type {
            FieldType::ReferenceList => arg.value_name("ID,…"),
            FieldType::Block if field.typed => arg.value_name("JSON"),
            FieldType::BlockList => arg.value_name("JSON"),
            FieldType::Block => arg.value_name("NAME=TEXT"),
            FieldType::Date => arg.value_name("YYYY-MM-DD"),
            _ => arg.value_name("VALUE"),
        };
        cmd = cmd.arg(arg);
    }
    cmd
}

/// The fields `matches` sets, as the inputs `Create` takes; `verify` as [`split`] takes it.
fn inputs(
    fields: &[FieldInfo],
    verify: bool,
    matches: &ArgMatches,
) -> Result<BTreeMap<String, Input>, OpError> {
    let mut given: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for field in split(fields, verify).0 {
        if let Some(values) = matches.get_many::<String>(&field.name) {
            given.insert(&field.name, values.cloned().collect());
        }
    }
    let by_flag: Vec<&str> = given.keys().copied().collect();
    for word in matches.get_many::<String>(FIELD).into_iter().flatten() {
        let named = word.split_once('=').and_then(|(name, value)| {
            let field = fields.iter().find(|f| f.name == name.trim())?;
            Some((field.name.as_str(), value))
        });
        let Some((name, value)) = named else {
            return Err(OpError::new(
                OpErrorKind::InvalidInput,
                "invalid_edit",
                format!(
                    "--field takes NAME=VALUE, NAME a field of the kind; got '{}'",
                    word.split('=').next().unwrap_or(word)
                ),
            ));
        };
        if by_flag.contains(&name) {
            return Err(OpError::new(
                OpErrorKind::InvalidInput,
                "invalid_edit",
                format!("'{name}' is given twice: --{name} and --field {name}=…"),
            ));
        }
        given.entry(name).or_default().push(value.to_string());
    }
    let mut out = BTreeMap::new();
    for field in fields {
        let Some(values) = given.remove(field.name.as_str()) else {
            continue;
        };
        let input = match field.field_type {
            FieldType::ReferenceList | FieldType::StringList | FieldType::EnumList => {
                Input::Many(values)
            }
            // A typed block or a block list is JSON: an object, or an array of objects (ADR 0285).
            FieldType::BlockList | FieldType::Block if field.typed => {
                let [json] = values.as_slice() else {
                    return Err(OpError::new(
                        OpErrorKind::InvalidInput,
                        "invalid_edit",
                        format!("--{} takes one JSON value", field.name),
                    ));
                };
                serde_json::from_str(json).map_err(|e| {
                    OpError::new(
                        OpErrorKind::InvalidInput,
                        "invalid_edit",
                        format!("--{} takes JSON: {e}", field.name),
                    )
                })?
            }
            FieldType::Block => {
                let mut entries = BTreeMap::new();
                for value in &values {
                    let Some((name, text)) = value.split_once('=') else {
                        return Err(OpError::new(
                            OpErrorKind::InvalidInput,
                            "invalid_edit",
                            format!("--{} takes NAME=TEXT, got '{value}'", field.name),
                        ));
                    };
                    entries.insert(name.trim().to_string(), text.to_string());
                }
                Input::Entries(entries)
            }
            _ => match values.as_slice() {
                [one] => Input::One(one.clone()),
                _ => Input::Many(values),
            },
        };
        out.insert(field.name.clone(), input);
    }
    Ok(out)
}

impl Args {
    pub(crate) fn run(self, terminal: &Terminal, ports: &specforge_effects::Ports) -> Exit {
        // First reading: the kind, and the format a refusal before the fields are known is printed in.
        let first = match command(None)
            .no_binary_name(true)
            .try_get_matches_from(&self.args)
        {
            Ok(matches) => matches,
            Err(e) => {
                terminal.write_document(Stream::Err, &e.render().to_string());
                return Exit::Unjudged;
            }
        };
        let format = first
            .get_one::<OutputFormat>(OutputArg::NAME)
            .copied()
            .unwrap_or(OutputFormat::Human);
        let Some(kind) = first.get_one::<String>(KIND) else {
            // Only `new --help` gets here: the other positionals are required.
            terminal.write_document(
                Stream::Out,
                &format!("{}\n", command(None).render_long_help()),
            );
            return Exit::Passed;
        };
        // The project the words name is read before the line can be (ADR 0053 D7a): the fields are its own.
        let project = ProjectArg::scan(&self.args);
        let compiled = match project.compile(ports) {
            Ok(compiled) => compiled,
            Err(error) => return Refusal::of(format).report(terminal, &error),
        };
        let view = ProjectView::of(&compiled);
        if let Err(error) = view.kinds().declared(kind) {
            return Refusal::of(format).report(terminal, &error);
        }
        let fields = edit::fields_of(&view, kind);
        let accepts = edit::accepts_verify(&view, kind);
        // Second reading: every word, with the kind's fields. The edit, the help and the refusals come from it.
        let mut cmd = command(Some((kind, &fields, accepts)));
        let matches = match cmd
            .clone()
            .no_binary_name(true)
            .try_get_matches_from(&self.args)
        {
            Ok(matches) => matches,
            Err(e) => {
                terminal.write_document(Stream::Err, &e.render().to_string());
                return Exit::Unjudged;
            }
        };
        if matches.get_flag(HELP) {
            terminal.write_document(Stream::Out, &format!("{}\n", cmd.render_long_help()));
            return Exit::Passed;
        }
        let named = matches.get_one::<PathBuf>(ProjectArg::NAME);
        if named.map(PathBuf::as_path) != Some(project.path()) {
            err!(
                terminal,
                "error: --path names '{}' read before the kind's flags and '{}' after: give --path apart from a field's value (--<field>=<value>)",
                project.path().display(),
                named.map(|p| p.display().to_string()).unwrap_or_default()
            );
            return Exit::Unjudged;
        }
        let format = matches
            .get_one::<OutputFormat>(OutputArg::NAME)
            .copied()
            .unwrap_or(format);
        let verify_kinds = accepts.then(|| edit::verify_kinds_of(&view, kind));
        match edit(kind, &fields, verify_kinds, &matches) {
            Ok(edit) => execute_on(
                &compiled,
                vec![edit],
                matches.get_one::<String>(REVISION).cloned(),
                matches.get_flag(DRY_RUN),
                format,
                terminal,
            ),
            Err(error) => Refusal::of(format).report(terminal, &error),
        }
    }
}

/// The edit `matches`, the second reading of the line, asks for. `verify_kinds` is `None` for a kind that accepts no
/// verify statement: `--verify` is then no option, and a value under the id `verify` is a field's, never an obligation.
fn edit(
    kind: &str,
    fields: &[FieldInfo],
    verify_kinds: Option<&[String]>,
    matches: &ArgMatches,
) -> Result<Edit, OpError> {
    let file = matches.get_one::<String>(IN).cloned().ok_or_else(|| {
        OpError::new(
            OpErrorKind::InvalidInput,
            "invalid_edit",
            "new needs --in <file>, relative to the project root",
        )
    })?;
    let verify = verify_kinds.map_or_else(Vec::new, |kinds| {
        matches
            .get_many::<String>(VERIFY)
            .into_iter()
            .flatten()
            .map(|text| Obligation::parse(text, kinds))
            .collect()
    });
    Ok(Edit::Create {
        kind: kind.to_string(),
        id: matches.get_one::<String>(ID).cloned().unwrap_or_default(),
        title: matches
            .get_one::<String>(TITLE)
            .cloned()
            .unwrap_or_default(),
        file,
        fields: inputs(fields, verify_kinds.is_some(), matches)?,
        verify,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str) -> FieldInfo {
        FieldInfo {
            name: name.to_string(),
            field_type: FieldType::String,
            description: String::new(),
            required: false,
            typed: false,
            writer: None,
        }
    }

    #[specforge_test_macros::test(requirement = "FEATURE-131")]
    fn new_lists_only_the_fields_a_person_may_write() {
        use specforge_protocol_types::FieldWriter;
        let written_by = |name: &str, writer| FieldInfo {
            writer: Some(writer),
            ..field(name)
        };
        let fields = [
            field("text"),
            written_by("by_hand", FieldWriter::Human),
            written_by("in_force", FieldWriter::Computed),
            written_by("approval", FieldWriter::Harness),
            written_by("pack", FieldWriter::Context),
            written_by("format", FieldWriter::Computed),
        ];
        let cmd = command(Some(("decision", &fields, false)));
        let help = cmd.clone().render_long_help().to_string();
        for listed in ["--text", "--by_hand"] {
            assert!(help.contains(listed), "{listed}: {help}");
        }
        for unlisted in ["--in_force", "--approval", "--pack", "format: no flag"] {
            assert!(!help.contains(unlisted), "{unlisted}: {help}");
        }
        let matches = cmd
            .no_binary_name(true)
            .try_get_matches_from(["decision", "d1", "D", "--in_force", "true"])
            .expect("a computed field is still read, for its writer to refuse");
        assert_eq!(
            matches
                .get_many::<String>("in_force")
                .map(|v| v.cloned().collect::<Vec<_>>()),
            Some(vec!["true".to_string()])
        );
    }

    #[specforge_test_macros::test(requirement = "FEATURE-131")]
    fn a_field_named_like_an_option_of_new_is_no_flag_of_it() {
        let fields = [field("path"), field("format"), field("body")];
        let mut cmd = command(Some(("doc", &fields, false)));
        let arg = |cmd: &Command, id: &str| cmd.get_arguments().find(|a| a.get_id() == id).cloned();
        assert_eq!(
            arg(&cmd, "path")
                .unwrap()
                .get_help()
                .map(ToString::to_string),
            ProjectArg::arg().get_help().map(ToString::to_string)
        );
        assert_eq!(
            arg(&cmd, "format").unwrap().get_possible_values().len(),
            OutputArg::arg().get_possible_values().len()
        );
        assert!(arg(&cmd, "body").is_some());
        let help = cmd.render_long_help().to_string();
        assert!(help.contains("path, format: no flag of new"), "{help}");
        assert!(help.contains("specforge set"), "{help}");
    }

    #[specforge_test_macros::test(requirement = "FEATURE-131")]
    fn a_field_named_like_an_option_is_set_with_field() {
        let fields = [field("path"), field("body")];
        let cmd = command(Some(("doc", &fields, false)));
        let help = cmd.clone().render_long_help().to_string();
        assert!(help.contains("--field path=<value>"), "{help}");
        let read = |words: &[&str]| {
            let mut argv = vec!["new", "doc", "d1", "T"];
            argv.extend(words);
            let matches = cmd.clone().try_get_matches_from(argv).unwrap();
            inputs(&fields, false, &matches)
        };
        let set = read(&["--field", "path=src/a.rs", "--body", "y"]).unwrap();
        assert_eq!(set["path"], Input::One("src/a.rs".into()));
        assert_eq!(set["body"], Input::One("y".into()));
        let unknown = read(&["--field", "nope=x"]).unwrap_err().to_string();
        assert!(unknown.contains("nope"), "{unknown}");
        let twice = read(&["--field", "body=x", "--body", "y"])
            .unwrap_err()
            .to_string();
        assert!(
            twice.contains("given twice") && twice.contains("body"),
            "{twice}"
        );
    }

    #[specforge_test_macros::test(requirement = "FEATURE-131")]
    fn each_verify_is_read_with_the_new_kinds_verify_kinds() {
        let cmd = command(Some(("check", &[], true)));
        let matches = cmd
            .try_get_matches_from([
                "new",
                "check",
                "c1",
                "C",
                "--in",
                "c.spec",
                "--verify",
                "unit:twice is once",
                "--verify",
                "note: it is undoable",
            ])
            .unwrap();
        let Edit::Create { verify, .. } =
            edit("check", &[], Some(&["unit".to_string()]), &matches).unwrap()
        else {
            panic!("new creates");
        };
        let obligation = |kind: Option<&str>, text: &str| Obligation {
            kind: kind.map(String::from),
            text: text.to_string(),
        };
        assert_eq!(
            verify,
            [
                obligation(Some("unit"), "twice is once"),
                obligation(None, "note: it is undoable"),
            ]
        );
    }

    #[specforge_test_macros::test(requirement = "FEATURE-131")]
    fn a_kind_that_accepts_no_verify_refuses_verify() {
        let refused = command(Some(("check", &[], false)))
            .try_get_matches_from(["new", "check", "c1", "C", "--verify", "x"])
            .unwrap_err();
        assert_eq!(refused.kind(), clap::error::ErrorKind::UnknownArgument);
    }

    #[specforge_test_macros::test(requirement = "FEATURE-131")]
    fn the_first_reading_parses_verify_and_its_help_offers_none() {
        let cmd = command(None);
        let matches = cmd
            .clone()
            .try_get_matches_from(["new", "--verify", "x", "check", "c1", "C"])
            .unwrap();
        assert_eq!(
            matches
                .get_many::<String>(VERIFY)
                .map(|v| v.cloned().collect::<Vec<_>>()),
            Some(vec!["x".to_string()])
        );
        let help = cmd.clone().render_long_help().to_string();
        assert!(
            !help.lines().any(|l| l.trim_start().starts_with("--verify")),
            "{help}"
        );
    }

    #[specforge_test_macros::test(requirement = "FEATURE-131")]
    fn a_field_named_verify_is_a_flag_only_of_a_kind_that_accepts_no_verify() {
        let fields = [field("verify")];
        let accepting = command(Some(("check", &fields, true)))
            .render_long_help()
            .to_string();
        assert!(accepting.contains("verify: no flag of new"), "{accepting}");
        let cmd = command(Some(("task", &fields, false)));
        let help = cmd.clone().render_long_help().to_string();
        assert!(help.contains("--verify <VALUE>"), "{help}");
        assert!(!help.contains("no flag of new"), "{help}");
        let matches = cmd
            .try_get_matches_from([
                "new",
                "task",
                "t1",
                "T",
                "--in",
                "t.spec",
                "--verify",
                "cargo test",
            ])
            .unwrap();
        let Edit::Create { verify, fields, .. } =
            edit("task", &[field("verify")], None, &matches).unwrap()
        else {
            panic!("new creates");
        };
        assert!(verify.is_empty(), "{verify:?}");
        assert_eq!(fields["verify"], Input::One("cargo test".into()));
    }
}
