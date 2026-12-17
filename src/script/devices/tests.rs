use super::*;
use crate::script::tests::{case, TempDir};
use crate::spec::Device;

fn custom(test: &str) -> TempDir {
    TempDir::new(&format!("devices-{test}"))
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
fn a_slug_is_lowercase_with_dashes() {
    assert_eq!(slug("Arturia KeyStep 32"), "arturia-keystep-32");
    assert_eq!(slug("  MPK mini (3) "), "mpk-mini-3");
    assert_eq!(slug("!!"), "");
}

#[test]
fn each_new_device_gets_a_file_once() {
    let dir = custom("once");
    let found = names(&["Arturia KeyStep 32", "nanoKEY2"]);
    assert_eq!(
        capture(&dir, &found).unwrap(),
        vec!["device/arturia-keystep-32.lua", "device/nanokey2.lua"]
    );
    assert!(capture(&dir, &found).unwrap().is_empty(), "already there");
}

#[test]
fn an_existing_file_is_never_touched() {
    let dir = custom("kept");
    let path = dir.join(DIR).join("nanokey2.lua");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "-- mine\n").unwrap();
    assert!(capture(&dir, &names(&["nanoKEY2"])).unwrap().is_empty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "-- mine\n");
}

#[test]
fn no_device_writes_nothing() {
    let scratch = custom("none");
    let dir = scratch.join("home");
    assert!(capture(&dir, &[]).unwrap().is_empty());
    assert!(!dir.exists());
}

#[test]
fn a_written_file_loads_as_the_device_it_names() {
    let dir = custom("loads");
    let name = r#"Quote "and" back\slash"#;
    crate::script::home::ready(&dir).unwrap();
    capture(&dir, &names(&["Arturia KeyStep 32", name])).unwrap();
    let source = case("a_written_file_loads_as_the_device_it_names");
    let warn = super::super::config_defaults().instruments_warn;
    let scene =
        super::super::load_in(&source, "song.lua", 48000, None, Some(&dir), warn, false).unwrap();
    let devices: Vec<&Device> = scene.midi.iter().map(|source| &source.device).collect();
    assert_eq!(
        devices,
        vec![
            &Device::Named("Arturia KeyStep 32".to_string()),
            &Device::Named(name.to_string()),
        ]
    );
}
