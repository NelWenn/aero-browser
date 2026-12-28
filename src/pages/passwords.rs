//! Page Mots de passe. Elle ne reçoit jamais un mot de passe : seulement les sites et les noms.

use std::fmt::Write as _;

use super::actions::href;
use super::manage::button;
use super::setup::{setting, switch};
use super::{Snapshot, sheet, tile};
use crate::import::Browser;
use crate::navigation::{Page, escape_html};
use crate::ui::icons::Icon;
use crate::vault::{DRAFT, Report, host};

fn count(n: usize) -> String {
    format!("{n} password{}", if n == 1 { "" } else { "s" })
}

/// Où trouver l'export de chaque gestionnaire, et le bouton pour le donner à AERO. Parmi les
/// navigateurs, seulement ceux de cet ordinateur.
fn guides(data: &Snapshot) -> String {
    let mut out = String::from("<div class=\"guides\">");
    let mut guide = |name: &str, steps: &str| {
        let _ = write!(
            out,
            "<details name=\"guide\" data-k=\"{name}\"><summary>{}{name}</summary><p>{steps}</p>{}</details>",
            Icon::ChevronRight.svg(16),
            button(data, "", ("passwords", ""), "Choose the file")
        );
    };
    let installed = |browser: &Browser| data.sources.iter().any(|s| s.profile.browser == *browser);
    for browser in Browser::ALL.into_iter().filter(installed) {
        let name = browser.name();
        let steps = match browser {
            Browser::Firefox | Browser::Zen => format!(
                "In {name}, open <code translate=\"no\">{}</code>, then the menu at the top right, and choose Export Passwords.",
                browser.export_page()
            ),
            _ => format!(
                "In {name}, open <code translate=\"no\">{}</code> and choose Export passwords. {name} locks them for itself, so only {name} can export them.",
                browser.export_page()
            ),
        };
        guide(name, &steps);
    }
    guide(
        "Apple Passwords",
        "On your Mac, open Passwords and choose File, then Export All Passwords to File. Bring the file to this computer. \
         Apple gives no other app on Windows a way to stay in sync: do it again when you want to catch up, in either direction.",
    );
    guide(
        "Another browser or password manager",
        "Look for Export in the app or its settings, and choose the CSV format. 1Password, Bitwarden, Proton Pass, Dashlane and KeePassXC all have it.",
    );
    out + "</div>"
}

fn report(data: &Snapshot, report: &Report) -> String {
    let mut text = format!("{} added.", count(report.added));
    if report.same > 0 {
        let _ = write!(text, " {} already here.", count(report.same));
    }
    if report.skipped > 0 {
        let _ = write!(text, " {} without a website left out.", report.skipped);
    }
    let mut out = format!(
        "<div class=\"notice\">{}<div><strong>{text}</strong>",
        Icon::Check.svg(20)
    );
    if report.kept > 0 {
        let _ = write!(
            out,
            "<p>{} in the file differ from yours. AERO kept yours.</p>{}",
            count(report.kept),
            button(data, "", ("replace", ""), "Use the ones in the file")
        );
    }
    if let Some(file) = &report.file {
        let _ = write!(
            out,
            "<p translate=\"no\">{}</p><div class=\"row\">{}{}</div>",
            data.say(
                "Anyone who opens {} can read your passwords. Delete it for good if you no longer need it.",
                &[&escape_html(file)]
            ),
            button(data, "primary", ("shred", ""), "Delete the file"),
            button(data, "", ("keep", ""), "Keep it")
        );
    } else {
        out += &button(data, "", ("keep", ""), "Close");
    }
    out + "</div></div>"
}

/// Reprise des mots de passe : repris par l'accueil.
pub fn import(data: &Snapshot) -> String {
    let mut out = String::new();
    if let Some(done) = &data.passwords.report {
        out += &report(data, done);
    }
    if let Some(file) = &data.passwords.found {
        let _ = write!(
            out,
            "<div class=\"notice\">{}<div><strong translate=\"no\">{}</strong><p>It looks like exported passwords.</p>{}</div></div>",
            Icon::FileText.svg(20),
            data.say("{} is in your downloads.", &[&escape_html(file)]),
            button(data, "primary", ("found", ""), "Import it")
        );
    }
    out + &guides(data)
}

pub fn page(data: &Snapshot, tiles: &mut Vec<String>) -> String {
    let all = &data.passwords;
    let mut out = String::new();
    if all.locked {
        let _ = write!(
            out,
            "<div class=\"notice alert\">{}<div><strong>Your passwords can’t be opened.</strong>\
             <p>They were encrypted by another Windows account, or the file is damaged. AERO leaves it as it is and saves nothing over it.</p></div></div>",
            Icon::ShieldAlert.svg(20)
        );
    }
    if all.open {
        let _ = write!(
            out,
            "<div class=\"notice alert\">{}<div><strong>Windows Hello isn’t set up.</strong>\
             <p>Without it, anyone who uses your Windows session can see these passwords. Add a PIN, a fingerprint or your face in Windows Settings, under Accounts, Sign-in options.</p></div></div>",
            Icon::ShieldAlert.svg(20)
        );
    }
    if !all.logins.is_empty() {
        let _ = write!(
            out,
            "<label class=\"filter\">{}<input data-filter type=\"text\" placeholder=\"Find in {}\" aria-label=\"Find a password\" \
             autocomplete=\"off\" spellcheck=\"false\"></label><ul class=\"logins\">",
            Icon::Search.svg(16),
            count(all.logins.len())
        );
        for (id, site, user) in &all.logins {
            let (id, tile) = (id.to_string(), tile(&format!("{site}/"), tiles));
            let site = escape_html(host(site));
            let user = match user.as_str() {
                "" => data.say("No user name", &[]),
                DRAFT => data.say(DRAFT, &[]),
                user => escape_html(user),
            };
            let act = |action: &str, label: &'static str, told: &'static str| {
                format!(
                    "<a role=\"button\" translate=\"no\" aria-label=\"{}\" href=\"{}\">{}</a>",
                    data.say(told, &[&site, &user]),
                    href(&data.key, action, &id),
                    data.say(label, &[])
                )
            };
            let _ = write!(
                out,
                "<li data-find=\"{site} {user}\">{tile}<div><strong translate=\"no\">{site}</strong><p translate=\"no\">{user}</p></div>\
                 <span class=\"tools\">{}{}{}<a role=\"button\" translate=\"no\" title=\"{}\" aria-label=\"{}\" href=\"{}\">{}</a></span></li>",
                act("copyuser", "Copy name", "Copy name: {}, {}"),
                act("copy", "Copy password", "Copy password: {}, {}"),
                act("reveal", "Show", "Show: {}, {}"),
                data.say("Remove", &[]),
                data.say("Remove: {}, {}", &[&site, &user]),
                href(&data.key, "erase", &id),
                Icon::X.svg(16)
            );
        }
        out += "</ul>";
    } else if !all.locked {
        out += "<p class=\"empty\">No passwords yet. Import them below, or sign in to a site and AERO will offer to save the password.</p>";
    }
    let section = |name: &str, content: &str| {
        format!("<section><div class=\"head\"><h2>{name}</h2></div>{content}</section>")
    };
    if !all.locked {
        out += &section("Import", &import(data));
    }
    let settings = [
        setting(
            data,
            ("Offer to save passwords", "After you sign in to a site."),
            "offer",
            switch(data.options.passwords),
        ),
        setting(
            data,
            (
                "Ask before filling in",
                "Windows Hello checks that it is you, at most once every two minutes. It is always asked to show, copy or export a password.",
            ),
            "hello",
            switch(data.options.hello),
        ),
    ];
    out += &section(
        "Options",
        &format!("<div class=\"options\">{}</div>", settings.concat()),
    );
    if !all.never.is_empty() {
        let mut list = String::from("<ul class=\"logins\">");
        for site in &all.never {
            let _ = write!(
                list,
                "<li>{}<div><strong translate=\"no\">{}</strong></div>{}</li>",
                tile(&format!("{site}/"), tiles),
                escape_html(host(site)),
                button(data, "", ("allow", site), "Ask again")
            );
        }
        out += &section("Never saved", &(list + "</ul>"));
    }
    if !all.logins.is_empty() {
        out += &section(
            "Export",
            &format!(
                "<p class=\"note\">A CSV file that Apple Passwords and other managers can read. It isn’t encrypted: delete it once you have used it.</p>{}",
                button(data, "", ("export", ""), "Export every password")
            ),
        );
    }
    sheet(
        Icon::Lock,
        Page::Passwords.title(),
        "Encrypted on this computer for your Windows account, and nowhere else. AERO fills one in only on the site it belongs to, and only when you pick it.",
        &out,
    )
}
