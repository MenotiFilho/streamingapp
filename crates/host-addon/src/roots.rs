//! The certificates Android's system trusts, read from where it keeps them:
//! one PEM file each. The platform's own verifier is Java's and would need the
//! app's context, which the Host has not.
//!
//! What the owner added or switched off in the device's settings is not read.

use std::path::Path;

use ureq::tls::{parse_pem, Certificate, PemItem};

/// The system's store: since Android 14 the one the system updates comes first.
#[cfg(target_os = "android")]
pub(crate) fn system_roots() -> Vec<Certificate<'static>> {
    roots_in(&[
        Path::new("/apex/com.android.conscrypt/cacerts"),
        Path::new("/system/etc/security/cacerts"),
    ])
}

/// The certificates of the first of `stores` that holds any. With none at all
/// every request fails on an unknown issuer, which the failure says.
fn roots_in(stores: &[&Path]) -> Vec<Certificate<'static>> {
    stores
        .iter()
        .map(|store| read_store(store))
        .find(|roots| !roots.is_empty())
        .unwrap_or_default()
}

fn read_store(store: &Path) -> Vec<Certificate<'static>> {
    let Ok(files) = std::fs::read_dir(store) else {
        return Vec::new();
    };
    files
        .filter_map(|file| std::fs::read(file.ok()?.path()).ok())
        .flat_map(|pem| {
            parse_pem(&pem)
                .filter_map(|item| match item {
                    Ok(PemItem::Certificate(certificate)) => Some(certificate),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A certificate's file as Android writes it: the block, then words about
    /// it. The bytes are not a certificate; nothing here judges them.
    fn file(body: &str) -> String {
        format!(
            "-----BEGIN CERTIFICATE-----\n{body}\n-----END CERTIFICATE-----\n\
             Certificate:\n    Data:\n        Version: 3 (0x2)\n"
        )
    }

    fn store(files: &[(&str, String)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a directory the test owns");
        for (name, contents) in files {
            std::fs::write(dir.path().join(name), contents).expect("a certificate file");
        }
        dir
    }

    fn ders(roots: &[Certificate<'static>]) -> Vec<Vec<u8>> {
        let mut ders: Vec<_> = roots.iter().map(|root| root.der().to_vec()).collect();
        ders.sort();
        ders
    }

    #[test]
    fn every_certificate_of_the_store_is_read_and_the_rest_passed_over() {
        let system = store(&[
            ("00000001.0", file("AQID")),
            ("00000002.0", file("BAUG")),
            ("notes", "nothing of the kind".to_owned()),
        ]);

        let roots = roots_in(&[system.path()]);

        assert_eq!(ders(&roots), vec![vec![1, 2, 3], vec![4, 5, 6]]);
    }

    #[test]
    fn the_first_store_that_holds_a_certificate_is_the_one_trusted() {
        let updated = store(&[("00000001.0", file("AQID"))]);
        let shipped = store(&[("00000002.0", file("BAUG"))]);
        let empty = store(&[]);
        let absent = empty.path().join("nowhere");

        assert_eq!(
            ders(&roots_in(&[updated.path(), shipped.path()])),
            vec![vec![1, 2, 3]]
        );
        assert_eq!(
            ders(&roots_in(&[&absent, empty.path(), shipped.path()])),
            vec![vec![4, 5, 6]]
        );
        assert!(roots_in(&[&absent]).is_empty());
    }
}
