use std::io::Write;

use clap::CommandFactory;
use clap_complete::Shell;
use clap_mangen::{
    Man,
    roff::{Roff, bold, italic, roman},
};

use super::args::Cli;

pub fn completions(shell: Shell, w: &mut dyn Write) {
    clap_complete::generate(shell, &mut Cli::command(), "azc", w);
}

const ENVIRONMENT: [(&str, &str); 4] = [
    ("AEZA_API_KEY", "API key to use instead of the one saved in the profile. It is never written to disk."),
    ("AEZA_SITE", "net or ru: the Aéza site of the account, instead of the one saved in the profile."),
    ("AZC_INSTALL_DIR", "Where get.sh installs azc, ~/.local/bin by default."),
    ("TMUX", "When set, copying in the dashboard is wrapped so that tmux passes it to the terminal."),
];

const EXAMPLES: [(&str, &str); 8] = [
    ("azc", "Open the dashboard."),
    ("azc --site ru auth login", "Save an API key from aeza.ru to the default profile."),
    ("azc services --json", "List services as JSON."),
    ("azc service restart web-1", "Restart the server called web-1 after a question."),
    ("azc --yes service renew web-1 --term month", "Renew it for a month from a script, without questions."),
    ("azc backup schedule web-1 --every week --day sunday --keep 3", "Make a backup every Sunday and keep three."),
    ("azc dns add example.com A www 203.0.113.10 --ttl 300", "Add a DNS record."),
    ("azc completions zsh > ~/.local/share/zsh/site-functions/_azc", "Install zsh completions."),
];

pub fn man_page(w: &mut dyn Write) -> std::io::Result<()> {
    let date = env!("AZC_COMMIT_DATE").get(..10).unwrap_or_default();
    let man =
        Man::new(Cli::command()).date(date).source(format!("azc {}", crate::version::VERSION)).manual("User Commands");
    man.render_title(w)?;
    man.render_name_section(w)?;
    man.render_synopsis_section(w)?;
    man.render_description_section(w)?;
    man.render_options_section(w)?;
    sections().to_writer(w)
}

fn sections() -> Roff {
    let mut r = Roff::default();
    r.control("SH", ["COMMANDS"]);
    r.text([
        roman("SERVICE, DOMAIN, BACKUP and KEY take a name or an ID. Run "),
        bold("azc help"),
        roman(" COMMAND for all options."),
    ]);
    commands(&mut r, &Cli::command(), "azc");

    r.control("SH", ["CONFIRMATIONS"]);
    r.text([
        roman(
            "Commands that change a server, charge the balance or delete something ask y/N on the terminal first. \
         Reinstalling, restoring a backup and deleting a service or a domain ask you to type its name. \
         Commands that charge the balance show the price first and stop if Aéza gives none. Without a \
         terminal they refuse, unless ",
        ),
        bold("--yes"),
        roman(" is given."),
    ]);

    r.control("SH", ["ENVIRONMENT"]);
    for (name, text) in ENVIRONMENT {
        r.control("TP", []);
        r.text([bold(name)]);
        r.text([roman(text)]);
    }

    r.control("SH", ["FILES"]);
    r.control("TP", []);
    r.text([italic("~/.config/azc-rs/config.toml")]);
    r.text([roman(
        "Profiles, API keys in plain text, the site and interface settings. Readable only by you. On macOS \
         it is in ~/Library/Application Support/azc-rs/.",
    )]);

    r.control("SH", ["EXIT STATUS"]);
    r.text([roman("0 on success, 1 on an error or when a question was answered no, 2 on wrong arguments.")]);

    r.control("SH", ["EXAMPLES"]);
    for (cmd, text) in EXAMPLES {
        r.control("TP", []);
        r.text([bold(cmd)]);
        r.text([roman(text)]);
    }

    r.control("SH", ["SEE ALSO"]);
    r.text([roman("https://github.com/imtrim/azc-rs, https://my.aeza.net/api/v2/docs")]);
    r
}

fn commands(r: &mut Roff, cmd: &clap::Command, path: &str) {
    for sub in cmd.get_subcommands().filter(|s| !s.is_hide_set() && s.get_name() != "help") {
        let full = format!("{path} {}", sub.get_name());
        if sub.has_subcommands() {
            commands(r, sub, &full);
            continue;
        }
        r.control("TP", []);
        let mut line = vec![bold(full.clone())];
        for arg in sub.get_positionals() {
            let name = arg
                .get_value_names()
                .and_then(|v| v.first())
                .map_or_else(|| arg.get_id().as_str().to_uppercase(), |v| v.to_string());
            line.push(roman(" "));
            line.push(if arg.is_required_set() { italic(name) } else { italic(format!("[{name}]")) });
        }
        if sub.get_opts().any(|a| !a.is_global_set()) {
            line.push(roman(" [OPTIONS]"));
        }
        r.text(line);
        let about = sub.get_about().map(ToString::to_string).unwrap_or_default();
        r.text([roman(about)]);
    }
}
