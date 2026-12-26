//! Recherche sur le web pour l'assistant : une question part, des extraits de vraies pages reviennent.
//!
//! Deux services acceptent une question sans compte ni clé, par le même dialogue (MCP, du JSON sur
//! HTTPS). Seule la question part : jamais le texte de la page ouverte, ni son titre.

use crate::json::{Json, quote};
use crate::navigation::{host_of, is_web};

/// Une page trouvée. `text` : ses passages utiles, choisis par le service.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub title: String,
    pub url: String,
    pub text: String,
}

impl Source {
    /// Son titre, ou à défaut son site.
    pub fn name(&self) -> &str {
        match self.title.as_str() {
            "" => host_of(&self.url),
            title => title,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Parallel,
    Exa,
}

/// Sources gardées pour une réponse, et longueur de chacune, en caractères.
const MOST: usize = 8;
const LONGEST: usize = 2600;
/// Exa refuse une demande qui n'accepte pas ses deux formes de réponse.
pub const HEADERS: &str =
    "Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\n";

impl Service {
    /// Le second ne sert que si le premier ne répond pas.
    pub const ALL: [Service; 2] = [Service::Parallel, Service::Exa];

    pub fn url(self) -> &'static str {
        match self {
            Service::Parallel => "https://search.parallel.ai/mcp",
            Service::Exa => "https://mcp.exa.ai/mcp",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Service::Parallel => "parallel",
            Service::Exa => "exa",
        }
    }

    /// `earlier` : la question d'avant, quand celle-ci en est la suite.
    pub fn request(self, question: &str, earlier: Option<&str>) -> String {
        // Chacune sa part : une longue question d'avant ne chasse pas celle-ci.
        let mut whole = earlier.map_or(String::new(), |earlier| cut(earlier, 160) + " ");
        whole += &cut(question, 240);
        let (whole, question) = (quote(&whole), quote(&cut(question, 200)));
        let (tool, arguments) = match self {
            Service::Parallel => (
                "web_search",
                format!(r#"{{"objective":{whole},"search_queries":[{question}]}}"#),
            ),
            Service::Exa => (
                "web_search_exa",
                format!(r#"{{"query":{whole},"objective":{whole},"numResults":{MOST}}}"#),
            ),
        };
        format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{tool}","arguments":{arguments}}}}}"#
        )
    }

    pub fn read(self, body: &str) -> Vec<Source> {
        // Exa répond par un flux d'événements d'une seule ligne utile.
        let body = body.trim_start();
        let json = match body.starts_with('{') {
            true => Some(body),
            false => body.lines().find_map(|line| line.strip_prefix("data:")),
        };
        let text = json.and_then(Json::parse).and_then(|reply| {
            let content = reply.get("result")?.get("content")?.list().first()?;
            content.str("text").map(str::to_string)
        });
        let Some(text) = text else {
            return Vec::new();
        };
        let found = match self {
            Service::Parallel => parallel(&text),
            Service::Exa => exa(&text),
        };
        let mut out: Vec<Source> = Vec::new();
        for source in found.unwrap_or_default() {
            let new = out.iter().all(|s| s.url != source.url);
            let site = is_web(&source.url) && !host_of(&source.url).is_empty();
            if new && site && !source.text.is_empty() {
                out.push(source);
            }
        }
        out.truncate(MOST);
        out
    }
}

fn source(title: &str, url: &str, text: &str) -> Source {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    Source {
        // Un document sans titre donne son adresse à la place.
        title: if is_web(&title) {
            String::new()
        } else {
            cut(&title, 160)
        },
        url: url.trim().to_string(),
        text: cut(text.trim(), LONGEST),
    }
}

fn parallel(text: &str) -> Option<Vec<Source>> {
    let reply = Json::parse(text)?;
    let read = |result: &Json| {
        let parts = result.get("excerpts").map_or(&[][..], Json::list);
        let text: Vec<&str> = parts.iter().filter_map(Json::text).collect();
        let title = result.str("title").unwrap_or_default();
        Some(source(title, result.str("url")?, &text.join("\n…\n")))
    };
    Some(
        reply
            .get("results")?
            .list()
            .iter()
            .filter_map(read)
            .collect(),
    )
}

fn exa(text: &str) -> Option<Vec<Source>> {
    let read = |part: &str| {
        let field = |name: &str| {
            let line = part.lines().find_map(|line| line.strip_prefix(name));
            line.map(str::trim)
        };
        let text = part
            .split_once("Highlights:")
            .or_else(|| part.split_once("Text:"))?
            .1;
        Some(source(
            field("Title:").unwrap_or_default(),
            field("URL:")?,
            text,
        ))
    };
    Some(
        text.split("\n---\n\nTitle:")
            .enumerate()
            .filter_map(|(i, part)| match i {
                0 => read(part),
                _ => read(&format!("Title:{part}")),
            })
            .collect(),
    )
}

/// Au plus `most` caractères, sans couper un mot en deux si possible.
pub fn cut(text: &str, most: usize) -> String {
    let Some((end, _)) = text.char_indices().nth(most) else {
        return text.to_string();
    };
    let whole = text[..end]
        .rfind(char::is_whitespace)
        .filter(|at| at * 5 > end * 4);
    text[..whole.unwrap_or(end)].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_services_give_the_same_sources() {
        let results = r#"{"results":[{"url":"https://a.fr/x","title":"\nÉcran\n 27 ","excerpts":["120 Hz","IPS"]},{"url":"https://a.fr/x","title":"double","excerpts":["x"]},{"url":"javascript:alert(1)","title":"piège","excerpts":["x"]},{"url":"https://b.fr","title":"https://b.fr","excerpts":["texte"]},{"url":"https://vide.fr","title":"Vide","excerpts":[]}]}"#;
        let body = format!(
            r#"{{"jsonrpc":"2.0","id":1,"result":{{"content":[{{"text":{},"type":"text"}}]}}}}"#,
            quote(results)
        );
        let found = Service::Parallel.read(&body);
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].title.as_str(), found[0].text.as_str()),
            ("Écran 27", "120 Hz\n…\nIPS")
        );
        assert_eq!(found[1].title, "");

        let text = "Title: Écran 27\nURL: https://a.fr/x\nPublished: N/A\nHighlights:\n120 Hz\n\n---\n\ncoupure\n\n---\n\nTitle: Autre\nURL: https://b.fr\nHighlights:\nIPS";
        let body = format!(
            "event: message\ndata: {{\"result\":{{\"content\":[{{\"type\":\"text\",\"text\":{}}}]}}}}\n\n",
            quote(text)
        );
        let found = Service::Exa.read(&body);
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].url.as_str(), found[0].text.as_str()),
            ("https://a.fr/x", "120 Hz\n\n---\n\ncoupure")
        );
        assert_eq!(found[1].title, "Autre");
    }

    #[test]
    fn a_broken_reply_gives_nothing() {
        for body in [
            "",
            "{",
            "<html>",
            r#"{"error":{"code":429}}"#,
            r#"{"result":{"content":[]}}"#,
            "data: {",
        ] {
            for service in Service::ALL {
                assert!(service.read(body).is_empty(), "{body}");
            }
        }
    }

    #[test]
    fn only_the_question_is_sent() {
        for service in Service::ALL {
            let body = service.request("et en \"32\" pouces ?", Some("Quel écran choisir ?"));
            let sent = Json::parse(&body).unwrap();
            let arguments = sent.get("params").unwrap().get("arguments").unwrap();
            assert_eq!(
                arguments.str("objective"),
                Some("Quel écran choisir ? et en \"32\" pouces ?")
            );
        }
        assert_eq!(cut("un deux trois quatre cinq", 24), "un deux trois quatre");
        assert_eq!(cut("élan", 2), "él");
    }
}
