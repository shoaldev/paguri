//! SC-001: for 10,000 generated files, adding, renewing and removing an entry gives back the
//! original.

use std::time::SystemTime;

use paguri_core::aws_files::document::Document;
use paguri_core::keys::Keys;
use paguri_core::profile::ProfileName;
use proptest::prelude::*;

fn keys(n: u32) -> Keys {
    let value = |name: &str| format!("{name}{n}").into();
    Keys::new(value("ASIA"), value("s"), value("t"), SystemTime::now()).unwrap()
}

fn between() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        "[ \t]{1,3}",
        "[ \t]{0,2}[#;][ -~é]{0,12}",
    ]
}

/// A setting, or one with indented lines under it.
fn setting() -> impl Strategy<Value = String> {
    let name = prop_oneof![
        Just("aws_access_key_id".to_owned()),
        Just("region".to_owned()),
        "[a-zA-Z_]{1,10}",
    ];
    let more = prop::collection::vec("[ \t]{1,4}[a-z][ -~é]{0,8}", 0..3);
    (name, "[ ]{0,2}[=:][ ]{0,2}", "[ -~é]{0,16}", more).prop_map(|(name, sign, value, more)| {
        let first = format!("{name}{sign}{value}");
        [vec![first], more].concat().join("\n")
    })
}

fn section() -> impl Strategy<Value = String> {
    let name = prop_oneof![
        Just("default".to_owned()),
        Just("shop-prod2".to_owned()),
        Just("profile shop-prod".to_owned()),
        "[a-zA-Z0-9._/@+:-]{1,8}",
    ];
    let lines = prop::collection::vec(prop_oneof![between(), setting()], 0..6);
    let after = prop_oneof![Just(""), Just(" "), Just(" # note")];
    (name, after, lines).prop_map(|(name, after, lines)| {
        let header = format!("[{name}]{after}");
        [vec![header], lines].concat().join("\n")
    })
}

fn file() -> impl Strategy<Value = String> {
    let start = prop::collection::vec(between(), 0..3);
    let sections = prop::collection::vec(section(), 0..5);
    (start, sections, any::<bool>(), any::<bool>()).prop_map(|(start, sections, end, windows)| {
        let mut file = [start, sections].concat().join("\n");
        if end && !file.is_empty() {
            file.push('\n');
        }
        if windows {
            file = file.replace('\n', "\r\n");
        }
        file
    })
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 10_000,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn the_original_comes_back(original in file(), renewals in 0u32..3) {
        let profile = ProfileName::new("shop-prod").unwrap();
        let parse = |content: &[u8]| {
            Document::parse(content).map_err(|p| TestCaseError::fail(format!("{p:?}")))
        };
        let mut document = parse(original.as_bytes())?;
        prop_assert_eq!(document.foreign(&profile, &[]), None);
        let written = document.put(&profile, &keys(0), "eu-west-1");
        let mut known = written.lines;
        for n in 1..=renewals {
            // Read again each time, as from a file.
            let content = document.to_bytes();
            prop_assert!(content.starts_with(original.as_bytes()));
            document = parse(&content)?;
            prop_assert_eq!(document.foreign(&profile, &known), None);
            known = document.renew(&profile, &keys(n), &known).expect("our lines");
        }
        let mut document = parse(&document.to_bytes())?;
        document.remove(&profile, &known, written.added_newline);
        prop_assert_eq!(document.to_bytes(), original.as_bytes());
    }
}
