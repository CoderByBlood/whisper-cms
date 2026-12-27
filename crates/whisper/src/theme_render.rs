//! `whisper theme render`: a template of the theme in a folder, rendered with a context, for its
//! author (specs/023-template-engine/contracts/whisper-cli.md, research R12).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use adapter_config::template_context;
use adapter_markup::Markdown;
use adapter_templates::Templates;
use adapter_wasm::WasmModules;
use application::configuration::{Invalid, Position, Problem, ProblemCode};
use application::extensions::{CheckError, theme_parts, try_templates};
use application::markup::{ContentMarkup, LinkAnswer, MarkupRules};
use application::menus::{self, PreparedMenus};
use application::regions::{self, PreparedRegions};
use application::telemetry::Metrics;
use application::templates::{RenderSettings, TemplateEngine};
use application::themes::inherit;
use domain::discovery::PageMetadata;
use domain::extension::Templates as Said;
use domain::html::PermittedHtml;
use domain::template::{CleanedHtml, Decimal, RenderFailure, RenderReason, Value};
use domain::theme::inheritance::Origin;
use serde_json::{Value as Json, json};

use crate::cli::{ReportFormat, ThemeRenderArgs};
use crate::extension::report::finish;
use crate::extension::{ports, resolved};
use crate::parent::{self, Found};
use crate::report::ExitStatus;
use crate::validate::{files_json, report_invalid};

/// How a rendering that did not give a page ended.
enum Stopped {
    /// A folder or file that cannot be read: why, for the JSON report, and what for people.
    Unread(&'static str, String),
    /// Problems of the theme or of the context, which the text names.
    Problems(Invalid, &'static str),
    /// The rendering failed in the template in this file.
    Failed(RenderFailure, PathBuf),
}

/// `whisper theme render`.
pub fn run(args: &ThemeRenderArgs, metrics: &impl Metrics) -> ExitStatus {
    let folder = resolved(&args.folder).ok();
    let named = folder.and_then(|folder| parent::of(&folder));
    let found = named.map(|named| parent::find(&named, &args.parent, metrics));
    let found = match found.transpose() {
        Ok(found) => found,
        Err(refusal) => return finish(args.format, Err(refusal)),
    };
    let rendered = render(args, found.as_ref(), metrics);
    match (args.format, rendered) {
        (ReportFormat::Human, Ok(html)) => {
            let _ = io::stdout().write_all(html.as_bytes());
            ExitStatus::Success
        }
        (ReportFormat::Json, Ok(html)) => {
            print_json("rendered", json!({ "html": html }));
            ExitStatus::Success
        }
        (format, Err(stopped)) => tell(format, stopped),
    }
}

/// The page, of a theme whose parent was `found` if it has one, or why there is none.
fn render(
    args: &ThemeRenderArgs,
    found: Option<&Found>,
    metrics: &impl Metrics,
) -> Result<String, Stopped> {
    let folder = resolved(&args.folder).map_err(|error| unread(&args.folder, &error))?;
    let modules = WasmModules::default();
    let refused = |error: CheckError| match error {
        CheckError::Refused(invalid) => Stopped::Problems(invalid, "the theme"),
        error => Stopped::Unread(
            error.code().as_str(),
            format!("{}: {error}", folder.display()),
        ),
    };
    let (templates, assets, said, theirs) = if let Some(found) = found {
        let child = theme_parts(&parent::ports(&modules), &folder).map_err(refused)?;
        let theme = inherit(&Templates, &child, &found.parts)
            .map_err(|unfit| Stopped::Problems(unfit.problems, "the theme with its parent"))?;
        let of_parent = theme
            .origins
            .iter()
            .filter(|(_, (), of)| *of == Origin::Parent);
        let of_parent: BTreeSet<_> = of_parent.map(|(name, ..)| name.clone()).collect();
        let place = found.parts.folder().to_path_buf();
        (
            theme.templates,
            theme.assets,
            theme.said,
            Some((of_parent, place)),
        )
    } else {
        let checked = try_templates(&ports(&modules, metrics), &folder);
        let (manifest, templates, assets) = checked.map_err(refused)?;
        (templates.map(Arc::new), assets, manifest.templates, None)
    };
    let context = args
        .context
        .as_deref()
        .map_or_else(|| Ok(Value::fields([])), read_context)?;
    let context = with_places(&said, &context);
    let mut out = String::new();
    let failure = |failure: RenderFailure| {
        let file = failure.template.file();
        let theirs = theirs.as_ref();
        let theirs = theirs.filter(|(names, _)| names.contains(&failure.template));
        let folder = theirs.map_or(&folder, |(_, place)| place);
        Stopped::Failed(
            failure,
            file.split('/')
                .fold(folder.clone(), |path, part| path.join(part)),
        )
    };
    let rendered = templates.as_ref().map_or_else(
        || {
            Err(RenderFailure {
                reason: RenderReason::NoTemplate,
                template: args.template.clone(),
                original: false,
                line: 0,
                column: 0,
            })
        },
        |templates| {
            Templates.render(
                templates,
                &args.template,
                &context,
                &RenderSettings {
                    time_zone: &args.time_zone,
                    assets: &assets.addresses("/"),
                },
                &mut out,
            )
        },
    );
    rendered.map_err(failure).map(|()| out)
}

/// `context`, and unless it has them, the `menus` and `regions` of a site that placed nothing where the theme
/// `said` that there can be something, and the `discovery` of a page that tells nothing.
fn with_places(said: &Said, context: &Value) -> Value {
    let (locations, regions) = (said.locations.all(), said.regions.all());
    let menus = menus::for_page(&PreparedMenus::default(), locations.keys(), None);
    let widgets = regions::for_page(&PreparedRegions::default(), regions.keys(), &[], None);
    let menus = (!locations.is_empty()).then(|| ("menus", menus.value()));
    let widgets = (!regions.is_empty()).then(|| ("regions", widgets.value()));
    let discovery = ("discovery", PageMetadata::default().value());
    let all = menus.into_iter().chain(widgets).chain([discovery]);
    Value::fields(all).and(context)
}

/// Tells why there is no page, and gives the exit status.
fn tell(format: ReportFormat, stopped: Stopped) -> ExitStatus {
    let status = match &stopped {
        Stopped::Unread(..) => ExitStatus::NoInput,
        Stopped::Problems(..) | Stopped::Failed(..) => ExitStatus::Failure,
    };
    match (format, stopped) {
        (ReportFormat::Human, Stopped::Unread(_, message)) => {
            error_lines(&format!("error: {message}\n"));
        }
        (ReportFormat::Human, Stopped::Problems(invalid, subject)) => {
            report_invalid(&invalid, subject);
        }
        (ReportFormat::Human, Stopped::Failed(failure, file)) => error_lines(&format!(
            "error[{}]: {}\n  --> {}:{}:{}\n",
            failure.reason,
            failure.reason.says(),
            file.display(),
            failure.line,
            failure.column
        )),
        (ReportFormat::Json, Stopped::Unread(reason, message)) => print_json(
            "refused",
            json!({ "reason": reason, "message": message, "files": [] }),
        ),
        (ReportFormat::Json, Stopped::Problems(invalid, subject)) => {
            let first = invalid
                .files
                .first()
                .and_then(|(_, problems)| problems.iter().next());
            print_json(
                "refused",
                json!({
                    "reason": first.map(|problem| problem.code.as_str()),
                    "message": invalid.summary(subject),
                    "files": files_json(&invalid),
                }),
            );
        }
        (ReportFormat::Json, Stopped::Failed(failure, _)) => print_json(
            "failed",
            json!({ "failure": {
                "reason": failure.reason.as_str(),
                "template": failure.template.as_str(),
                "line": failure.line,
                "column": failure.column,
            }}),
        ),
    }
    status
}

/// That `path` cannot be read, for `error`.
fn unread(path: &Path, error: &io::Error) -> Stopped {
    let (reason, says) = match error.kind() {
        io::ErrorKind::NotFound => ("not-found", "it does not exist".to_owned()),
        _ => ("unreadable", format!("it cannot be read: {error}")),
    };
    Stopped::Unread(reason, format!("{}: {says}", path.display()))
}

/// The context in the file at `path`: TOML when its name ends in `.toml`, and JSON otherwise.
fn read_context(path: &Path) -> Result<Value, Stopped> {
    let bytes = fs::read(path).map_err(|error| unread(path, &error))?;
    let problems =
        |problems: Vec<Problem>| Stopped::Problems(Invalid::new(problems), "the context");
    let text = String::from_utf8(bytes).map_err(|_| {
        problems(vec![
            Problem::new(ProblemCode::NotUtf8, path, "the file is not UTF-8")
                .help(Some("save it as UTF-8".to_owned())),
        ])
    })?;
    if path
        .extension()
        .is_some_and(|extension| extension == "toml")
    {
        return template_context(path, &text, clean)
            .map_err(|invalid| Stopped::Problems(invalid, "the context"));
    }
    let root: Json = serde_json::from_str(&text).map_err(|error| {
        let message = error.to_string();
        let message = message
            .split(" at line ")
            .next()
            .unwrap_or_default()
            .to_owned();
        let at = Position::new(
            u32::try_from(error.line()).unwrap_or(u32::MAX),
            u32::try_from(error.column()).unwrap_or(u32::MAX),
        );
        problems(vec![
            Problem::new(ProblemCode::Syntax, path, message)
                .at(at)
                .help(Some(
                    "see how values are written at https://www.json.org".to_owned(),
                )),
        ])
    })?;
    let mut found = Vec::new();
    let context = match root {
        Json::Object(fields) => object(fields, path, &mut found),
        _ => refuse(
            path,
            &mut found,
            ProblemCode::WrongType,
            "the context is not an object",
            "write the context as an object, such as `{ \"title\": \"Hello\" }`",
        ),
    };
    if found.is_empty() {
        Ok(context)
    } else {
        Err(problems(found))
    }
}

/// The value of a JSON object. `null` fields are left out; an object whose one key is `$html`
/// holds HTML.
fn object(fields: serde_json::Map<String, Json>, file: &Path, found: &mut Vec<Problem>) -> Value {
    if let Some(html) = fields.get("$html") {
        if fields.len() > 1 {
            return refuse(
                file,
                found,
                ProblemCode::InvalidValue,
                "an object with `$html` has other keys",
                "write HTML as `{ \"$html\": \"…\" }`, alone in its object",
            );
        }
        return match html.as_str().map(clean) {
            Some(Ok(html)) => Value::Html(html),
            Some(Err((code, message))) => refuse(
                file,
                found,
                code,
                &message,
                "write only the elements and attributes that content may have",
            ),
            None => refuse(
                file,
                found,
                ProblemCode::WrongType,
                "the value of `$html` is not text",
                "write HTML as text, such as `{ \"$html\": \"<b>x</b>\" }`",
            ),
        };
    }
    let fields = fields.into_iter().filter(|(_, value)| !value.is_null());
    Value::Fields(
        fields
            .map(|(name, value)| (name, json_value(value, file, found)))
            .collect::<BTreeMap<_, _>>()
            .into(),
    )
}

/// The value of `value`, one that is not `null` in an object.
fn json_value(value: Json, file: &Path, found: &mut Vec<Problem>) -> Value {
    match value {
        Json::Bool(yes) => Value::Bool(yes),
        Json::Number(number) => number.as_i64().map_or_else(
            || {
                Decimal::new(number.as_f64().unwrap_or_default())
                    .map_or(Value::Integer(0), Value::Decimal)
            },
            Value::Integer,
        ),
        Json::String(text) => Value::Text(text.into()),
        Json::Array(items) => Value::List(
            items
                .into_iter()
                .map(|item| json_value(item, file, found))
                .collect(),
        ),
        Json::Object(fields) => object(fields, file, found),
        Json::Null => refuse(
            file,
            found,
            ProblemCode::InvalidValue,
            "a list holds `null`",
            "leave the item out of the list",
        ),
    }
}

/// Keeps the problem `code` of `file`, and gives what stands for the value.
fn refuse(
    file: &Path,
    found: &mut Vec<Problem>,
    code: ProblemCode,
    message: &str,
    help: &str,
) -> Value {
    found.push(Problem::new(code, file, message).help(Some(help.to_owned())));
    Value::fields([])
}

/// `html` as content is cleaned: only what content may have, with its links as written.
fn clean(html: &str) -> Result<CleanedHtml, (ProblemCode, String)> {
    let permitted = PermittedHtml::default();
    let report = Markdown.inspect(html, MarkupRules::html(&permitted));
    let first = report.refused.first().map(|refused| refused.position);
    let message = first.map_or("the HTML is too complex".to_owned(), |at| {
        format!(
            "the HTML holds what content may not have, at its line {}, column {}",
            at.line, at.column
        )
    });
    Markdown
        .render(html, MarkupRules::html(&permitted), |written: &str, _| {
            LinkAnswer::Leads(written.to_owned())
        })
        .ok()
        .filter(|_| first.is_none())
        .map(|rendered| CleanedHtml::from(rendered.content))
        .ok_or((ProblemCode::HtmlNotPermitted, message))
}

/// Writes one JSON document with `outcome` and `fields`.
fn print_json(outcome: &str, mut fields: Json) {
    fields.as_object_mut().into_iter().for_each(|fields| {
        fields.insert("format".to_owned(), json!(1));
        fields.insert("outcome".to_owned(), json!(outcome));
    });
    let _ = io::stdout().write_all(format!("{fields}\n").as_bytes());
}

/// Writes `text` to standard error.
fn error_lines(text: &str) {
    let _ = io::stderr().write_all(text.as_bytes());
}
