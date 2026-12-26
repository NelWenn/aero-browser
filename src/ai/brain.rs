//! Qui écrit les réponses : des modèles gratuits, par OpenRouter, avec le compte de la personne.
//!
//! Un clic ouvre openrouter.ai, la personne accepte, et une clé à son nom revient à AERO sans passer
//! par un serveur du projet (OAuth, PKCE). Rien n'est facturé : seuls des modèles gratuits (`:free`)
//! sont demandés.

use crate::json::{Json, quote};
use crate::navigation::{percent_encode, query_param};
use crate::pages::base64;

pub const NAME: &str = "OpenRouter";
/// Où se règlent les questions et la confidentialité du compte.
pub const PRIVACY: &str = "https://openrouter.ai/settings/privacy";
pub const CREDITS: &str = "https://openrouter.ai/settings/credits";
/// L'adresse de retour ne quitte pas l'ordinateur : AERO l'intercepte avant toute requête.
pub const BACK: &str = "http://127.0.0.1:47113/aero";
const ASK: &str = "/chat/completions";
const TRADE: &str = "/auth/keys";
const STATE: &str = "/key";

/// Un essai : ce qui choisit le modèle, au début du corps de la demande, le plus long silence accepté,
/// en secondes, et la pause d'avant, en millisecondes. OpenRouter ne passe au modèle suivant que si le
/// premier refuse, jamais s'il se tait : GLM s'est tu 91 secondes, le 26 décembre 2026.
pub struct Try {
    pub choice: &'static str,
    pub silence: i32,
    pub pause: u64,
}

/// Pour une question sans page : deux modèles qui écrivent en une seconde ou refusent aussitôt, puis
/// GLM, qui accepte presque toujours mais fait attendre. Chacun a son réglage : INTELLECT-4 réfléchit
/// toujours, le moins possible ici ; Gemma se tairait si on le lui demandait. Nemotron, aussi vif et
/// jamais plein, est réservé aux essais par les conditions de NVIDIA.
const QUICK: &[Try] = &[
    Try {
        choice: r#""models":["prime-intellect/intellect-4:free"],"reasoning":{"effort":"low","exclude":true}"#,
        silence: 8,
        pause: 0,
    },
    Try {
        choice: r#""models":["google/gemma-4-26b-a4b-it:free","google/gemma-4-31b-it:free"]"#,
        silence: 8,
        pause: 0,
    },
    GLM,
];
/// Avec une page, qui peut être privée : seulement un modèle dont l'hébergeur ne garde rien. Il n'y en
/// a qu'un de gratuit, et il réfléchit longtemps.
const DISCREET: &[Try] = &[GLM, Try { pause: 1800, ..GLM }];
const GLM: Try = Try {
    choice: r#""models":["z-ai/glm-5.3:free"],"provider":{"data_collection":"deny","zdr":true},"reasoning":{"effort":"low","exclude":true}"#,
    silence: 45,
    pause: 0,
};

/// Caractères de page et de sources par question.
pub const ROOM: usize = 40_000;

/// Les essais d'une question, dans l'ordre.
pub fn tries(page: bool) -> &'static [Try] {
    if page { DISCREET } else { QUICK }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Door {
    Ask,
    /// Échange le code d'accord contre une clé.
    Trade,
    /// Questions restantes.
    State,
}

/// `base` : celle du service, ou d'un serveur d'essai.
pub fn url(base: &str, door: Door) -> String {
    let path = match door {
        Door::Ask => ASK,
        Door::Trade => TRADE,
        Door::State => STATE,
    };
    format!("{base}{path}")
}

pub const BASE: &str = "https://openrouter.ai/api/v1";

/// Page où la personne donne son accord. `challenge` : empreinte du secret gardé par AERO.
pub fn consent(challenge: &str, state: &str) -> String {
    format!(
        "https://openrouter.ai/auth?callback_url={}&code_challenge={challenge}&code_challenge_method=S256&state={state}&key_label=AERO",
        percent_encode(BACK)
    )
}

/// Appuie sur le bouton Google de la page d'inscription, que la personne vient de choisir dans AERO.
/// Rien d'autre : ni conditions, ni accord. Un geste de sa part, même pendant le chargement, ou quinze
/// secondes, et AERO renonce.
pub const ENTER: &str = r#"(() => {
  if (window.aeroEnters || navigator.userActivation.hasBeenActive) return;
  window.aeroEnters = true;
  const stop = () => clearInterval(timer);
  const timer = setInterval(() => {
    if (!location.pathname.startsWith('/sign')) return;
    const google = document.querySelector('button[class*="cl-button__google"]');
    if (!google || google.disabled) return;
    stop();
    google.click();
  }, 100);
  setTimeout(stop, 15000);
  for (const gesture of ['pointerdown', 'keydown']) addEventListener(gesture, stop, true);
})()"#;

/// Texte de ces octets, sans caractère réservé dans une adresse (base64url, RFC 7636).
pub fn plain(bytes: &[u8]) -> String {
    let text = base64(bytes).replace('+', "-").replace('/', "_");
    text.trim_end_matches('=').into()
}

/// Code d'accord porté par l'adresse de retour, si elle répond bien à notre demande.
pub fn agreed(url: &str, state: &str) -> Option<String> {
    let query = url.strip_prefix(BACK)?.strip_prefix('?')?;
    // Le service ne rend pas toujours `state` ; faux, il est refusé.
    let ours = query_param(query, "state").is_none_or(|back| back == state);
    query_param(query, "code").filter(|code| ours && !code.is_empty())
}

pub fn trade(code: &str, verifier: &str) -> String {
    format!(
        r#"{{"code":{},"code_verifier":{},"code_challenge_method":"S256"}}"#,
        quote(code),
        quote(verifier)
    )
}

/// Clé rendue par l'échange. Elle ira dans un en-tête : rien d'autre que des caractères visibles.
pub fn key(body: &str) -> Option<String> {
    let reply = Json::parse(body)?;
    let key = reply.str("key")?;
    let clean = key.len() > 8 && key.len() < 512 && key.bytes().all(|b| b.is_ascii_graphic());
    clean.then(|| key.to_string())
}

/// Questions gratuites restantes aujourd'hui, et leur nombre par jour.
pub fn left(body: &str) -> Option<(u32, u32)> {
    let reply = Json::parse(body)?;
    let today = reply.get("data")?.get("free_model_daily_requests")?;
    let number = |name| today.get(name).and_then(Json::number);
    Some((number("remaining")?, number("limit")?))
}

/// Panne annoncée dans le flux. La clé est déjà acceptée : un refus y vient de l'hébergeur du
/// modèle, pas du compte.
pub fn broken(code: Option<u32>) -> super::talk::Trouble {
    match code {
        None | Some(401 | 402 | 404) => super::talk::Trouble::Busy,
        Some(code) => trouble(code, ""),
    }
}

/// Qui refuse, pour le journal : l'hébergeur du modèle, ou la limite du compte. Le corps de l'erreur
/// n'y entre pas, il peut citer la question.
pub fn refuser(body: &str) -> String {
    let reply = Json::parse(body);
    let error = reply.as_ref().and_then(|r| r.get("error"));
    let said = error.and_then(|e| e.str("message")).unwrap_or_default();
    let host = error.and_then(|e| e.get("metadata")?.str("provider_name"));
    match host {
        Some(host) => host
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(24)
            .collect(),
        None if said.contains("per-day") => "day".into(),
        None if said.contains("per-min") => "minute".into(),
        None if said.contains("policy") => "policy".into(),
        None => "unknown".into(),
    }
}

/// Ce qui empêche de répondre, d'après le code et le corps de l'erreur.
pub fn trouble(code: u32, body: &str) -> super::talk::Trouble {
    use super::talk::Trouble;
    let reply = Json::parse(body);
    let error = reply.as_ref().and_then(|r| r.get("error"));
    let said = error.and_then(|e| e.str("message")).unwrap_or_default();
    match code {
        401 => Trouble::Unlinked,
        402 => Trouble::Owing,
        // Aussi le code d'un modèle retiré du service.
        404 if said.is_empty()
            || ["policy", "guardrail", "privacy"]
                .iter()
                .any(|w| said.contains(w)) =>
        {
            Trouble::Blocked
        }
        429 if said.contains("per-day") => {
            let headers = error.and_then(|e| e.get("metadata")?.get("headers"));
            let reset = headers.and_then(|h| h.str("X-RateLimit-Reset")?.parse::<i64>().ok());
            Trouble::Spent(reset.unwrap_or_default() / 1000)
        }
        408 | 429 | 500.. => Trouble::Busy,
        _ => Trouble::Refused,
    }
}

#[cfg(test)]
mod tests {
    use super::super::talk::Trouble;
    use super::*;

    #[test]
    fn only_our_own_agreement_is_accepted() {
        let page = consent("abc", "s1");
        assert!(page.contains("callback_url=http%3A%2F%2F127.0.0.1%3A47113%2Faero&"));
        let back = |rest: &str| agreed(&format!("{BACK}{rest}"), "s1");
        assert_eq!(back("?code=xyz").as_deref(), Some("xyz"));
        assert_eq!(back("?code=xyz&state=s1").as_deref(), Some("xyz"));
        for wrong in [
            "",
            "?code=",
            "?code=xyz&state=s2",
            "x?code=xyz",
            "?error=denied",
        ] {
            assert_eq!(back(wrong), None, "{wrong}");
        }
        assert_eq!(agreed("https://pirate.fr/?code=xyz", "s1"), None);
        assert_eq!(
            key(r#"{"key":"sk-or-v1-0123","user_id":"u"}"#).as_deref(),
            Some("sk-or-v1-0123")
        );
        assert_eq!(key("{\"key\":\"sk-or\\r\\nHost: pirate\"}"), None);
        // Exemple de la norme (RFC 7636, annexe B).
        let digest = [
            19, 211, 30, 150, 26, 26, 216, 236, 47, 22, 177, 12, 76, 152, 46, 8, 118, 168, 120,
            173, 109, 241, 68, 86, 110, 225, 137, 74, 203, 112, 249, 195,
        ];
        assert_eq!(
            plain(&digest),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn an_error_says_what_to_do() {
        let day = r#"{"error":{"message":"Rate limit exceeded: free-models-per-day","code":429,"metadata":{"headers":{"X-RateLimit-Reset":"1798329600000"}}}}"#;
        assert_eq!(trouble(429, day), Trouble::Spent(1_798_329_600));
        assert_eq!(refuser(day), "day");
        let host = r#"{"error":{"message":"Provider returned error","code":429,"metadata":{"provider_name":"Google AI\nStudio"}}}"#;
        assert_eq!(refuser(host), "GoogleAIStudio");
        let minute = r#"{"error":{"message":"Rate limit exceeded: free-models-per-min"}}"#;
        assert_eq!(
            (refuser(minute), trouble(429, minute)),
            ("minute".into(), Trouble::Busy)
        );
        assert_eq!(refuser("<html>"), "unknown");
        assert_eq!(trouble(429, "{}"), Trouble::Busy);
        assert_eq!(trouble(503, "<html>"), Trouble::Busy);
        assert_eq!(trouble(401, ""), Trouble::Unlinked);
        assert_eq!(trouble(402, ""), Trouble::Owing);
        assert_eq!(broken(Some(401)), Trouble::Busy);
        assert_eq!(broken(Some(404)), Trouble::Busy);
        assert_eq!(trouble(404, ""), Trouble::Blocked);
        let gone = r#"{"error":{"message":"No endpoints found for a/b:free.","code":404}}"#;
        assert_eq!(trouble(404, gone), Trouble::Refused);
        // Une question refusée par la modération ne coûte pas le compte.
        assert_eq!(trouble(403, ""), Trouble::Refused);
        assert_eq!(trouble(400, ""), Trouble::Refused);
        let state =
            r#"{"data":{"free_model_daily_requests":{"used":12,"limit":50,"remaining":38}}}"#;
        assert_eq!(left(state), Some((38, 50)));
    }

    #[test]
    fn every_model_is_free() {
        for attempt in tries(true).iter().chain(tries(false)) {
            let choice = Json::parse(&format!("{{{}}}", attempt.choice)).expect("JSON valide");
            let models = choice.get("models").unwrap().list();
            assert!(models.iter().all(|m| m.text().unwrap().ends_with(":free")));
        }
        // La page ne va que chez un hébergeur qui ne garde rien.
        assert!(
            tries(true)
                .iter()
                .all(|t| t.choice.contains("\"zdr\":true"))
        );
    }
}
