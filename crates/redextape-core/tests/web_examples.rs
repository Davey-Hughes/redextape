use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use redextape_core::language::{Language, ParseFor};
use redextape_core::typeck::{result_type, typecheck};
use redextape_core::value::MAX_PRINT_NODES;
use redextape_core::{format, lints, run};

// Read the manifest's single-quoted fields without pulling a TypeScript parser into this test.
fn field<'a>(row: &'a str, key: &str) -> Result<&'a str, String> {
    let prefix = format!("{key}: '");
    let mut fields = row.lines().filter_map(|line| line.trim().strip_prefix(&prefix));
    let value = fields.next().and_then(|value| value.strip_suffix("',"));
    if fields.next().is_some() {
        return Err(format!("duplicate {key} field in {row}"));
    }
    value.ok_or_else(|| format!("missing {key} field in {row}"))
}

// Nested outcomes may close braces; closing the outer row inside its body would hide an array member.
fn row_body_is_supported(row: &str) -> bool {
    if row.contains("...") || row.contains('\\') {
        return false;
    }
    let mut depth = 0;
    let mut quoted = false;
    for ch in row.chars() {
        match ch {
            '\'' => quoted = !quoted,
            _ if quoted => {}
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            '}' | '"' | '`' | '/' => return false,
            _ => {}
        }
    }
    !quoted && depth == 0
}

fn manifest_values(manifest: &str) -> Result<BTreeMap<&str, &str>, String> {
    let syntax = || "unsupported example manifest syntax".to_owned();
    let (_, declarations) = manifest.split_once("const SUM_TO: Example = {\n").ok_or_else(syntax)?;
    let (sum_to, entries) =
        declarations.split_once("\n}\n\nexport const EXAMPLES: readonly Example[] = [\n").ok_or_else(syntax)?;
    let (mut entries, following) = entries.split_once("\n]\n").ok_or_else(syntax)?;
    // A following declaration rules out an initializer that continues on the next line.
    let following = following.trim_start();
    let following = if let Some(doc) = following.strip_prefix("/**") {
        doc.split_once("*/").ok_or_else(syntax)?.1.trim_start()
    } else {
        following
    };
    if !following.starts_with("export const FIRST_LOAD:") {
        return Err(syntax());
    }

    let mut values = BTreeMap::new();
    let mut seen_sum_to = false;
    while !entries.is_empty() {
        let (row, rest) = if let Some(rest) = entries.strip_prefix("  SUM_TO,") {
            seen_sum_to = true;
            (sum_to, rest)
        } else if let Some(object) = entries.strip_prefix("  {\n") {
            object.split_once("\n  },").ok_or_else(syntax)?
        } else {
            return Err(format!("unsupported EXAMPLES entry: {}", entries.lines().next().unwrap_or_default()));
        };
        if !row_body_is_supported(row) {
            return Err("unsupported EXAMPLES row boundary".to_owned());
        }
        let id = field(row, "id")?;
        if values.insert(id, field(row, "value")?).is_some() {
            return Err(format!("duplicate example {id} in manifest"));
        }
        entries = if rest.is_empty() { rest } else { rest.strip_prefix('\n').ok_or_else(syntax)? };
    }
    if !seen_sum_to {
        return Err("EXAMPLES must include SUM_TO once".to_owned());
    }
    Ok(values)
}

#[test]
fn manifest_rejects_commented_members_and_array_expressions() {
    let shape = "  {\n    id: 'shapes',\n    description: 'See https://example.com/shapes',\n    value: '19',\n  },\n";
    let manifest = format!(
        "const SUM_TO: Example = {{\n  id: 'sum-to',\n  value: '15',\n}}\n\n\
         export const EXAMPLES: readonly Example[] = [\n{shape}  SUM_TO,\n]\n\n\
         export const FIRST_LOAD: Example = SUM_TO\n"
    );
    assert_eq!(manifest_values(&manifest).unwrap(), BTreeMap::from([("shapes", "19"), ("sum-to", "15")]));

    let cases = [
        ("commented SUM_TO", "  SUM_TO,\n", "  /*\n  SUM_TO,\n  */\n"),
        ("commented shapes", shape, &format!("  /*\n{shape}  */\n")),
        ("line comment in shapes", "    value: '19',\n", "    value: '19',\n    // comment\n"),
        ("block comment in SUM_TO", "  value: '15',\n", "  value: '15',\n  /* comment */\n"),
        ("spread SUM_TO", "  SUM_TO,\n", "  SUM_TO,\n  ...[SUM_TO],\n"),
        (
            "spread after alternate row close",
            "\n  },\n",
            "\n  } , ...{\n    *[Symbol.iterator]() { yield SUM_TO },\n  },\n",
        ),
        ("spread inside row", "\n  },\n", "\n    ...SUM_TO,\n  },\n"),
        ("alternate row close without spread", "\n  },\n", "\n    }, SUM_TO, { id: 'extra', value: '20',\n  },\n"),
        ("continued initializer", "\n]\n", "\n]\n.concat([SUM_TO])\n"),
    ];
    let accepted: Vec<_> = cases
        .into_iter()
        .filter_map(|(name, from, to)| {
            assert!(manifest.contains(from), "invalid fixture: {name}");
            let changed = manifest.replacen(from, to, 1);
            manifest_values(&changed).is_ok().then_some(name)
        })
        .collect();
    assert!(accepted.is_empty(), "accepted unsupported examples: {accepted:?}");
}

#[test]
fn web_examples_are_formatted_clean_and_match_the_manifest() {
    let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src");
    let manifest = fs::read_to_string(web.join("examples.ts")).unwrap();
    let mut values = manifest_values(&manifest).unwrap_or_else(|why| panic!("examples.ts: {why}"));
    for entry in fs::read_dir(web.join("examples")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "rxt") {
            continue;
        }
        let id = path.file_stem().unwrap().to_str().unwrap();
        let want = values.remove(id).unwrap_or_else(|| panic!("missing example {id} in manifest"));
        let src = fs::read_to_string(&path).unwrap();
        let formatted = format(&src).unwrap_or_else(|why| panic!("{id}: formatter diagnostics {why:?}"));
        assert_eq!(formatted, src, "{id}: formatter fixed point");

        let language = Language::Redextape;
        let (program, diagnostics) = language.parse(&src, ParseFor::Run);
        assert!(diagnostics.is_empty(), "{id}: parse diagnostics {diagnostics:?}");
        let program = program.unwrap();
        let diagnostics = typecheck(&program);
        assert!(diagnostics.is_empty(), "{id}: type diagnostics {diagnostics:?}");
        let diagnostics = lints::check(&program);
        assert!(diagnostics.is_empty(), "{id}: lint diagnostics {diagnostics:?}");

        let ty = result_type(&program).unwrap();
        let value = run(&src).unwrap_or_else(|why| panic!("{id}: reference run failed: {why:?}"));
        assert_eq!(language.value_text(&value, &ty, MAX_PRINT_NODES).as_deref(), Some(want), "{id}: reference value");
    }
    assert!(values.is_empty(), "manifest rows without example files: {values:?}");
}
