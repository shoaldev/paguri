//! `window.json`: size and place of the window (004), and what it shows of the list. Nothing in it
//! is worth an error: whatever cannot be read means the defaults.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::list::Column;
use crate::{Error, Result, file};

const FILE: &str = "window.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    /// None until the window was open once.
    pub place: Option<Place>,
    /// Whether the sidebar is shown.
    pub sidebar: bool,
    /// The person knows that nothing shows the icon of the tray (008).
    #[serde(default)]
    pub told_no_tray: bool,
    /// Columns that the person turned off. Session is shown even if it is one of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<Column>,
    /// Whether the saved segments are unfolded.
    #[serde(default = "yes")]
    pub segments: bool,
}

fn yes() -> bool {
    true
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            place: None,
            sidebar: true,
            told_no_tray: false,
            hidden: Vec::new(),
            segments: true,
        }
    }
}

/// Of the window when it is neither maximized nor full screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub mode: Mode,
    /// What the system calls the display, if it says.
    pub display: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Windowed,
    Maximized,
    FullScreen,
}

impl Place {
    /// Whether the window can go back on a display with these bounds: it is not larger, and its
    /// center is on it.
    pub fn fits(&self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let center = (self.x + self.width / 2., self.y + self.height / 2.);
        self.width > 0.
            && self.height > 0.
            && self.width <= width
            && self.height <= height
            && (x..x + width).contains(&center.0)
            && (y..y + height).contains(&center.1)
    }
}

impl Layout {
    pub fn shows(&self, column: Column) -> bool {
        column == Column::Session || !self.hidden.contains(&column)
    }

    pub fn toggle(&mut self, column: Column) {
        if self.shows(column) {
            self.hidden.push(column);
        } else {
            self.hidden.retain(|c| *c != column);
        }
    }

    pub fn load(folder: &Path) -> Self {
        let content = file::read(&folder.join(FILE)).ok().flatten();
        let layout = content.and_then(|c| serde_json::from_slice(&c).ok());
        layout.unwrap_or_default()
    }

    pub fn save(&self, folder: &Path) -> Result<()> {
        let path = folder.join(FILE);
        let content =
            serde_json::to_vec_pretty(self).map_err(|e| Error::not_writable(&path, &e.into()))?;
        file::make_folder(folder)?;
        let before = file::read(&path)?;
        if before.as_deref() != Some(&content) {
            file::replace(&path, before.as_deref(), &content)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn place() -> Place {
        Place {
            x: 100.,
            y: 50.,
            width: 1080.,
            height: 720.,
            mode: Mode::Maximized,
            display: Some("a display".into()),
        }
    }

    #[test]
    fn is_kept_between_starts() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().join("new");
        assert_eq!(Layout::load(&folder), Layout::default());
        assert!(Layout::default().sidebar);
        for sidebar in [false, true] {
            let layout = Layout {
                place: Some(place()),
                sidebar,
                told_no_tray: sidebar,
                hidden: vec![Column::Role, Column::Region],
                segments: sidebar,
            };
            layout.save(&folder).unwrap();
            assert_eq!(Layout::load(&folder), layout);
        }
    }

    #[test]
    fn a_file_from_before_the_tray_is_read() {
        let folder = tempfile::tempdir().unwrap();
        let old = r#"{"place": null, "sidebar": false}"#;
        fs::write(folder.path().join(FILE), old).unwrap();
        let layout = Layout::load(folder.path());
        assert!(!layout.sidebar && !layout.told_no_tray);
        assert!(layout.hidden.is_empty() && layout.segments);
    }

    #[test]
    fn a_column_goes_and_comes_back_but_not_session() {
        let mut layout = Layout::default();
        layout.toggle(Column::Role);
        assert!(!layout.shows(Column::Role) && layout.shows(Column::Region));
        layout.toggle(Column::Role);
        assert!(layout.shows(Column::Role));
        layout.toggle(Column::Session);
        assert!(layout.shows(Column::Session));
    }

    #[test]
    fn a_broken_file_means_the_defaults_and_is_replaced() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE), "{\"sidebar\": 1").unwrap();
        assert_eq!(Layout::load(folder.path()), Layout::default());
        let hidden = Layout {
            sidebar: false,
            ..Layout::default()
        };
        hidden.save(folder.path()).unwrap();
        assert_eq!(Layout::load(folder.path()), hidden);
    }

    #[test]
    fn a_place_must_fit_the_display() {
        let fits = |change: fn(&mut Place)| {
            let mut place = place();
            change(&mut place);
            place.fits(0., 0., 1440., 900.)
        };
        assert!(fits(|_| {}));
        assert!(fits(|p| p.x = -200.), "partly outside");
        assert!(!fits(|p| p.x = 2000.), "on a display that is gone");
        assert!(!fits(|p| p.y = -700.));
        assert!(!fits(|p| p.width = 1600.));
        assert!(!fits(|p| p.height = 0.));
        assert!(!fits(|p| p.x = f32::NAN));
    }
}
