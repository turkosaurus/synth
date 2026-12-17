use super::*;

/// The first line of a fixture's expectation, `<line> <pattern>`, where
/// `<line>` is `-` when the place is not in the fixture itself.
fn expectation(line: &str) -> Option<(&str, &str)> {
    line.strip_prefix("-- expect: ")?.split_once(' ')
}

/// The line in `name` that `at` names, or `-`.
fn line_in(name: &str, at: Option<&At>) -> String {
    at.filter(|at| at.file == name)
        .and_then(|at| at.line)
        .map_or("-".to_string(), |line| line.to_string())
}

/// Every scene in `tests/lua/reject/` fails to load with the error on its
/// first line, `-- expect: <line> ErrorKind::Variant { field: value, .. }`;
/// see [`matches_debug`]. Each file is loaded under its bare name, so an
/// expected error never holds a path that differs between machines.
#[test]
fn every_rejected_scene_fails_with_its_expected_error() {
    let mut failures = Vec::new();
    for path in &lua_files("reject") {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let source = std::fs::read_to_string(path).unwrap();
        let Some((line, want)) = source.lines().next().and_then(expectation) else {
            failures.push(format!("{name}: the first line must be `-- expect: …`"));
            continue;
        };
        let error = match load_source(&source, &name, 48000) {
            Ok(_) => {
                failures.push(format!("{name}: loaded, expected {want}"));
                continue;
            }
            Err(error) => error,
        };
        let got = format!("{:?}", error.kind());
        let at = line_in(&name, error.at());
        let want = want.strip_prefix("ErrorKind::").unwrap_or(want);
        if at != line || !matches_debug(&got, want) {
            failures.push(format!(
                "{name}: expected {line} {want}\n    got {at} {got}"
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Every scene in `tests/lua/warn/` loads with exactly the diagnostics its
/// first lines list, one `-- expect: <line> Variant { field: value, .. }`
/// each, matched as [`matches_debug`] matches.
#[test]
fn every_warned_scene_raises_exactly_its_expected_diagnostics() {
    let mut failures = Vec::new();
    for path in &lua_files("warn") {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let source = std::fs::read_to_string(path).unwrap();
        let expected: Vec<(&str, &str)> = source.lines().map_while(expectation).collect();
        if expected.is_empty() {
            failures.push(format!("{name}: the first line must be `-- expect: …`"));
            continue;
        }
        let scene = match load_source(&source, &name, 48000) {
            Ok(scene) => scene,
            Err(error) => {
                failures.push(format!("{name}: did not load: {error:?}"));
                continue;
            }
        };
        let reports = scene
            .reports
            .iter()
            .flat_map(|(_, report)| &report.diagnostics);
        let filter = scene
            .filter_report
            .iter()
            .flat_map(|report| &report.diagnostics);
        let found: Vec<_> = scene
            .tuning_diagnostics
            .iter()
            .chain(reports)
            .chain(filter)
            .chain(&scene.logged)
            .chain(&scene.diagnostics)
            .collect();
        let mut got: Vec<(String, String)> = found
            .iter()
            .map(|d| {
                let at = d.at.as_deref().map(At::parse);
                (line_in(&name, at.as_ref()), format!("{:?}", d.kind))
            })
            .collect();
        let mut missing = Vec::new();
        for (line, want) in &expected {
            match got
                .iter()
                .position(|(at, kind)| at == line && matches_debug(kind, want))
            {
                Some(i) => drop(got.remove(i)),
                None => missing.push(format!("{line} {want}")),
            }
        }
        if !missing.is_empty() || !got.is_empty() {
            failures.push(format!(
                "{name}: missing {missing:#?}\n    unexpected {got:#?}"
            ));
        }
        let warned = found
            .iter()
            .any(|d| d.severity() >= crate::spec::Severity::Warn);
        if scene.clean() == warned {
            failures.push(format!("{name}: clean() disagrees with its diagnostics"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn every_stock_scene_loads_clean_from_disk_and_from_memory() {
    let home = TempDir::new("stock-load");
    home::ready(&home).unwrap();
    for &(path, source) in home::STOCK.iter() {
        if !path.starts_with("scene/") || !path.ends_with(".lua") {
            continue;
        }
        let scene = load(&home.join(path), 48000, Some(&home), warn()).unwrap();
        assert!(scene.clean(), "{path}: {:?}", scene.diagnostics);
        let scene = load_in(source, path, 48000, None, None, warn(), false).unwrap();
        assert!(scene.clean(), "{path} from memory: {:?}", scene.diagnostics);
    }
    assert!(live(None, 48000, None, warn()).unwrap().clean());
}

#[test]
fn every_stock_module_loads() {
    for &(path, _) in home::STOCK.iter() {
        let Some(name) = path.strip_suffix(".lua") else {
            continue;
        };
        if name.starts_with("scene/") {
            continue;
        }
        let source = format!(
            "require('{}') return synth.scene({{}})",
            name.replace('/', ".")
        );
        load_source(&source, path, 48000).unwrap_or_else(|e| panic!("{path}: {e:#}"));
    }
}
