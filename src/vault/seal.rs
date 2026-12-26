//! Protection des mots de passe par Windows : chiffrement lié au compte (DPAPI), Windows Hello et
//! hasard du système.

use std::ptr;

use windows::Security::Credentials::UI::{
    UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
};
use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
use windows::core::{HSTRING, factory};
use windows_future::{AsyncOperationCompletedHandler, AsyncStatus, IAsyncOperation};
use windows_sys::Win32::Foundation::{HWND, LocalFree};
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom, CRYPT_INTEGER_BLOB,
    CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

use super::{Secret, wipe};

/// Usage du chiffrement : un bloc protégé pour l'un ne s'ouvre pas pour l'autre.
const FILE: &str = "AERO passwords file";

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    }
}

/// Copie puis libère un bloc rendu par Windows, en l'effaçant.
fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if out.pbData.is_null() {
        return Vec::new();
    }
    // SAFETY: bloc alloué par DPAPI avec la taille annoncée, libéré une seule fois.
    unsafe {
        let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let copy = bytes.to_vec();
        wipe(bytes);
        LocalFree(out.pbData.cast());
        copy
    }
}

/// Chiffre pour ce compte Windows. `purpose` devra être redonné à l'identique.
fn protect(bytes: &[u8], purpose: &str) -> Option<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    let (input, purpose) = (blob(bytes), blob(purpose.as_bytes()));
    // SAFETY: blocs valides pendant l'appel ; le résultat est repris par `take`.
    let done = unsafe {
        CryptProtectData(
            &input,
            ptr::null(),
            &purpose,
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    };
    (done != 0).then(|| take(out))
}

fn unprotect(bytes: &[u8], purpose: &str) -> Option<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    let (input, purpose) = (blob(bytes), blob(purpose.as_bytes()));
    // SAFETY: comme `protect`.
    let done = unsafe {
        CryptUnprotectData(
            &input,
            ptr::null_mut(),
            &purpose,
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    };
    (done != 0).then(|| take(out))
}

/// Un mot de passe scellé ne s'ouvre que pour son site et son nom d'utilisateur.
fn purpose(site: &str, user: &str) -> String {
    format!("AERO password\n{site}\n{user}")
}

pub fn seal(site: &str, user: &str, password: &Secret) -> Option<Vec<u8>> {
    protect(password.text().as_bytes(), &purpose(site, user))
}

pub fn open(site: &str, user: &str, sealed: &[u8]) -> Option<Secret> {
    let bytes = unprotect(sealed, &purpose(site, user))?;
    match String::from_utf8(bytes) {
        Ok(text) => Some(Secret::from(text)),
        Err(error) => {
            wipe(&mut error.into_bytes());
            None
        }
    }
}

/// Le fichier entier est chiffré : ni les sites ni les noms ne s'y lisent.
pub fn seal_file(text: &str) -> Option<Vec<u8>> {
    protect(text.as_bytes(), FILE)
}

pub fn open_file(bytes: &[u8]) -> Option<String> {
    String::from_utf8(unprotect(bytes, FILE)?).ok()
}

/// Remplit de hasard. Faux si le système n'en donne pas : ne rien fabriquer alors.
pub fn random(bytes: &mut [u8]) -> bool {
    // SAFETY: tampon valide et de la taille annoncée.
    let status = unsafe {
        BCryptGenRandom(
            ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    status == 0
}

/// Faux si Windows Hello (visage, empreinte ou code) n'est pas configuré. Bloquant.
///
/// Dans le doute, vrai : la demande échouera, et rien ne sera montré.
pub fn hello_ready() -> bool {
    use UserConsentVerifierAvailability as Found;
    let check = || UserConsentVerifier::CheckAvailabilityAsync()?.get();
    !matches!(
        check(),
        Ok(Found::DeviceNotPresent | Found::NotConfiguredForUser | Found::DisabledByPolicy)
    )
}

/// Demande Windows Hello au-dessus de la fenêtre. `done` est appelée depuis un autre thread ; une
/// demande qui échoue vaut un refus.
pub fn verify(window: HWND, reason: &str, done: impl Fn(bool) + Send + 'static) {
    type Asked = IAsyncOperation<UserConsentVerificationResult>;
    let ask = || -> windows::core::Result<Asked> {
        let interop = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        let window = windows::Win32::Foundation::HWND(window);
        // SAFETY: fenêtre vivante de ce thread.
        unsafe { interop.RequestVerificationForWindowAsync(window, &HSTRING::from(reason)) }
    };
    match ask() {
        Ok(asked) => {
            let finished = AsyncOperationCompletedHandler::new(move |asked, status| {
                let asked: Option<&Asked> = Option::as_ref(&asked);
                let result = asked.filter(|_| status == AsyncStatus::Completed);
                let result = result.and_then(|asked| asked.GetResults().ok());
                done(result == Some(UserConsentVerificationResult::Verified));
                Ok(())
            });
            // Un échec ici laisse la demande sans réponse : rien n'est révélé.
            let _ = asked.SetCompleted(&finished);
        }
        Err(_) => done(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_password_only_opens_for_its_own_site_and_name() {
        let secret = Secret::from("é\"'\\ mot".to_string());
        let sealed = seal("https://a.fr", "moi", &secret).unwrap();
        assert!(!sealed.windows(3).any(|w| w == b"mot"));
        assert_eq!(open("https://a.fr", "moi", &sealed), Some(secret));
        assert_eq!(open("https://b.fr", "moi", &sealed), None);
        assert_eq!(open("https://a.fr", "toi", &sealed), None);
        assert_eq!(open_file(&sealed), None);
        let mut damaged = sealed.clone();
        *damaged.last_mut().unwrap() ^= 1;
        assert_eq!(open("https://a.fr", "moi", &damaged), None);
        let file = seal_file("texte").unwrap();
        assert_eq!(open_file(&file).as_deref(), Some("texte"));
        let (mut a, mut b) = ([0; 32], [0; 32]);
        assert!(random(&mut a) && random(&mut b) && a != b);
    }
}
