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

/// With one of these beside our `credential_process`, some tools do not ask Paguri (009, research R1).
const NOT_ASKING: [&str; 2] = ["credential_process", "login_session"];

/// Why a file is not written. Holds no text of the file.
#[derive(Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub what: &'static str,
}

/// The lines of a credentials or config file. No `Debug`: they hold keys.
#[derive(Clone)]
pub struct Document {
    lines: Vec<Line>,
}

#[derive(Clone)]
struct Line {
    /// With its ending.
    bytes: Vec<u8>,
    kind: Kind,
}

#[derive(Clone)]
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
            added_newline = self.end_last_line();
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
                self.lines[*i].is_setting(|n| n == name)
                    && known.contains(&self.lines[*i].hash())
                    && !self.goes_on(*i)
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

    /// Takes out our lines, from the credentials file or the config file. The header stays if somebody
    /// else's line is left under it.
    ///
    /// The line break that `put` added goes when nothing follows. If a section does, its name is
    /// given back: should that be ours too, the line break is now for its entry to take along. So is
    /// the name of the section that is last now: our lines in it may be what lost the line break.
    pub fn remove(
        &mut self,
        profile: &ProfileName,
        known: &[String],
        added_newline: bool,
        config: bool,
    ) -> Option<String> {
        let mut ours = vec![false; self.lines.len()];
        let named = |header: &str| profile_of(header, config) == Some(profile.as_str());
        for span in self.sections(named) {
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
            Some(Kind::Header(name)) if added_newline => {
                profile_of(name, config).map(str::to_owned)
            }
            _ => None,
        };
        let was_last = after == Some(self.lines.len());
        self.take_out(&ours);
        if added_newline
            && was_last
            && let Some(last) = self.lines.last_mut()
        {
            last.bytes.truncate(last.text().len());
            let name = self.lines.iter().rev().find_map(|l| match &l.kind {
                Kind::Header(name) => Some(name),
                _ => None,
            });
            return name.and_then(|n| profile_of(n, config).map(str::to_owned));
        }
        heir
    }

    /// Credentials file: takes out all that is there under the name of the profile.
    pub fn remove_foreign(&mut self, profile: &ProfileName) {
        for span in self.sections(|name| name == profile.as_str()).iter().rev() {
            self.lines.drain(span.clone());
        }
    }

    /// Config file: a hash of the settings that make AWS tools pass over the credentials file.
    pub fn overriding(&self, profile: &ProfileName) -> Option<String> {
        self.hash_of(&self.overriding_lines(profile))
    }

    pub fn remove_overriding(&mut self, profile: &ProfileName) {
        let found = self.overriding_lines(profile);
        self.take_out(&found);
    }

    fn overriding_lines(&self, profile: &ProfileName) -> Vec<bool> {
        self.settings(profile, |i| self.lines[i].is_setting(overrides))
    }

    /// Config file: a hash of the settings that keep AWS tools from asking Paguri, or from using this
    /// region, and are not known to be ours.
    pub fn in_the_way(
        &self,
        profile: &ProfileName,
        region: &str,
        known: &[String],
    ) -> Option<String> {
        self.hash_of(&self.lines_in_the_way(profile, region, known))
    }

    pub fn remove_in_the_way(&mut self, profile: &ProfileName, region: &str, known: &[String]) {
        let found = self.lines_in_the_way(profile, region, known);
        self.take_out(&found);
    }

    fn lines_in_the_way(&self, profile: &ProfileName, region: &str, known: &[String]) -> Vec<bool> {
        let blocks = |name: &str| {
            overrides(name) || NOT_ASKING.contains(&name) || KEY_SETTINGS.contains(&name)
        };
        self.settings(profile, |i| {
            let line = &self.lines[i];
            // An indented line below it is a part of its value.
            let whole = !self.goes_on(i);
            if whole && known.contains(&line.hash()) {
                return false;
            }
            let other_region = !(whole && line.value() == region);
            line.is_setting(blocks) || line.is_setting(|n| n == "region") && other_region
        })
    }

    /// Config file: writes the lines that make AWS tools ask Paguri, below each header of the profile,
    /// or a section at the end. Those that are known to be ours go. The caller has taken out what is in
    /// the way.
    pub fn put_command(
        &mut self,
        profile: &ProfileName,
        command: &str,
        region: &str,
        known: &[String],
    ) -> Written {
        let ending = self.ending();
        let ours = self.settings(profile, |i| known.contains(&self.lines[i].hash()));
        self.take_out(&ours);
        let named = |header: &str| config_profile(header) == Some(profile.as_str());
        let mut sections = self.sections(named);
        let mut hashes = Vec::new();
        // Of ours, or theirs that ours were in.
        let replaced = !sections.is_empty() && !known.is_empty();
        // Something comes after the last line: a new section, or our lines below a header.
        let last = self.lines.len().saturating_sub(1);
        let mut added_newline = false;
        if sections.is_empty() || sections.iter().any(|s| s.start == last) {
            added_newline = self.end_last_line();
        }
        if sections.is_empty() {
            let header = if profile.is_default() {
                profile.to_string()
            } else {
                format!("profile {profile}")
            };
            let line = Line::new(Kind::Header(header.clone()), &format!("[{header}]"), ending);
            hashes.push(line.hash());
            sections.push(self.lines.len()..self.lines.len() + 1);
            self.lines.push(line);
        }
        // Their region stays theirs; the same line twice could not be told apart later.
        let has_region = self
            .settings(profile, |i| self.lines[i].is_setting(|n| n == "region"))
            .contains(&true);
        for span in sections.into_iter().rev() {
            let header = &self.lines[span.start];
            if known.contains(&header.hash()) {
                hashes.push(header.hash());
            }
            let first = self.lines[span.clone()]
                .iter()
                .find(|l| matches!(l.kind, Kind::Setting(_)));
            // Deeper than ours, their settings would become a part of our value.
            let indent = first.map_or("", Line::indent).to_owned();
            let setting = |name: &str, value: &str| {
                let text = format!("{indent}{name} = {value}");
                Line::new(Kind::Setting(name.into()), &text, ending)
            };
            let mut lines = vec![setting("credential_process", command)];
            if !has_region {
                lines.push(setting("region", region));
            }
            hashes.extend(lines.iter().map(Line::hash));
            let below = span.start + 1;
            self.lines.splice(below..below, lines);
        }
        Written {
            lines: hashes,
            added_newline,
            replaced,
        }
    }

    /// True if the last line had no line break and got one.
    fn end_last_line(&mut self) -> bool {
        let ending = self.ending();
        match self.lines.last_mut() {
            Some(last) if !last.bytes.ends_with(b"\n") => {
                last.bytes.extend_from_slice(ending.as_bytes());
                true
            }
            _ => false,
        }
    }

    fn goes_on(&self, i: usize) -> bool {
        let next = self.lines.get(i + 1).map(|l| &l.kind);
        matches!(next, Some(Kind::Continued))
    }

    fn hash_of(&self, found: &[bool]) -> Option<String> {
        let lines = (0..found.len()).filter(|i| found[*i]);
        found.contains(&true).then(|| self.hash(lines))
    }

    /// Config file: the wanted settings of a profile, by their line, with their indented lines.
    fn settings(&self, profile: &ProfileName, wanted: impl Fn(usize) -> bool) -> Vec<bool> {
        let mut found = vec![false; self.lines.len()];
        for span in self.sections(|name| config_profile(name) == Some(profile.as_str())) {
            let mut inside = false;
            for i in span {
                match &self.lines[i].kind {
                    Kind::Setting(_) => inside = wanted(i),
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

    /// White space before the text.
    fn indent(&self) -> &str {
        let text = std::str::from_utf8(&self.bytes).unwrap_or_default();
        &text[..text.len() - text.trim_start().len()]
    }

    /// Of a setting.
    fn value(&self) -> &str {
        let text = std::str::from_utf8(&self.bytes).unwrap_or_default();
        text.split_once(['=', ':']).map_or("", |(_, v)| v.trim())
    }

    fn is_setting(&self, wanted: impl Fn(&str) -> bool) -> bool {
        matches!(&self.kind, Kind::Setting(name) if wanted(name))
    }
}

/// Settings that AWS tools prefer to the credentials file and to a `credential_process`.
fn overrides(name: &str) -> bool {
    name == "role_arn" || name == "web_identity_token_file" || name.starts_with("sso_")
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

/// The profile of a section of either file.
fn profile_of(header: &str, config: bool) -> Option<&str> {
    if config {
        config_profile(header)
    } else {
        Some(header)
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
        document.remove(&p(), &written.lines, written.added_newline, false);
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
        document.remove(&p(), &written.lines, written.added_newline, false);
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
        document.remove(&p(), &known, false, false);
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
            document.remove(&p(), &written.lines, false, false);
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

    const ASKS: &str = "credential_process = /x/paguri session generate 1\nregion = eu-west-1\n";

    fn command(document: &mut Document, profile: &ProfileName, known: &[String]) -> Written {
        document.put_command(profile, "/x/paguri session generate 1", "eu-west-1", known)
    }

    /// Puts the lines into a config file and takes them out again.
    fn asks_and_comes_back(profile: &ProfileName, before: &str, after: &str) {
        let mut document = parse(before);
        assert_eq!(
            document.in_the_way(profile, "eu-west-1", &[]),
            None,
            "{before}"
        );
        let written = command(&mut document, profile, &[]);
        assert_eq!(text(&document), after);
        let mut document = parse(after);
        let known = &written.lines;
        assert_eq!(document.in_the_way(profile, "eu-west-1", known), None);
        // The same again, as by another session.
        let again = command(&mut document, profile, known);
        assert_eq!(text(&document), after);
        document.remove(profile, &again.lines, written.added_newline, true);
        assert_eq!(text(&document), before);
    }

    #[test]
    fn the_config_file_gets_a_section_at_the_end() {
        for (before, between) in [("", ""), ("[q]\na = b\n", ""), ("[q]\na = b", "\n")] {
            let after = format!("{before}{between}[profile p]\n{ASKS}");
            asks_and_comes_back(&p(), before, &after);
            let after = format!("{before}{between}[default]\n{ASKS}");
            asks_and_comes_back(&ProfileName::default(), before, &after);
        }
        let windows = format!("[q]\n[profile p]\n{ASKS}").replace('\n', "\r\n");
        asks_and_comes_back(&p(), "[q]\r\n", &windows);
    }

    #[test]
    fn a_section_of_the_config_file_keeps_what_it_has() {
        for (before, after) in [
            ("[profile p]", format!("[profile p]\n{ASKS}")),
            ("[profile \"p\"]\n", format!("[profile \"p\"]\n{ASKS}")),
            (
                "[profile p] # note\n# mine\noutput = json\n\n[q]\n",
                format!("[profile p] # note\n{ASKS}# mine\noutput = json\n\n[q]\n"),
            ),
            (
                "[profile p]\ns3 =\n  a = b\n",
                format!("[profile p]\n{ASKS}s3 =\n  a = b\n"),
            ),
            // Not a part of our value.
            (
                "[profile p]\n  output = json\n",
                format!(
                    "[profile p]\n  {}\n  output = json\n",
                    ASKS.trim_end().replace('\n', "\n  ")
                ),
            ),
        ] {
            asks_and_comes_back(&p(), before, &after);
        }
    }

    #[test]
    fn a_region_that_is_the_same_is_theirs() {
        for region in ["region = eu-west-1", "Region=eu-west-1 "] {
            asks_and_comes_back(
                &p(),
                &format!("[profile p]\n{region}\n"),
                &format!(
                    "[profile p]\ncredential_process = /x/paguri session generate 1\n{region}\n"
                ),
            );
        }
    }

    #[test]
    fn both_names_of_default_ask() {
        let default = ProfileName::default();
        for headers in [
            ["default", "profile default"],
            ["profile default", "default"],
        ] {
            let [first, second] = headers;
            asks_and_comes_back(
                &default,
                &format!("[{first}]\noutput = json\n[{second}]"),
                &format!("[{first}]\n{ASKS}output = json\n[{second}]\n{ASKS}"),
            );
        }
    }

    #[test]
    fn finds_and_takes_out_what_keeps_tools_from_asking() {
        for line in [
            "role_arn = x",
            "sso_start_url = x",
            "credential_process = other",
            "aws_access_key_id = AKIA",
            "aws_secret_access_key = x",
            "aws_session_token = x",
            "LOGIN_SESSION = x",
            "region = us-east-1",
            "region = eu-west-1\n  more",
        ] {
            let mut config = parse(&format!("[profile p]\noutput = json\n{line}\n# mine\n"));
            assert!(config.in_the_way(&p(), "eu-west-1", &[]).is_some());
            config.remove_in_the_way(&p(), "eu-west-1", &[]);
            assert_eq!(
                text(&config),
                "[profile p]\noutput = json\n# mine\n",
                "{line}"
            );
        }
        for config in [
            "[profile p]\nsource_profile = q\nmfa_serial = x\noutput = json\n",
            "[profile q]\nrole_arn = x\n[p]\nregion = x\n",
        ] {
            let found = parse(config).in_the_way(&p(), "eu-west-1", &[]);
            assert_eq!(found, None, "{config}");
        }
    }

    #[test]
    fn our_lines_that_somebody_changed_are_in_the_way() {
        let mut document = parse("");
        let known = command(&mut document, &p(), &[]).lines;
        let whole = text(&document);
        for (changed, left) in [
            (
                whole.replace("/x/", "/y/"),
                "[profile p]\ncredential_process = /y/paguri session generate 1\n",
            ),
            (whole.replace("eu-west-1", "x"), "[profile p]\nregion = x\n"),
            (whole.replace(" 1\n", " 1\n  more\n"), ""),
        ] {
            let mut document = parse(&changed);
            let found = document.in_the_way(&p(), "eu-west-1", &known);
            assert!(found.is_some(), "{changed}");
            document.remove(&p(), &known, false, true);
            assert_eq!(text(&document), left);
        }
        // Another region of the session is no change by somebody.
        assert_eq!(parse(&whole).in_the_way(&p(), "us-east-1", &known), None);
        let mut document = parse(&whole);
        document.put_command(&p(), "/x/paguri session generate 2", "us-east-1", &known);
        assert_eq!(
            text(&document),
            whole
                .replace("eu-west-1", "us-east-1")
                .replace("generate 1", "generate 2")
        );
    }

    #[test]
    fn a_foreign_entry_goes_as_a_whole() {
        let mut document = parse("[a]\n[p]\n# x\nk = v\n\n# after\n[b]\n[p]\nk = w\n");
        document.remove_foreign(&p());
        assert_eq!(text(&document), "[a]\n\n# after\n[b]\n");
    }
}
