//! An editor of the AWS files that works on whole lines and keeps every other byte. It follows what
//! the AWS CLI was seen to do (002, research R1). No access to files here.

use std::ops::Range;

use secrecy::ExposeSecret;
use sha2::{Digest as _, Sha256};

use crate::keys::Keys;
use crate::profile::ProfileName;

const KEY_SETTINGS: [&str; 3] = [
    "aws_access_key_id",
    "aws_secret_access_key",
    "aws_session_token",
];

/// Why a file is not written. Holds no text of the file.
#[derive(Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub what: &'static str,
}

/// The lines of a credentials or config file. No `Debug`: they hold keys.
pub struct Document {
    lines: Vec<Line>,
}

struct Line {
    /// With its ending.
    bytes: Vec<u8>,
    kind: Kind,
}

enum Kind {
    Blank,
    Comment,
    /// What is between the brackets.
    Header(String),
    /// Its name, in lower case.
    Setting(String),
    /// An indented line that belongs to the setting above.
    Continued,
}

/// What `put` wrote.
pub struct Written {
    /// A hash of each line.
    pub lines: Vec<String>,
    pub added_newline: bool,
    /// It took the place of an entry.
    pub replaced: bool,
}

impl Document {
    pub fn parse(content: &[u8]) -> Result<Self, Problem> {
        let line_of = |at: usize| content[..at].iter().filter(|b| **b == b'\n').count() + 1;
        let text = std::str::from_utf8(content).map_err(|e| Problem {
            line: line_of(e.valid_up_to()),
            what: "text that is not UTF-8",
        })?;
        if text.starts_with('\u{feff}') {
            return Err(Problem {
                line: 1,
                what: "a byte order mark, which AWS tools refuse",
            });
        }

        let mut lines = Vec::new();
        let mut in_section = false;
        // The indentation of the last header or setting, and whether a setting can go on.
        let mut level = 0;
        let mut open = false;
        for (index, whole) in text.split_inclusive('\n').enumerate() {
            let problem = |what| Problem {
                line: index + 1,
                what,
            };
            let line = without_ending(whole);
            if line.contains('\r') {
                return Err(problem("a carriage return without a line feed"));
            }
            let trimmed = line.trim();
            let indent = line.chars().take_while(|c| c.is_whitespace()).count();
            let kind = if trimmed.is_empty() {
                Kind::Blank
            } else if trimmed.starts_with(['#', ';']) {
                Kind::Comment
            } else if open && indent > level {
                Kind::Continued
            } else if let Some(rest) = trimmed.strip_prefix('[') {
                let name = rest.split_once(']').map(|(name, _)| name);
                let name = name.filter(|n| !n.is_empty());
                let name = name.ok_or(problem("a section without a name in brackets"))?;
                (in_section, open, level) = (true, false, indent);
                Kind::Header(name.trim().into())
            } else {
                if !in_section {
                    return Err(problem("text before the first section"));
                }
                let name = trimmed.split_once(['=', ':']).map(|(name, _)| name.trim());
                let name = name.filter(|n| !n.is_empty());
                let name = name.ok_or(problem("a line that is no setting"))?;
                (open, level) = (true, indent);
                Kind::Setting(name.to_lowercase())
            };
            lines.push(Line {
                bytes: whole.into(),
                kind,
            });
        }
        Ok(Self { lines })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.lines.iter().flat_map(|l| l.bytes.clone()).collect()
    }

    /// Credentials file: a hash of what is there under the name of the profile and is not known to
    /// be ours; none if nothing is.
    pub fn foreign(&self, profile: &ProfileName, known: &[String]) -> Option<String> {
        let sections = self.sections(|name| name == profile.as_str());
        let ours = |span: &Range<usize>| {
            let mut lines = self.lines[span.clone()].iter();
            lines.all(|line| known.contains(&line.hash()))
        };
        match &sections[..] {
            [] => None,
            [span] if ours(span) => None,
            spans => Some(self.hash(spans.iter().cloned().flatten())),
        }
    }

    /// Credentials file: writes the entry of a profile, in place of all that is there under its name
    /// or at the end.
    pub fn put(&mut self, profile: &ProfileName, keys: &Keys, region: &str) -> Written {
        let ending = self.ending();
        let header = format!("[{profile}]");
        let mut lines = vec![Line::new(
            Kind::Header(profile.to_string()),
            &header,
            ending,
        )];
        lines.extend(key_lines(keys, ending));
        let region = format!("region = {region}");
        lines.push(Line::new(Kind::Setting("region".into()), &region, ending));
        let hashes = lines.iter().map(Line::hash).collect();

        let mut added_newline = false;
        let sections = self.sections(|name| name == profile.as_str());
        let replaced = !sections.is_empty();
        if let Some((first, others)) = sections.split_first() {
            for span in others.iter().rev() {
                self.lines.drain(span.clone());
            }
            self.lines.splice(first.clone(), lines);
        } else {
            if let Some(last) = self.lines.last_mut()
                && !last.bytes.ends_with(b"\n")
            {
                last.bytes.extend_from_slice(ending.as_bytes());
                added_newline = true;
            }
            self.lines.extend(lines);
        }
        Written {
            lines: hashes,
            added_newline,
            replaced,
        }
    }

    /// Credentials file: changes the three key lines where they are. Gives the hashes of our lines
    /// after that, or none, and no change, if one of the three is no longer ours.
    pub fn renew(
        &mut self,
        profile: &ProfileName,
        keys: &Keys,
        known: &[String],
    ) -> Option<Vec<String>> {
        let ending = self.ending();
        let mut hashes = known.to_vec();
        let mut changes = Vec::new();
        for (name, line) in KEY_SETTINGS.into_iter().zip(key_lines(keys, ending)) {
            let spans = self.sections(|section| section == profile.as_str());
            let at = spans.into_iter().flatten().find(|i| {
                let goes_on = self.lines.get(i + 1).map(|l| &l.kind);
                self.lines[*i].is_setting(|n| n == name)
                    && known.contains(&self.lines[*i].hash())
                    && !matches!(goes_on, Some(Kind::Continued))
            })?;
            let old = self.lines[at].hash();
            hashes.retain(|h| *h != old);
            hashes.push(line.hash());
            changes.push((at, line));
        }
        for (at, line) in changes {
            self.lines[at] = line;
        }
        Some(hashes)
    }

    /// Credentials file: takes out our lines. The header stays if somebody else's line is left
    /// under it.
    ///
    /// The line break that `put` added goes when nothing follows. If a section does, its name is
    /// given back: should that be ours too, the line break is now for its entry to take along.
    pub fn remove(
        &mut self,
        profile: &ProfileName,
        known: &[String],
        added_newline: bool,
    ) -> Option<String> {
        let mut ours = vec![false; self.lines.len()];
        for span in self.sections(|name| name == profile.as_str()) {
            let mut left = false;
            let mut in_ours = false;
            for i in span.start + 1..span.end {
                match self.lines[i].kind {
                    Kind::Blank => continue,
                    Kind::Continued => {}
                    Kind::Setting(_) => in_ours = known.contains(&self.lines[i].hash()),
                    Kind::Comment | Kind::Header(_) => {
                        left = true;
                        continue;
                    }
                }
                ours[i] = in_ours;
                left |= !in_ours;
            }
            ours[span.start] = !left && known.contains(&self.lines[span.start].hash());
        }
        let after = ours.iter().rposition(|o| *o).map(|i| i + 1);
        let next = after.and_then(|i| self.lines.get(i)).map(|l| &l.kind);
        let heir = match next {
            Some(Kind::Header(name)) if added_newline => Some(name.clone()),
            _ => None,
        };
        let was_last = after == Some(self.lines.len());
        self.take_out(&ours);
        if added_newline
            && was_last
            && let Some(last) = self.lines.last_mut()
        {
            last.bytes.truncate(last.text().len());
        }
        heir
    }

    /// Config file: a hash of the settings that make AWS tools pass over the credentials file.
    pub fn overriding(&self, profile: &ProfileName) -> Option<String> {
        let found = self.overriding_lines(profile);
        let lines = (0..found.len()).filter(|i| found[*i]);
        found.contains(&true).then(|| self.hash(lines))
    }

    pub fn remove_overriding(&mut self, profile: &ProfileName) {
        let found = self.overriding_lines(profile);
        self.take_out(&found);
    }

    fn overriding_lines(&self, profile: &ProfileName) -> Vec<bool> {
        let overrides = |name: &str| {
            name == "role_arn" || name == "web_identity_token_file" || name.starts_with("sso_")
        };
        let mut found = vec![false; self.lines.len()];
        for span in self.sections(|name| config_profile(name) == Some(profile.as_str())) {
            let mut inside = false;
            for i in span {
                match &self.lines[i].kind {
                    Kind::Setting(_) => inside = self.lines[i].is_setting(overrides),
                    Kind::Continued => {}
                    _ => continue,
                }
                found[i] = inside;
            }
        }
        found
    }

    /// From each header with the name to its last setting. Comments and blank lines after that are
    /// not part of it: they may belong to what follows.
    fn sections(&self, wanted: impl Fn(&str) -> bool) -> Vec<Range<usize>> {
        let mut sections: Vec<Range<usize>> = Vec::new();
        let mut inside = false;
        for (i, line) in self.lines.iter().enumerate() {
            match &line.kind {
                Kind::Header(name) => {
                    inside = wanted(name);
                    if inside {
                        sections.push(i..i + 1);
                    }
                }
                Kind::Setting(_) | Kind::Continued if inside => {
                    if let Some(section) = sections.last_mut() {
                        section.end = i + 1;
                    }
                }
                _ => {}
            }
        }
        sections
    }

    fn take_out(&mut self, lines: &[bool]) {
        let mut lines = lines.iter();
        self.lines.retain(|_| lines.next() != Some(&true));
    }

    fn hash(&self, lines: impl Iterator<Item = usize>) -> String {
        let text: Vec<_> = lines.map(|i| self.lines[i].hash()).collect();
        hash(text.join("\n").as_bytes())
    }

    fn ending(&self) -> &'static str {
        let first = self.lines.first();
        if first.is_some_and(|l| l.bytes.ends_with(b"\r\n")) {
            "\r\n"
        } else {
            "\n"
        }
    }
}

impl Line {
    fn new(kind: Kind, text: &str, ending: &str) -> Self {
        let bytes = [text, ending].concat().into_bytes();
        Self { bytes, kind }
    }

    fn text(&self) -> &[u8] {
        let line = self.bytes.strip_suffix(b"\n").unwrap_or(&self.bytes);
        line.strip_suffix(b"\r").unwrap_or(line)
    }

    fn hash(&self) -> String {
        hash(self.text())
    }

    fn is_setting(&self, wanted: impl Fn(&str) -> bool) -> bool {
        matches!(&self.kind, Kind::Setting(name) if wanted(name))
    }
}

fn key_lines(keys: &Keys, ending: &str) -> [Line; 3] {
    let values = [
        &keys.access_key_id,
        &keys.secret_access_key,
        &keys.session_token,
    ];
    std::array::from_fn(|i| {
        let (name, value) = (KEY_SETTINGS[i], values[i].expose_secret());
        Line::new(
            Kind::Setting(name.into()),
            &format!("{name} = {value}"),
            ending,
        )
    })
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn without_ending(line: &str) -> &str {
    match line.strip_suffix('\n') {
        Some(line) => line.strip_suffix('\r').unwrap_or(line),
        None => line,
    }
}

/// The profile of a section of the config file: `default`, `profile name` or `profile "name"`.
fn config_profile(header: &str) -> Option<&str> {
    if header == "default" {
        return Some(header);
    }
    let name = header.strip_prefix("profile")?;
    if !name.starts_with(char::is_whitespace) {
        return None;
    }
    let name = name.trim();
    let quoted = |q| name.strip_prefix(q).and_then(|n| n.strip_suffix(q));
    Some(quoted('"').or_else(|| quoted('\'')).unwrap_or(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    const ENTRY: &str = "[p]\naws_access_key_id = ASIA1\naws_secret_access_key = s1\n\
                         aws_session_token = t1\nregion = eu-west-1\n";

    fn p() -> ProfileName {
        ProfileName::new("p").unwrap()
    }

    fn keys(n: u32) -> Keys {
        let value = |name: &str| format!("{name}{n}").into();
        Keys::new(value("ASIA"), value("s"), value("t"), SystemTime::now()).unwrap()
    }

    fn parse(text: &str) -> Document {
        match Document::parse(text.as_bytes()) {
            Ok(document) => document,
            Err(problem) => panic!("{text:?}: {problem:?}"),
        }
    }

    fn text(document: &Document) -> String {
        String::from_utf8(document.to_bytes()).unwrap()
    }

    /// Puts the entry, checks the result, and hands it on.
    fn put(before: &str, after: &str) -> (Document, Written) {
        let mut document = parse(before);
        let written = document.put(&p(), &keys(1), "eu-west-1");
        assert_eq!(text(&document), after);
        (document, written)
    }

    fn comes_back(before: &str, after: &str) {
        let (mut document, written) = put(before, after);
        assert_eq!(document.foreign(&p(), &written.lines), None);
        document.remove(&p(), &written.lines, written.added_newline);
        assert_eq!(text(&document), before);
    }

    #[test]
    fn refuses_what_the_aws_cli_refuses() {
        for (content, line) in [
            (&b"stray\n[p]\n"[..], 1),
            (b"a = b\n", 1),
            (b"[p]\nstray\n", 2),
            (b"[p]\n= x\n", 2),
            (b"[p\na = b\n", 1),
            (b"[]\n", 1),
            (b"\xef\xbb\xbf[p]\n", 1),
            (b"[p]\n# \xe9\n", 2),
            (b"[p]\ra = b\r", 1),
            (b"[p]\r\na = b\r", 2),
        ] {
            let problem = Document::parse(content).err().unwrap();
            assert_eq!(problem.line, line, "{content:?}");
        }
    }

    #[test]
    fn reads_what_the_aws_cli_reads() {
        for content in [
            "",
            "\n",
            "; c\n  # c\n[p]\na = b\n",
            "[p] # note\nA : b",
            "[p]\ns3 =\n  a = b\n\n  c\n[q]\n",
            "[p]\r\na = b\r\n",
            "[q]\n[q]\n",
        ] {
            assert_eq!(text(&parse(content)), content);
        }
    }

    #[test]
    fn goes_to_the_end_and_comes_out_again() {
        comes_back("", ENTRY);
        let others = "# mine\n[q]\na = b\n\n# end\n";
        comes_back(others, &format!("{others}{ENTRY}"));
    }

    #[test]
    fn a_missing_last_line_break_is_missing_again() {
        comes_back("[q]\na = b", &format!("[q]\na = b\n{ENTRY}"));
        let windows = ENTRY.replace('\n', "\r\n");
        comes_back("[q]\r\na = b", &format!("[q]\r\na = b\r\n{windows}"));
    }

    #[test]
    fn keeps_the_line_ending_of_the_file() {
        let windows = ENTRY.replace('\n', "\r\n");
        comes_back("[q]\r\n", &format!("[q]\r\n{windows}"));
    }

    #[test]
    fn the_line_break_stays_when_something_follows() {
        let (document, written) = put("[q]\na = b", &format!("[q]\na = b\n{ENTRY}"));
        let mut document = parse(&format!("{}[r]\n", text(&document)));
        document.remove(&p(), &written.lines, written.added_newline);
        assert_eq!(text(&document), "[q]\na = b\n[r]\n");
    }

    #[test]
    fn renews_only_the_three_lines() {
        let (document, written) = put("[q]\n", &format!("[q]\n{ENTRY}"));
        let mut document = parse(&format!("{}output = json\n[r]\n", text(&document)));
        let known = document.renew(&p(), &keys(2), &written.lines).unwrap();
        let expected = format!("[q]\n{ENTRY}output = json\n[r]\n")
            .replace("ASIA1", "ASIA2")
            .replace("s1", "s2")
            .replace("t1", "t2");
        assert_eq!(text(&document), expected);
        document.remove(&p(), &known, false);
        assert_eq!(text(&document), "[q]\n[p]\noutput = json\n[r]\n");
    }

    #[test]
    fn does_not_renew_over_the_keys_of_somebody_else() {
        let (document, written) = put("", ENTRY);
        for changed in [
            text(&document).replace("s1", "theirs"),
            text(&document).replace("s1\n", "s1\n  more\n"),
            text(&document).replace("[p]", "[q]"),
            String::new(),
        ] {
            let mut document = parse(&changed);
            assert!(document.renew(&p(), &keys(2), &written.lines).is_none());
            assert_eq!(text(&document), changed);
        }
    }

    #[test]
    fn takes_only_our_lines_out_of_a_changed_entry() {
        let (_, written) = put("", ENTRY);
        for (changed, left) in [
            (ENTRY.replace("eu-west-1", "x"), "[p]\nregion = x\n"),
            (ENTRY.replace("region", "# note\nregion"), "[p]\n# note\n"),
            (ENTRY.replace("s1\n", "s1\n  more\n"), ""),
            (
                ENTRY.replace("s1", "s9"),
                "[p]\naws_secret_access_key = s9\n",
            ),
            (format!("{ENTRY}\n# after\n"), "\n# after\n"),
        ] {
            let mut document = parse(&changed);
            document.remove(&p(), &written.lines, false);
            assert_eq!(text(&document), left, "{changed}");
        }
    }

    #[test]
    fn knows_a_foreign_entry() {
        let (_, written) = put("", ENTRY);
        let foreign = |content: &str| parse(content).foreign(&p(), &written.lines);
        assert_eq!(foreign("[q]\na = b\n"), None);
        assert_eq!(foreign(ENTRY), None);
        assert_eq!(foreign(&format!("{ENTRY}# after\n")), None);
        for content in [
            "[p]\naws_access_key_id = AKIA\n",
            "[ p ]\n",
            &ENTRY.replace("t1", "t2"),
            &format!("{ENTRY}output = json\n"),
            &format!("{ENTRY}{ENTRY}"),
        ] {
            assert!(foreign(content).is_some(), "{content}");
        }
        assert_ne!(foreign("[p]\na = b\n"), foreign("[p]\na = c\n"));
        assert!(parse(ENTRY).foreign(&p(), &[]).is_some());
    }

    #[test]
    fn replaces_a_foreign_entry_where_it_is() {
        put(
            "[a]\n[p]\n# x\nk = v\n\n# after\n[b]\n",
            &format!("[a]\n{ENTRY}\n# after\n[b]\n"),
        );
        put("[p]\nk = v\n[b]\n[p]\nk = w", &format!("{ENTRY}[b]\n"));
        put("[p]\nk = v", ENTRY);
    }

    #[test]
    fn finds_settings_that_pass_over_the_credentials_file() {
        for header in ["profile p", "profile   p", "profile \"p\"", "profile 'p'"] {
            for setting in [
                "role_arn = x",
                "ROLE_ARN=x",
                "web_identity_token_file = x",
                "sso_session = x",
                "sso_account_id : 1",
            ] {
                let config = parse(&format!("[{header}]\nregion = x\n{setting}\n"));
                assert!(config.overriding(&p()).is_some(), "{header} {setting}");
            }
        }
    }

    #[test]
    fn passes_over_settings_that_change_nothing() {
        for config in [
            "[profile p]\nregion = x\noutput = json\n",
            "[profile p]\naws_access_key_id = x\ncredential_process = y\n",
            "[profile p]\nsource_profile = q\nmfa_serial = x\n",
            "[profile p]\ns3 =\n  role_arn = x\n",
            "[profile q]\nrole_arn = x\n",
            "[p]\nrole_arn = x\n",
            "[profilep]\nrole_arn = x\n",
            "[sso-session p]\nsso_region = x\n",
        ] {
            assert_eq!(parse(config).overriding(&p()), None, "{config}");
        }
    }

    #[test]
    fn default_has_two_names_in_the_config_file() {
        let default = ProfileName::default();
        for header in ["default", "profile default"] {
            let config = parse(&format!("[{header}]\nrole_arn = x\n"));
            assert!(config.overriding(&default).is_some(), "{header}");
        }
    }

    #[test]
    fn takes_only_those_settings_out_of_the_config_file() {
        let mut config = parse(
            "[profile p]\nregion = x\nrole_arn = y\n  more\n# mine\nsso_session = z\n\
             output = json\n[profile q]\nrole_arn = y\n",
        );
        config.remove_overriding(&p());
        assert_eq!(
            text(&config),
            "[profile p]\nregion = x\n# mine\noutput = json\n[profile q]\nrole_arn = y\n"
        );
        assert_eq!(config.overriding(&p()), None);
    }
}
