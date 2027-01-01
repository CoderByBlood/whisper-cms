//! Who may read a key file: the rules alone, without a file (specs/088-one-key-file/research.md R5, R6).

/// Who besides its owner may read or change a key file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rights {
    /// Nobody who could not read it anyway.
    Private,
    /// Others may.
    Exposed,
    /// It belongs to another user, who may.
    Foreign,
    /// It cannot be told.
    Unknown,
}

/// The number of the user `root`.
const ROOT: u32 = 0;

/// The rights of a file of the user `owner` with this `mode`, for a program of `user`, on macOS and Linux. A
/// file of the user must be theirs alone. One of `root` may also be read by its group, as Kubernetes provides
/// secrets in no other way to a program that is not `root`.
///
/// ```
/// use adapter_secrets::{Rights, unix_rights};
///
/// assert_eq!(unix_rights(1000, 0o600, 1000), Rights::Private);
/// assert_eq!(unix_rights(1000, 0o640, 1000), Rights::Exposed);
/// assert_eq!(unix_rights(0, 0o440, 1000), Rights::Private);
/// assert_eq!(unix_rights(0, 0o444, 1000), Rights::Exposed);
/// assert_eq!(unix_rights(1001, 0o600, 1000), Rights::Foreign);
/// ```
#[must_use]
pub const fn unix_rights(owner: u32, mode: u32, user: u32) -> Rights {
    let refused = match owner {
        ROOT => 0o037,
        _ if owner == user => 0o077,
        _ => return Rights::Foreign,
    };
    if mode & refused == 0 {
        Rights::Private
    } else {
        Rights::Exposed
    }
}

/// Who can read every file on Windows anyway: the system, the administrators, and the built-in one of them; and
/// the names that stand for a file's owner. As numbers, and as the short names of Microsoft's text form.
const ALWAYS: [&str; 8] = [
    "SY",
    "S-1-5-18",
    "BA",
    "S-1-5-32-544",
    "LA",
    "OW",
    "S-1-3-4",
    "CO",
];

/// The rights that `list` gives, Microsoft's text form of a file's access control list, for a program of the user
/// with the number `user`, on Windows. Whoever else is allowed anything counts as a reader.
///
/// ```
/// use adapter_secrets::{Rights, windows_rights};
///
/// let user = "S-1-5-21-1-2-3-1001";
/// let mine = "D:PAI(A;;FA;;;S-1-5-21-1-2-3-1001)(A;;FA;;;SY)";
/// assert_eq!(windows_rights(mine, user), Rights::Private);
/// assert_eq!(windows_rights("D:AI(A;ID;0x1200a9;;;BU)", user), Rights::Exposed);
/// assert_eq!(windows_rights("no list", user), Rights::Unknown);
/// ```
#[must_use]
pub fn windows_rights(list: &str, user: &str) -> Rights {
    let Some(list) = list.trim().strip_prefix("D:") else {
        return Rights::Unknown;
    };
    if list.contains("NO_ACCESS_CONTROL") {
        return Rights::Exposed;
    }
    let entries = list.split_once('(').map_or("", |(_, entries)| entries);
    entries
        .strip_suffix(')')
        .map_or_else(Vec::new, |entries| entries.split(")(").collect())
        .into_iter()
        .map(|entry| entry_rights(entry, user))
        .chain((!entries.is_empty() && !entries.ends_with(')')).then_some(Rights::Unknown))
        .fold(Rights::Private, |all, one| match (all, one) {
            (Rights::Private, one) => one,
            (_, Rights::Exposed) => Rights::Exposed,
            (all, _) => all,
        })
}

/// What one entry of an access control list gives.
fn entry_rights(entry: &str, user: &str) -> Rights {
    let fields: Vec<&str> = entry.split(';').collect();
    match fields.as_slice() {
        // An entry that only things in a folder inherit says nothing of this file, and one that denies gives nothing.
        [_, flags, ..] if flags.contains("IO") => Rights::Private,
        ["D", ..] => Rights::Private,
        ["A", _, _, _, _, who] if *who == user || ALWAYS.contains(who) => Rights::Private,
        ["A", _, _, _, _, _] => Rights::Exposed,
        _ => Rights::Unknown,
    }
}
