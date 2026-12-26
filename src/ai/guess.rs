//! Prédictions de recherche : ce que propose le moteur choisi pendant la frappe.
//!
//! Le texte tapé part au moteur, et à lui seul, sans cookie. Ce qui ressemble à une adresse, à un
//! secret ou à une donnée personnelle ne part jamais (`may_send`).

use crate::json::Json;
use crate::navigation::{Engine, is_address, percent_encode};

/// Google refuse au-delà, et personne ne se fait compléter une si longue phrase.
const LONGEST: usize = 100;
const MOST: usize = 8;

/// Adresse des prédictions d'un moteur. Celles de Startpage sont vides : il n'en a pas.
pub fn url(engine: Engine, text: &str, french: bool) -> Option<String> {
    let (language, region) = if french {
        ("fr", "fr-FR")
    } else {
        ("en", "en-GB")
    };
    let start = match engine {
        Engine::Google => format!(
            "https://www.google.com/complete/search?client=chrome&hl={language}&ie=utf-8&oe=utf-8&q="
        ),
        Engine::DuckDuckGo => {
            let region = if french { "fr-fr" } else { "uk-en" };
            format!("https://duckduckgo.com/ac/?type=list&kl={region}&q=")
        }
        Engine::Bing => {
            format!("https://www.bing.com/osjson.aspx?language={region}&mkt={region}&query=")
        }
        Engine::Brave => format!("https://search.brave.com/api/suggest?lang={language}&q="),
        Engine::Ecosia => format!("https://ac.ecosia.org/?type=list&mkt={region}&q="),
        Engine::Qwant => {
            let region = region.replace('-', "_");
            format!("https://api.qwant.com/v3/suggest?client=opensearch&locale={region}&q=")
        }
        Engine::Yahoo => {
            let country = if french { "fr" } else { "uk" };
            format!("https://{country}.search.yahoo.com/sugg/chrome?output=fxjson&command=")
        }
        Engine::Perplexity => "https://suggest.perplexity.ai/suggest?q=".into(),
        Engine::Startpage => return None,
    };
    Some(start + &percent_encode(text))
}

/// Vrai si ce texte peut quitter l'ordinateur pendant qu'on le tape. Le début d'un numéro ou d'un mot
/// de passe est déjà de trop : au moindre doute, rien ne part, et seules les prédictions manquent.
pub fn may_send(text: &str) -> bool {
    let text = text.trim();
    let digits = |part: &str| part.chars().filter(char::is_ascii_digit).count();
    // Téléphone, carte, compte, numéro de sécurité sociale : une suite de chiffres, même aérée. « rtx
    // 5090 ou 4090 » en a deux ; « 75011 » est un code postal.
    let alone = !text.contains(char::is_alphabetic);
    let number = |run: &str| {
        let short = alone || run.trim_start().starts_with(['0', '+']);
        digits(run) > if short { 5 } else { 7 }
    };
    let spaced = |c: char| c.is_ascii_digit() || " .-/()+".contains(c);
    // Une clé ou un mot de passe : très long, ou qui mélange lettres, chiffres et signes. « Soleil2024 »
    // en a la forme, et « Windows11 » aussi : il se passe de prédictions.
    let secret = |word: &str| {
        let (length, digits) = (word.chars().count(), digits(word));
        let mixed = digits > 0 && word.contains(char::is_alphabetic);
        let signs = word.contains(|c| "!#$%^&*=_~|<>{}[]".contains(c));
        let cases = word.contains(char::is_lowercase) && word.contains(char::is_uppercase);
        // « Saint-Quentin-en-Yvelines » n'est pas une clé.
        let longest = if word.contains('-') { 25 } else { 20 };
        let odd = signs || cases && digits > 1;
        length > longest || mixed && (length > 11 && digits > 2 || length > 7 && odd)
    };
    // « nom:motdepasse », mais ni « 16:9 » ni « std::vec ».
    let pair = |word: &str| {
        word.split_once(':').is_some_and(|(name, rest)| {
            name.contains(char::is_alphabetic) && !rest.is_empty() && !rest.starts_with(':')
        })
    };
    // Un lien collé dans une phrase dit quelle page est lue.
    let link = |word: &str| word.contains('/') && is_address(word);
    (2..=LONGEST).contains(&text.chars().count())
        // « nas.local: » attend son port.
        && !is_address(text.trim_end_matches(':'))
        && !text.contains("://")
        && !text.contains(['@', '\\'])
        && !text.split(|c| !spaced(c)).any(number)
        && !text
            .split_whitespace()
            .any(|word| secret(word) || pair(word) || link(word))
}

/// Sans majuscule ni accent : « Écran » et « ecran » sont la même recherche.
fn plain(text: &str) -> String {
    let bare = |c| match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        '’' => '\'',
        c => c,
    };
    text.chars()
        .flat_map(char::to_lowercase)
        .map(bare)
        .collect()
}

/// Octets de `text` qui redisent la saisie ; aucun s'il ne commence pas par elle.
pub fn echo(text: &str, typed: &str) -> usize {
    let typed = plain(typed.trim());
    let mut ends = text.char_indices().map(|(at, c)| at + c.len_utf8());
    ends.find(|&end| plain(&text[..end]) == typed).unwrap_or(0)
}

/// Prédictions d'une réponse `["saisie", ["une", "deux", …], …]`, la même pour tous les moteurs.
pub fn read(body: &str, typed: &str) -> Vec<String> {
    let reply = Json::parse(body.trim());
    let list = reply.as_ref().and_then(|r| r.list().get(1));
    // La saisie elle-même est déjà la première ligne.
    let mut known = vec![plain(typed.trim())];
    let mut out: Vec<String> = Vec::new();
    for text in list
        .map_or(&[][..], Json::list)
        .iter()
        .filter_map(Json::text)
    {
        let (text, same) = (text.trim(), plain(text.trim()));
        let fits = !text.is_empty() && text.chars().count() <= 2 * LONGEST;
        // Google propose aussi des adresses : AERO a les siennes, et sait où elles mènent. Il répond aux
        // calculs par « = 36 », qui ne se cherche pas.
        let search = !is_address(text) && !text.starts_with('=');
        if fits && search && !known.contains(&same) && !text.contains(char::is_control) {
            known.push(same);
            out.push(text.to_string());
        }
        if out.len() == MOST {
            break;
        }
    }
    out
}

/// Réponses reçues depuis que la barre est ouverte, la plus récente à la fin. Rien n'est écrit, et tout
/// s'oublie avec elle.
#[derive(Default)]
pub struct Memory(Vec<(String, Vec<String>)>);

/// Revenir en arrière est immédiat sur autant de saisies.
const KEPT: usize = 24;

impl Memory {
    pub fn has(&self, typed: &str) -> bool {
        self.0.iter().any(|(known, _)| known == typed.trim())
    }

    pub fn keep(&mut self, typed: &str, list: Vec<String>) {
        self.0.retain(|(known, _)| known != typed.trim());
        if self.0.len() == KEPT {
            self.0.remove(0);
        }
        self.0.push((typed.trim().into(), list));
    }

    /// Ce qu'il faut proposer : la réponse à cette saisie ou, en l'attendant, ce qui la prolonge encore
    /// dans la précédente. Rien ne clignote.
    pub fn show(&mut self, typed: &str) -> Vec<String> {
        let typed = typed.trim();
        if let Some(at) = self.0.iter().position(|(known, _)| known == typed) {
            let reply = self.0.remove(at);
            self.0.push(reply);
        }
        let Some((known, list)) = self.0.last() else {
            return Vec::new();
        };
        let goes_on = |text: &str| (1..text.len()).contains(&echo(text, typed));
        let fits = |text: &&String| known == typed || goes_on(text);
        list.iter().filter(fits).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_text_stays_on_the_computer() {
        for text in [
            "ecran 27",
            "météo paris demain",
            "iphone 17 pro",
            "U2724D prix",
            "ps5 pro 2 To prix",
            "code postal 75011",
            "75011",
            "rtx 5090 ou 4090 32 go",
            "casque WH1000XM5",
            "100 000 euros en dollars",
            "écran 16:9 ou 21:9 ?",
            "std::vec en rust",
            "lemonde.fr politique",
            "ouvert 24/7",
            "l’hôpital de Saint-Quentin-en-Yvelines",
            "combien coûte la ps5 ?",
            "film : la suite",
            "recette:",
            "iPhone 17 Pro",
            "euro2024",
        ] {
            assert!(may_send(text), "{text}");
        }
        for text in [
            "",
            "a",
            "lemonde.fr/article",
            "https://exemple.fr",
            "jean@exemple.fr",
            "06 12 34 56 78",
            "4970 1000 0000 0000",
            "Xk29fLq83mZp",
            "c:\\dossier",
            "correcthorsebatterystaple",
            "correct-horse-battery-staple",
            // Pas même leur début, tapé avec une pause.
            "06 12 34",
            "mon numéro 06 12 34",
            "+33 6 12 34",
            "4970 10",
            "1 85 05 7",
            "FR76 3000 1007 94",
            "commande 171-1234567",
            "né le 31/12/1985",
            "Azerty123!",
            "Julien_1985",
            "Soleil2024",
            "Xk29fLq8",
            "kP7mQ2xZ9a",
            // Une adresse dont le port se tape.
            "nas.local:",
            "nas.maison.fr:",
            "10.0.0.1:",
            "jean:motdepasse",
            "avis sur https://exemple.fr/a",
            "résume exemple.fr/dossier/secret",
            &"mot ".repeat(30),
        ] {
            assert!(!may_send(text), "{text}");
        }
    }

    #[test]
    fn every_engine_answers_in_the_same_shape() {
        let google = r#"["ecran 27",["ecran 27","Ecran 27 pouces","ecran 27 pouces","dell.com","écran 27 qhd"],["","","","",""],[],{"google:verbatimrelevance":1300}]"#;
        assert_eq!(
            read(google, "ecran 27 "),
            ["Ecran 27 pouces", "écran 27 qhd"]
        );
        // Le résultat d'un calcul n'est pas une recherche.
        assert_eq!(read(r#"["12*3",["= 36","12*3 cm"]]"#, "12*3"), ["12*3 cm"]);
        // L'accent ne fait pas une autre recherche.
        let bing = r#"["ecran 27",["écran 27","ecran 27 pouces","écran 27 Pouces"]]"#;
        assert_eq!(read(bing, "ecran 27"), ["ecran 27 pouces"]);
        for broken in [
            "",
            "[]",
            "{}",
            r#"["a"]"#,
            r#"["a",[1,null]]"#,
            "<html>",
            r#"["a",["b""#,
        ] {
            assert!(read(broken, "a").is_empty(), "{broken}");
        }
        assert_eq!(
            read(
                &format!(
                    r#"["a",[{}]]"#,
                    (0..30)
                        .map(|i| format!("\"a{i}\""))
                        .collect::<Vec<_>>()
                        .join(",")
                ),
                "a"
            )
            .len(),
            MOST
        );
    }

    #[test]
    fn what_was_typed_is_told_from_what_is_added() {
        let added = |text: &'static str, typed| &text[echo(text, typed)..];
        assert_eq!(added("écran 27 pouces", "ecran 27 "), " pouces");
        assert_eq!(added("L’été à Brest", "l'ete"), " à Brest");
        assert_eq!(added("météo", "METEO"), "");
        for typed in ["paris", "écran 27 pouces et plus", ""] {
            assert_eq!(added("écran 27 pouces", typed), "écran 27 pouces");
        }
    }

    #[test]
    fn predictions_stay_until_the_next_ones_and_come_back_at_once() {
        let list = |texts: &[&str]| texts.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let mut memory = Memory::default();
        assert!(memory.show("ecr").is_empty());
        memory.keep(
            "ecr ",
            list(&["ecran", "écran 27", "ecran 27 pouces", "ecrire"]),
        );
        // La réponse est montrée telle quelle, corrections comprises.
        assert_eq!(memory.show("ecr").len(), 4);
        // Une lettre de plus : reste ce qui prolonge la saisie, jamais la saisie elle-même.
        assert_eq!(memory.show("ecran 27"), ["ecran 27 pouces"]);
        assert!(!memory.has("ecran 27") && memory.show("autre").is_empty());
        memory.keep("ecran 27", list(&["ecran 27 oled"]));
        assert_eq!(memory.show("ecran 27 o"), ["ecran 27 oled"]);
        // Retour arrière : la réponse est déjà là, et redevient la précédente.
        assert!(memory.has("ecr") && memory.show("ecr").len() == 4);
        assert_eq!(memory.show("ecri"), ["ecrire"]);
        for i in 0..2 * KEPT {
            memory.keep(&format!("mot {i}"), Vec::new());
        }
        assert_eq!(memory.0.len(), KEPT);
        assert!(!memory.has("ecr"));
    }

    #[test]
    fn the_question_goes_to_the_chosen_engine_only() {
        for engine in Engine::ALL {
            let Some(url) = url(engine, "écran 27&x", true) else {
                assert_eq!(engine, Engine::Startpage);
                continue;
            };
            assert!(
                url.starts_with("https://") && url.ends_with("%C3%A9cran+27%26x"),
                "{url}"
            );
        }
    }
}
