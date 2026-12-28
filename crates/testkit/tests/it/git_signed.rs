//! The signed-commit fixtures (specs/008-commit-signer-verification/research.md R11).

use testkit::git::{Git, Signer};

#[test]
fn a_signer_is_the_same_for_the_same_seed() {
    let (one, again, two) = (Signer::new(1), Signer::new(1), Signer::new(2));
    assert_eq!(one.as_ref().unwrap().key(), again.unwrap().key());
    assert_ne!(one.unwrap().key(), two.unwrap().key());
    assert!(Signer::new(1).unwrap().sign("", b"x").is_err());
}

#[test]
fn a_security_key_signs_for_a_key_of_its_own() {
    let signer = Signer::new(1).unwrap();
    let (key, signature) = signer.sign_as_security_key("git", b"x").unwrap();
    assert_eq!(key.kind(), "sk-ssh-ed25519@openssh.com");
    assert!(signature.starts_with("-----BEGIN SSH SIGNATURE-----\n"));
    assert!(signer.sign_as_security_key("", b"x").is_err());
}

#[test]
fn commits_are_signed_without_changing_anything_else() {
    let scratch = tempfile::tempdir().unwrap();
    let git = Git::new(scratch.path()).unwrap();
    let source = scratch.path().join("source");
    git.init(&source, "main").unwrap();
    let ana = Signer::new(1).unwrap();
    let plain = git.commit(&source, "main", &[("a", b"a")], "one").unwrap();
    let payload = git.payload(&source, "main").unwrap();
    let signed = git.sign(&source, "main", &ana).unwrap();
    assert_ne!(plain, signed);
    assert_eq!(git.head(&source, "main"), Ok(signed.clone()));
    let text = String::from_utf8(git.payload(&source, "main").unwrap()).unwrap();
    let signature = ana.sign("git", &payload).unwrap();
    let header = format!("\ngpgsig {}", signature.trim_end().replace('\n', "\n "));
    assert_eq!(text.replacen(&header, "", 1).as_bytes(), payload);
    let next = git
        .commit_signed(&source, "main", &[("b", b"b")], "two", &ana)
        .unwrap();
    let parent = git.head(&source, &format!("{next}^")).unwrap();
    assert_eq!(parent, signed);
    let other = git
        .with_signature(&source, "main", "-----BEGIN PGP SIGNATURE-----")
        .unwrap();
    assert_ne!(other, next);
    assert!(git.sign(&source, "nowhere", &ana).is_err());
    let missing = scratch.path().join("missing");
    assert!(git.sign(&missing, "main", &ana).is_err());
    assert!(git.store(&missing, "blob", b"x").is_err());
    assert!(git.store(&source, "nothing", b"x").is_err());
    let stored = git.store(&source, "blob", b"x").unwrap();
    assert_eq!(
        git.run(&source, &["cat-file", "blob", &stored]).unwrap(),
        "x"
    );
}

#[test]
fn a_commit_signed_at_once_is_the_one_that_signing_it_later_makes() {
    let scratch = tempfile::tempdir().unwrap();
    let git = Git::new(scratch.path()).unwrap();
    let ana = Signer::new(1).unwrap();
    let (once, later) = (scratch.path().join("once"), scratch.path().join("later"));
    let changes: [(&str, &str, &[u8]); 9] = [
        ("main", "a/b.md", b"one"),
        ("main", "a/b.md", b"two"),
        // Git has its own order for a folder and what is named like it.
        ("main", "a.md", b"beside"),
        ("main", "a-b/c/d.md", b"deep"),
        ("main", "a/c/d.md", b"deep"),
        ("main", "a0", b"after"),
        ("staging", "c.md", b"three"),
        ("main", "d.md", b"four"),
        ("staging", "c.md", b"five"),
    ];
    for repository in [&once, &later] {
        git.init(repository, "main").unwrap();
    }
    for (branch, path, content) in changes {
        let files = [(path, content)];
        let made = git.commit_signed(&once, branch, &files, path, &ana);
        git.commit(&later, branch, &files, path).unwrap();
        assert_eq!(made, git.sign(&later, branch, &ana), "{path}");
        assert_eq!(made, git.head(&once, branch), "{path}");
        for repository in [&once, &later] {
            let left = git.run(repository, &["status", "--porcelain", "--branch"]);
            assert_eq!(left.unwrap(), "## main", "{path}");
        }
        // Also once Git keeps every branch in one file.
        git.run(&once, &["pack-refs", "--all"]).unwrap();
        assert_eq!(made, git.head(&once, branch), "{path}");
    }
}
