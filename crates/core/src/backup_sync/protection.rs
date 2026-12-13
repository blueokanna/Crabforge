//! Local protection for the saved destination and its two credentials. The
//! remote backup always uses the portable, passphrase-based backup format.
use super::*;

#[cfg(windows)]
pub(super) fn transform(
    _root: &Path,
    section: Section,
    data: &[u8],
    seal: bool,
) -> Result<Zeroizing<Vec<u8>>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };
    use zeroize::Zeroize;
    let blob = |bytes: &[u8]| CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let input = blob(data);
    let entropy = blob(section.file().as_bytes());
    let mut output = CRYPT_INTEGER_BLOB::default();
    // The inputs are borrowed, bounded buffers. DPAPI allocates the output
    // with LocalAlloc and scopes it to this user (no machine-wide flag).
    unsafe {
        let ok = if seal {
            CryptProtectData(
                &input,
                null(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        ensure!(
            ok != 0 && !output.pbData.is_null(),
            "could not open the local sync credentials with Windows DPAPI"
        );
        let buffer = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let result = Zeroizing::new(buffer.to_vec());
        buffer.zeroize();
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

#[cfg(any(not(windows), test))]
fn local_key(root: &Path, section: Section, data: &[u8], seal: bool) -> Result<Zeroizing<Vec<u8>>> {
    use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
    let path = "backup-sync.key";
    let key = Zeroizing::new(if seal {
        config::private_file(root, path, || {
            let mut key = vec![0; 32];
            getrandom::fill(&mut key).map_err(anyhow::Error::msg)?;
            Ok(key)
        })?
    } else {
        config::read_limited(&root.join(path), 32)?
    });
    let key = LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, &key)
            .map_err(|_| anyhow::anyhow!("invalid local sync key"))?,
    );
    let aad = Aad::from(section.file().as_bytes());
    if seal {
        let mut nonce = [0; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(anyhow::Error::msg)?;
        let mut output = Zeroizing::new(data.to_vec());
        key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), aad, &mut *output)
            .map_err(|_| anyhow::anyhow!("could not protect local sync credentials"))?;
        output.extend(nonce);
        Ok(output)
    } else {
        let (body, nonce) = data
            .split_last_chunk::<NONCE_LEN>()
            .context("invalid saved sync credentials")?;
        let mut output = Zeroizing::new(body.to_vec());
        let len = key
            .open_in_place(Nonce::assume_unique_for_key(*nonce), aad, &mut output)
            .map_err(|_| anyhow::anyhow!("invalid saved sync credentials"))?
            .len();
        output.truncate(len);
        Ok(output)
    }
}

#[cfg(not(windows))]
pub(super) fn transform(
    root: &Path,
    section: Section,
    data: &[u8],
    seal: bool,
) -> Result<Zeroizing<Vec<u8>>> {
    local_key(root, section, data, seal)
}

#[cfg(test)]
#[test]
fn protected_plans_are_bound_to_their_section_and_detect_tampering() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for protect in [local_key, transform] {
        let mut sealed = protect(
            dir.path(),
            Section::Memory,
            b"fixture private credential",
            true,
        )?;
        assert_eq!(
            &**protect(dir.path(), Section::Memory, &sealed, false)?,
            b"fixture private credential"
        );
        assert!(protect(dir.path(), Section::Groups, &sealed, false).is_err());
        sealed[0] ^= 1;
        assert!(protect(dir.path(), Section::Memory, &sealed, false).is_err());
    }
    Ok(())
}
