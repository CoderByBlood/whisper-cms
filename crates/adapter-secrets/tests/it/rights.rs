//! Who may read a key file (specs/088-one-key-file/research.md R5, R6; FR-008, FR-009).

use adapter_secrets::{Rights, unix_rights, windows_rights};

const ME: u32 = 1000;
const OTHER: u32 = 1001;
const ROOT: u32 = 0;

#[test]
fn every_mode_of_a_key_file_is_judged() {
    for mode in 0..=0o777 {
        // As `st_mode` gives it, with the kind of the file.
        let of = |owner, user| unix_rights(owner, 0o100_000 | mode, user);
        let (group, others) = (mode >> 3 & 7, mode & 7);
        let alone = if group == 0 && others == 0 {
            Rights::Private
        } else {
            Rights::Exposed
        };
        let read_by_group = if [0, 4].contains(&group) && others == 0 {
            Rights::Private
        } else {
            Rights::Exposed
        };
        assert_eq!(of(ME, ME), alone, "{mode:o}");
        assert_eq!(of(ROOT, ME), read_by_group, "{mode:o}");
        assert_eq!(of(ROOT, ROOT), read_by_group, "{mode:o}");
        assert_eq!(of(OTHER, ME), Rights::Foreign, "{mode:o}");
        assert_eq!(of(ME, ROOT), Rights::Foreign, "{mode:o}");
    }
}

const USER: &str = "S-1-5-21-1111-2222-3333-1001";

#[test]
fn every_kind_of_windows_list_is_judged() {
    let mine = format!("(A;;FA;;;{USER})");
    let inherited = format!("(A;ID;FA;;;{USER})");
    for (list, expected) in [
        // Only what may read everything anyway.
        (format!("D:P{mine}"), Rights::Private),
        (
            format!("D:PAI{mine}(A;;FA;;;SY)(A;;FA;;;BA)\r\n"),
            Rights::Private,
        ),
        (format!("D:AI{inherited}(A;ID;FA;;;SY)"), Rights::Private),
        (
            "D:P(A;;FA;;;LA)(A;;FR;;;OW)(A;;FA;;;S-1-5-18)".to_owned(),
            Rights::Private,
        ),
        (
            "D:P(A;;FA;;;S-1-5-32-544)(A;OICIIO;GA;;;CO)".to_owned(),
            Rights::Private,
        ),
        // Nobody at all.
        ("D:".to_owned(), Rights::Private),
        ("D:P".to_owned(), Rights::Private),
        // What is denied, or only for what is in a folder, gives nothing.
        (format!("D:(D;;FA;;;WD){mine}"), Rights::Private),
        (format!("D:(A;OICIIO;FA;;;WD){mine}"), Rights::Private),
        // Others: everyone, users, another user, also when they may only write.
        (format!("D:{mine}(A;;FR;;;WD)"), Rights::Exposed),
        (
            format!("D:AI{inherited}(A;ID;0x1200a9;;;BU)"),
            Rights::Exposed,
        ),
        (
            "D:(A;;FR;;;S-1-5-21-1111-2222-3333-1002)".to_owned(),
            Rights::Exposed,
        ),
        (format!("D:{mine}(A;;FW;;;AU)"), Rights::Exposed),
        ("D:NO_ACCESS_CONTROL".to_owned(), Rights::Exposed),
        // What is not known, unless something else is known to be bad.
        (
            format!("D:{mine}(XA;;FR;;;WD;(@User.a==1))"),
            Rights::Unknown,
        ),
        (format!("D:{mine}(QQ;;;;;)"), Rights::Unknown),
        ("D:(A;;FA".to_owned(), Rights::Unknown),
        (format!("D:(QQ)(A;;FR;;;WD)(QQ){mine}"), Rights::Exposed),
        (String::new(), Rights::Unknown),
        ("C:\\keys\\a.key".to_owned(), Rights::Unknown),
    ] {
        assert_eq!(windows_rights(&list, USER), expected, "{list}");
    }
}

/// Real files, which this user alone can have made.
#[cfg(unix)]
mod unix {
    use std::fs::{self, File, Permissions};
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    use std::path::Path;

    use adapter_secrets::{FileKey, Privacy, write_new_key};
    use application::secrets::{KeySource, SecretsError};

    #[test]
    fn a_key_file_of_another_user_is_refused_with_both_numbers() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.key");
        let file = Privacy::default().create(&path).unwrap();
        let owner = file.metadata().unwrap().uid();
        let user = owner + 1;
        assert_eq!(Privacy::default().check(&file, &path), Ok(()));
        assert_eq!(
            Privacy::of_user(user).check(&file, &path),
            Err(SecretsError::KeyFileForeign { path, owner, user })
        );
    }

    /// As Kubernetes has them: `key` leads to `..data/key`, and `..data` to the folder of today.
    #[test]
    fn a_key_is_read_through_links_and_its_own_rights_count() {
        let folder = tempfile::tempdir().unwrap();
        let today = folder.path().join("..2027");
        fs::create_dir(&today).unwrap();
        let made = write_new_key(&today.join("key")).unwrap();
        symlink("..2027", folder.path().join("..data")).unwrap();
        symlink("..data/key", folder.path().join("key")).unwrap();
        let key = FileKey::new(&folder.path().join("key"), Path::new("elsewhere"));
        assert_eq!(key.key(None).unwrap().check(), made.check());
        let set = |mode| fs::set_permissions(today.join("key"), Permissions::from_mode(mode));
        for exposed in [0o640, 0o604, 0o620, 0o602, 0o644, 0o440] {
            set(exposed).unwrap();
            // Of `root`, its group may read it.
            let root = File::open(today.join("key"))
                .unwrap()
                .metadata()
                .unwrap()
                .uid()
                == 0;
            let allowed = root && [0o440, 0o640].contains(&exposed);
            let answer = key.key(None).map(drop);
            let refused = matches!(answer, Err(SecretsError::KeyFileExposed { .. }));
            assert_ne!(refused, allowed, "{exposed:o}");
        }
        set(0o400).unwrap();
        assert!(key.key(None).is_ok());
    }
}

/// The programs of Windows, with real files.
#[cfg(windows)]
mod windows {
    use std::path::Path;
    use std::process::Command;

    use adapter_secrets::{Privacy, Rights, StandardKeys};
    use application::secrets::KeySource;
    use domain::secrets::StoreId;

    #[test]
    fn a_new_file_is_its_owners_alone_and_one_that_others_read_is_found() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.key");
        let privacy = Privacy::default();
        drop(privacy.create(&path).unwrap());
        assert_eq!(privacy.rights(&path), Rights::Private);
        assert!(privacy.create(&path).is_err());
        // Everyone.
        let given = Command::new("icacls")
            .arg(&path)
            .args(["/grant", "*S-1-1-0:R"])
            .output();
        assert!(given.unwrap().status.success());
        assert_eq!(privacy.rights(&path), Rights::Exposed);
        // That is no reason to stop.
        let file = std::fs::File::open(&path).unwrap();
        assert_eq!(privacy.check(&file, &path), Ok(()));
    }

    #[test]
    fn without_the_programs_nothing_is_made_and_nothing_is_known() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.key");
        let without = Privacy::with_programs(Path::new(r"C:\absent"));
        assert!(without.create(&path).is_err());
        assert!(!path.exists());
        drop(Privacy::default().create(&path).unwrap());
        assert_eq!(without.rights(&path), Rights::Unknown);
        let file = std::fs::File::open(&path).unwrap();
        assert_eq!(without.check(&file, &path), Ok(()));
        let keys = StandardKeys::new(Some(folder.path().join("keys")), folder.path());
        let made = keys
            .with_privacy(without.clone())
            .create(StoreId::from_bytes([1; 16]));
        assert!(made.is_err());
        assert_eq!(
            Privacy::default().rights(&folder.path().join("absent")),
            Rights::Unknown
        );
    }
}
