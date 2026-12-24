//! Which sessions a list shows, and in what order (004, data-model.md, Rows).

use crate::session::{Session, SessionId, SessionKind, State, role_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    All,
    Pinned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Session,
    Role,
    Provider,
    Profile,
    Region,
}

impl Column {
    pub const ALL: [Self; 5] = [
        Self::Session,
        Self::Role,
        Self::Provider,
        Self::Profile,
        Self::Region,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Session => "Session",
            Self::Role => "Role",
            Self::Provider => "Provider",
            Self::Profile => "Named Profile",
            Self::Region => "Region",
        }
    }

    /// What the column shows of a session.
    pub fn text(self, session: &Session) -> &str {
        match self {
            Self::Session => &session.alias,
            Self::Role => match &session.kind {
                SessionKind::SingleSignOn { role, .. } => role,
                SessionKind::Federated { role_arn, .. }
                | SessionKind::IamRoleChained { role_arn, .. } => role_name(role_arn),
                SessionKind::IamUser { .. } => "",
            },
            Self::Provider => match session.kind {
                SessionKind::SingleSignOn { .. } => "AWS Single Sign-On",
                SessionKind::Federated { .. } => "IAM Role Federated",
                SessionKind::IamRoleChained { .. } => "IAM Role Chained",
                SessionKind::IamUser { .. } => "IAM User",
            },
            Self::Profile => session.profile.as_str(),
            Self::Region => &session.region,
        }
    }
}

/// With the role: sessions of one account have the same alias.
pub fn full_name(session: &Session) -> String {
    match Column::Role.text(session) {
        "" => session.alias.clone(),
        role => format!("{} · {role}", session.alias),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sort {
    pub column: Column,
    pub descending: bool,
}

/// The sort after a click on the name of a column: ascending, descending, none.
pub fn next_sort(now: Option<Sort>, column: Column) -> Option<Sort> {
    let descending = match now {
        Some(sort) if sort.column == column && sort.descending => return None,
        Some(sort) => sort.column == column,
        None => false,
    };
    Some(Sort { column, descending })
}

/// The positions of the sessions to show. Active ones come first; without a sort the order is that
/// of the workspace.
pub fn rows(
    sessions: &[(Session, State)],
    section: Section,
    search: &str,
    sort: Option<Sort>,
) -> Vec<usize> {
    let search = search.to_lowercase();
    let words: Vec<_> = search.split_whitespace().collect();
    let shown = |session: &Session| {
        let searched = [
            Column::Session,
            Column::Role,
            Column::Profile,
            Column::Region,
        ];
        let texts = searched.map(|c| c.text(session).to_lowercase());
        (section == Section::All || session.pinned)
            && words.iter().all(|w| texts.iter().any(|t| t.contains(w)))
    };
    let mut rows: Vec<_> = (0..sessions.len())
        .filter(|&row| shown(&sessions[row].0))
        .collect();
    if let Some(sort) = sort {
        rows.sort_by_cached_key(|&row| sort.column.text(&sessions[row].0).to_lowercase());
        if sort.descending {
            rows.reverse();
        }
    }
    // Stable: the order from above stays within the two groups.
    rows.sort_by_key(|&row| sessions[row].1 != State::Active);
    rows
}

/// The two groups in the menu of the tray, as places in `sessions`: the active ones and those that
/// `stopped` for want of a login; then the other pinned ones (008, data-model.md).
pub fn menu(sessions: &[(Session, State)], stopped: &[SessionId]) -> [Vec<usize>; 2] {
    let all = 0..sessions.len();
    let is_active = |row: &usize| sessions[*row].1 == State::Active;
    let is_stopped = |row: &usize| stopped.contains(&sessions[*row].0.id());
    let mut first: Vec<_> = all.clone().filter(is_active).collect();
    first.extend(all.clone().filter(|row| !is_active(row) && is_stopped(row)));
    let pinned = all.filter(|row| sessions[*row].0.pinned && !first.contains(row));
    let second = pinned.collect();
    [first, second]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::integration::IntegrationId;
    use crate::profile::ProfileName;
    use crate::session::SessionId;

    fn session(id: u64, alias: &str, role: &str, profile: &str, region: &str) -> (Session, State) {
        let kind = if role.is_empty() {
            SessionKind::IamUser { mfa_device: None }
        } else {
            SessionKind::SingleSignOn {
                integration: IntegrationId(1),
                account_id: "111122223333".into(),
                role: role.into(),
            }
        };
        let session = Session {
            id: SessionId(id),
            alias: alias.into(),
            kind,
            profile: ProfileName::new(profile).unwrap(),
            region: region.into(),
            pinned: id == 3,
        };
        (session, State::Inactive)
    }

    fn sessions() -> Vec<(Session, State)> {
        vec![
            session(1, "Shop", "ReadOnly", "shop-prod", "eu-west-1"),
            session(2, "shop", "Admin", "default", "us-east-1"),
            session(3, "Ứng dụng", "Admin", "default", "eu-west-1"),
            session(4, "CI", "", "ci", "us-west-2"),
        ]
    }

    fn found(search: &str) -> Vec<usize> {
        rows(&sessions(), Section::All, search, None)
    }

    fn sorted(sessions: &[(Session, State)], column: Column, descending: bool) -> Vec<usize> {
        let sort = Some(Sort { column, descending });
        rows(sessions, Section::All, "", sort)
    }

    #[test]
    fn searches_alias_role_profile_and_region() {
        assert_eq!(found("ci"), [3]);
        assert_eq!(found("admin"), [1, 2]);
        assert_eq!(found("prod"), [0]);
        assert_eq!(found("eu-"), [0, 2]);
        assert!(found("single").is_empty(), "the provider is not searched");
        assert!(found("nothing").is_empty());
    }

    #[test]
    fn a_search_ignores_case_and_needs_every_word() {
        assert_eq!(found("SHOP"), [0, 1]);
        assert_eq!(found("ứng DỤNG"), [2]);
        assert_eq!(found(" admin  shop "), [1]);
        assert_eq!(found("  "), [0, 1, 2, 3]);
    }

    #[test]
    fn the_pinned_section_is_searched_too() {
        let pinned = |search| rows(&sessions(), Section::Pinned, search, None);
        assert_eq!(pinned(""), [2]);
        assert!(pinned("shop").is_empty());
    }

    #[test]
    fn sorts_by_a_column() {
        let sessions = sessions();
        // The two called Shop keep their order.
        assert_eq!(sorted(&sessions, Column::Session, false), [3, 0, 1, 2]);
        assert_eq!(sorted(&sessions, Column::Role, false), [3, 1, 2, 0]);
        assert_eq!(sorted(&sessions, Column::Region, true), [3, 1, 2, 0]);
        assert_eq!(sorted(&sessions, Column::Provider, true)[0], 3);
        assert_eq!(sorted(&sessions, Column::Profile, false)[0], 3);
    }

    #[test]
    fn a_session_shows_the_name_of_its_role() {
        let (mut session, _) = session(1, "Shop", "", "default", "eu-west-1");
        session.kind = SessionKind::Federated {
            address: crate::address::AddressId(2),
            role_arn: "arn:aws:iam::111122223333:role/team/Developer".into(),
            provider_arn: "arn:aws:iam::111122223333:saml-provider/Example".into(),
        };
        assert_eq!(Column::Role.text(&session), "Developer");
        assert_eq!(Column::Provider.text(&session), "IAM Role Federated");
        session.kind = SessionKind::IamRoleChained {
            assumer: crate::session::Assumer::Session(SessionId(2)),
            role_arn: "arn:aws:iam::111122223333:role/team/Audit".into(),
            role_session_name: None,
        };
        assert_eq!(Column::Role.text(&session), "Audit");
        assert_eq!(Column::Provider.text(&session), "IAM Role Chained");
    }

    #[test]
    fn active_ones_come_first_in_every_order() {
        let mut sessions = sessions();
        sessions[2].1 = State::Active;
        sessions[1].1 = State::Pending;
        assert_eq!(rows(&sessions, Section::All, "", None), [2, 0, 1, 3]);
        assert_eq!(sorted(&sessions, Column::Session, false), [2, 3, 0, 1]);
        assert_eq!(sorted(&sessions, Column::Session, true)[0], 2);
    }

    #[test]
    fn the_menu_has_each_session_once() {
        let mut sessions = sessions();
        sessions[0].0.pinned = true;
        let none: [usize; 0] = [];
        assert_eq!(menu(&sessions, &[]), [vec![], vec![0, 2]]);
        // The third is pinned and starts.
        sessions[2].1 = State::Pending;
        sessions[3].1 = State::Active;
        assert_eq!(menu(&sessions, &[]), [vec![3], vec![0, 2]]);
        let stopped = [SessionId(1), SessionId(2)];
        assert_eq!(menu(&sessions, &stopped), [vec![3, 0, 1], vec![2]]);
        sessions[2].1 = State::Active;
        sessions[0].1 = State::Active;
        let [first, second] = menu(&sessions, &stopped);
        assert_eq!((first, &second[..]), (vec![0, 2, 3, 1], &none[..]));
    }

    #[test]
    fn a_click_sorts_up_then_down_then_not() {
        let first = next_sort(None, Column::Role);
        let up = Sort {
            column: Column::Role,
            descending: false,
        };
        let down = Sort {
            descending: true,
            ..up
        };
        assert_eq!(first, Some(up));
        assert_eq!(next_sort(first, Column::Role), Some(down));
        assert_eq!(next_sort(Some(down), Column::Role), None);
        let other = next_sort(Some(down), Column::Region).unwrap();
        assert_eq!((other.column, other.descending), (Column::Region, false));
    }
}
